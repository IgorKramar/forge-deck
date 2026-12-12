//! Bounded, per-connection overlay. Route writes only to the fixture objects.
use super::*;
#[derive(Default)]
pub(crate) struct DemoReplies(Vec<(String, Value)>);

impl DemoReplies {
    pub fn execute(
        &mut self,
        req: &Request,
        mut run: impl FnMut(&Request) -> Result<Response, ApiError>,
        l: Language,
    ) -> Result<Response, ApiError> {
        let Request::Json {
            endpoint,
            method,
            body,
        } = req
        else {
            return run(req);
        };
        let (path, query) = endpoint.split_once('?').unwrap_or((endpoint, ""));
        let err = || ApiError {
            message: l
                .text(
                    "Demo action unavailable",
                    "Действие недоступно в деморежиме",
                )
                .into(),
            uncertain: false,
            http_status: None,
        };
        let github = path.starts_with("repos/");
        if *method == Method::Get {
            if let Some((_, tail)) = path.split_once("/commits/")
                && let Some((head, kind)) = tail.split_once('/')
            {
                if kind == "status" {
                    return Ok(Response::Json(
                        json!({"sha":head,"state":"success","total_count":1}),
                    ));
                }
                if kind == "check-runs" {
                    return Ok(Response::Json(
                        json!({"total_count":1,"check_runs":[{"head_sha":head,"status":"completed","conclusion":"success"}]}),
                    ));
                }
            }
            let mut response = if path.ends_with("/reviews") {
                Response::Json(json!([]))
            } else {
                run(req)?
            };
            if let Response::Json(v) = &mut response {
                if let Some(rows) = v.as_array_mut() {
                    if !query
                        .split('&')
                        .any(|p| p.starts_with("page=") && p != "page=1")
                    {
                        for (p, note) in &self.0 {
                            if p == path {
                                rows.push(note.clone())
                            }
                            if let Some(id) = p
                                .strip_prefix(&format!("{path}/"))
                                .and_then(|s| s.strip_suffix("/notes"))
                                && let Some(thread) = rows.iter_mut().find(|r| r["id"] == id)
                                && let Some(notes) = thread["notes"].as_array_mut()
                            {
                                notes.push(note.clone());
                            }
                        }
                    }
                } else if v.is_object() {
                    if self.0.iter().any(|(p, _)| p == &format!("{path}/merge")) {
                        v["state"] = "merged".into();
                        v["merged"] = true.into();
                    }
                    if let Some((_, approval)) =
                        self.0.iter().find(|(p, _)| p == &format!("{path}/approve"))
                    {
                        v["approved_by"] = approval["approved_by"].clone();
                    }
                    if path.ends_with("/approvals")
                        && let Some((_, a)) =
                            self.0.iter().find(|(p, _)| p == path.trim_end_matches('s'))
                    {
                        *v = a.clone();
                    }
                    if let Some((_, review)) = self
                        .0
                        .iter()
                        .rev()
                        .find(|(p, _)| p == &format!("{path}/reviews"))
                    {
                        v["_demo_review"] = review["state"].clone();
                    }
                }
            }
            return Ok(response);
        }
        let Some((base, kind)) = path.rsplit_once('/') else {
            return run(req);
        };
        if !matches!(
            kind,
            "approve" | "merge" | "reviews" | "replies" | "notes" | "comments" | "discussions"
        ) {
            return run(req);
        }
        if self.0.len() >= 32 {
            return Err(err());
        }
        let b = body.as_ref().ok_or_else(err)?;
        let mut dest = path.to_owned();
        let id = 10000 + self.0.len();
        let user = json!({"id":88,"login":"reviewer","name":"Reviewer"});
        let mut note =
            json!({"id":id,"body":b["body"],"author":user,"user":user,"created_at":"DEMO"});
        match kind {
            "approve" | "merge" => {
                let Response::Json(mr) = run(&Request::get(base))? else {
                    return Err(err());
                };
                if b["sha"]
                    != if github {
                        mr["head"]["sha"].clone()
                    } else {
                        mr["sha"].clone()
                    }
                {
                    return Err(err());
                }
                note = if kind == "approve" {
                    json!({"id":mr["id"],"user_has_approved":true,"user_can_approve":false,"approved_by":[{"user":user}]})
                } else {
                    json!({"id":mr["id"],"merged":true,"state":"merged","sha":b["sha"]})
                };
            }
            "reviews" => {
                run(&Request::get(base))?;
                note["commit_id"] = b["commit_id"].clone();
                note["state"] = match string(b, "event") {
                    "APPROVE" => "APPROVED",
                    "REQUEST_CHANGES" => "CHANGES_REQUESTED",
                    "COMMENT" => "COMMENTED",
                    _ => return Err(err()),
                }
                .into();
            }
            "replies" => {
                let (comments, root) = base.rsplit_once('/').ok_or_else(err)?;
                run(&Request::get(comments))?;
                dest = comments.to_owned();
                note["in_reply_to_id"] = root.parse::<u64>().map_err(|_| err())?.into();
            }
            "discussions" => {
                run(&Request::get(path))?;
                note["position"] = b["position"].clone();
                note["resolvable"] = true.into();
                note["resolved"] = false.into();
                note = json!({"id":format!("thread{id}"),"individual_note":false,"notes":[note]});
            }
            "notes" if base.contains("/discussions/") => {
                run(&Request::get(base.rsplit_once('/').ok_or_else(err)?.0))?;
            }
            _ => {
                run(&Request::get(path))?;
                if base.contains("/pulls/") {
                    for field in ["path", "line", "side", "commit_id"] {
                        note[field] = b[field].clone()
                    }
                }
            }
        }
        self.0.push((dest, note.clone()));
        Ok(Response::Json(note))
    }
}
