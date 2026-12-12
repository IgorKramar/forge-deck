//! All reads and at most one write run on the same worker. Revalidate on F4,
//! even after a successful F2. Only a native SHA precondition closes the race.
use super::*;

#[derive(Clone)]
pub struct Check {
    target: Target,
    actor: u64,
    body: String,
    preview: Option<Value>,
    reconcile: bool,
    checked: Option<std::time::Instant>,
}
impl fmt::Debug for Check {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Review check [redacted]")
    }
}
fn failure(message: &str) -> ApiError {
    ApiError {
        message: message.into(),
        uncertain: false,
        http_status: None,
    }
}
impl Draft {
    pub(super) fn check(&self, send: bool) -> Request {
        Request::Review(Box::new(Check {
            target: self.target.clone(),
            actor: self.actor,
            body: self.text.clone(),
            preview: send.then(|| self.preview.clone()),
            checked: self.checked,
            reconcile: self.mode == Mode::Reconciling,
        }))
    }
}
impl Check {
    pub(crate) fn is_write(&self) -> bool {
        self.preview.is_some()
    }

    pub(crate) fn run(
        &self,
        provider: Provider,
        host: &str,
        demo: bool,
        l: Language,
        mut execute: impl FnMut(&Request) -> Result<Response, ApiError>,
    ) -> Result<Response, ApiError> {
        let t = &self.target;
        let denied = || {
            failure(l.text(
                "Action unavailable for this account or project",
                "Для этого аккаунта или проекта действие недоступно",
            ))
        };
        let changed = || {
            failure(l.text(
                "Target or HEAD changed · reload the change",
                "Объект или HEAD изменился · обновите запрос",
            ))
        };
        if t.provider != provider || t.host != host || t.demo != demo || self.actor == 0 {
            return Err(denied());
        }
        let mut read = |path: &str| match execute(&Request::get(path))? {
            Response::Json(v) => Ok(v),
            _ => Err(changed()),
        };
        let viewer = read("user")?;
        if number(&viewer, "id") != self.actor {
            return Err(denied());
        }
        if self.reconcile {
            let status = self.inspect(&mut read, l)?;
            return Ok(Response::Json(json!({"result":status})));
        }
        let github = provider == Provider::Github;
        let repo = t
            .detail
            .split('/')
            .take(if github { 3 } else { 2 })
            .collect::<Vec<_>>()
            .join("/");
        let project = read(&repo)?;
        if number(&project, "id") == 0
            || t.project_id.is_some_and(|id| number(&project, "id") != id)
            || project["archived"] != false
            || (github
                && (!string(&project, "full_name").eq_ignore_ascii_case(&t.project)
                    || project["permissions"]["pull"] != true
                    || project["disabled"] == true))
        {
            return Err(denied());
        }
        let mut preview = json!({"project":project["id"]});
        let action = t.action.as_ref();
        let merge = matches!(action, Some(Action::Merge));
        if !github && matches!(action, Some(Action::Approve | Action::Merge)) {
            let approvals = read(&format!("{}/approvals", t.detail))?;
            if number(&approvals, "id") != t.id
                || (!merge
                    && (approvals["user_can_approve"] != true
                        || approvals["user_has_approved"] == true))
            {
                return Err(denied());
            }
            if merge {
                if approvals["approvals_left"].as_u64().is_some_and(|n| n > 0) {
                    return Err(denied());
                }
                preview["approvals"] = json!(
                    approvals["approved_by"]
                        .as_array()
                        .map(|a| a.len().to_string())
                );
            }
        }
        if github && merge {
            if project["allow_merge_commit"] != true || project["permissions"]["push"] != true {
                return Err(denied());
            }
            let head = string(&t.revision, "head_sha");
            let status = read(&format!("{repo}/commits/{head}/status"))?;
            let checks = read(&format!("{repo}/commits/{head}/check-runs?per_page=100"))?;
            let runs = checks["check_runs"].as_array().ok_or_else(denied)?;
            let statuses = status["total_count"].as_u64().ok_or_else(denied)?;
            if status["sha"] != head
                || (statuses > 0 && status["state"] != "success")
                || checks["total_count"].as_u64() != Some(runs.len() as u64)
                || runs.iter().any(|r| {
                    r["head_sha"] != head
                        || r["status"] != "completed"
                        || !matches!(
                            r["conclusion"].as_str(),
                            Some("success" | "neutral" | "skipped")
                        )
                })
            {
                return Err(failure(l.text(
                    "Checks failed, pending or incomplete",
                    "Проверки не прошли, не завершены или неполны",
                )));
            }
            preview["ci"] = json!(format!(
                "{} + {} {}",
                statuses,
                runs.len(),
                l.text("checks", "проверок")
            ));
            let reviews = read(&format!("{}/reviews?per_page=100", t.detail))?;
            let reviews = reviews.as_array().ok_or_else(denied)?;
            if reviews.len() >= 100 {
                return Err(denied());
            }
            let mut latest = std::collections::BTreeMap::new();
            for r in reviews {
                if matches!(
                    r["state"].as_str(),
                    Some("APPROVED" | "CHANGES_REQUESTED" | "DISMISSED")
                ) {
                    latest.insert(number(&r["user"], "id"), r);
                }
            }
            if latest.values().any(|r| r["state"] == "CHANGES_REQUESTED") {
                return Err(denied());
            }
            let count = latest
                .values()
                .filter(|r| r["state"] == "APPROVED" && r["commit_id"] == head)
                .count();
            preview["approvals"] = json!(format!("{count} @ HEAD"));
        }
        let mr = read(&t.detail)?;
        if !t.valid(&mr, t.project_id) {
            return Err(changed());
        }
        if action.is_some()
            && (review_action::revision(provider, &mr).as_ref() != Some(&t.revision)
                || t.branches != json!([mr["source_branch"], mr["target_branch"]]))
        {
            return Err(changed());
        }
        if github
            && matches!(action, Some(Action::Approve | Action::Changes))
            && [0, self.actor].contains(&number(&mr["user"], "id"))
        {
            return Err(denied());
        }
        if merge {
            if ["source_branch", "target_branch"]
                .iter()
                .any(|k| string(&mr, k).is_empty() || string(&mr, k).chars().any(char::is_control))
                || mr["draft"] != false
                || mr["has_conflicts"] == true
                || mr["merged"] == true
                || (github && mr["mergeable"] != true)
                || (!github
                    && (mr["user"]["can_merge"] != true
                        || mr["detailed_merge_status"] != "mergeable"))
            {
                return Err(denied());
            }
            if !github {
                if !mr["head_pipeline"].is_null() {
                    let ci = string(&mr["head_pipeline"], "status");
                    if mr["head_pipeline"]["sha"] != t.revision["head_sha"]
                        || !matches!(ci, "success" | "skipped")
                    {
                        return Err(denied());
                    }
                    preview["ci"] = json!(ci);
                }
                preview["merge_method"] = project["merge_method"].clone();
                preview["squash"] = mr["squash"].clone();
                preview["pipeline"] = mr["head_pipeline"]["id"].clone();
            }
        }
        let req = match action {
            Some(a) => review_action::request(provider, &t.detail, &mr, a, &self.body)
                .ok_or_else(denied)?,
            None => Request::Json {
                method: Method::Post,
                endpoint: t.path.clone(),
                body: Some(json!({"body":self.body})),
            },
        };
        if let Request::Json { body: Some(v), .. } = &req
            && v.to_string().len() > LIMIT
        {
            return Err(failure(
                l.text("Request exceeds 32 KiB", "Запрос превышает 32 КиБ"),
            ));
        }
        if let Some(expected) = &self.preview {
            if *expected != preview
                || number(&read("user")?, "id") != self.actor
                || self.checked.is_none_or(|t| t.elapsed().as_secs() >= 60)
            {
                return Err(changed());
            }
            return execute(&req);
        }
        Ok(Response::Json(preview))
    }

    // A matching comment cannot prove which POST created it. Never unlock a retry.
    fn inspect(
        &self,
        read: &mut impl FnMut(&str) -> Result<Value, ApiError>,
        l: Language,
    ) -> Result<String, ApiError> {
        let t = &self.target;
        let gh = t.provider == Provider::Github;
        let action = t.action.as_ref();
        let matches = |v: &Value| {
            v["body"] == self.body
                && (if gh { &v["user"] } else { &v["author"] })["id"] == self.actor
        };
        let found = match action {
            Some(Action::Merge) => {
                let mr = read(&t.detail)?;
                number(&mr, "id") == t.id
                    && (mr["merged"] == true || mr["state"] == "merged")
                    && review_action::revision(t.provider, &mr).as_ref() == Some(&t.revision)
            }
            Some(Action::Approve) if !gh => {
                let a = read(&format!("{}/approvals", t.detail))?;
                a["id"] == t.id
                    && a["approved_by"]
                        .as_array()
                        .is_some_and(|a| a.iter().any(|r| r["user"]["id"] == self.actor))
            }
            Some(a @ (Action::Approve | Action::Comment | Action::Changes)) => {
                let rows = read(&format!("{}/reviews?per_page=100", t.detail))?;
                let state = match a {
                    Action::Approve => "APPROVED",
                    Action::Changes => "CHANGES_REQUESTED",
                    _ => "COMMENTED",
                };
                rows.as_array().is_some_and(|rows| {
                    rows.iter().any(|r| {
                        r["user"]["id"] == self.actor
                            && (self.body.is_empty() || r["body"] == self.body)
                            && r["state"] == state
                            && r["commit_id"] == t.revision["head_sha"]
                    })
                })
            }
            _ => {
                let path = if action.is_none() {
                    t.path.clone()
                } else if gh {
                    format!("{}/comments", t.detail)
                } else {
                    format!("{}/discussions", t.detail)
                };
                let rows = read(&format!("{path}?per_page=100"))?;
                rows.as_array().is_some_and(|rows| {
                    rows.iter().any(|r| match action {
                        None => matches(r),
                        Some(Action::Reply(a)) if gh => {
                            matches(r) && r["in_reply_to_id"] == a["id"]
                        }
                        Some(Action::Inline(a)) if gh => {
                            matches(r)
                                && r["path"] == a["new_path"]
                                && r["commit_id"] == t.revision["head_sha"]
                                && r["side"]
                                    == if a["new_line"].is_null() {
                                        "LEFT"
                                    } else {
                                        "RIGHT"
                                    }
                                && &r["line"]
                                    == if a["new_line"].is_null() {
                                        &a["old_line"]
                                    } else {
                                        &a["new_line"]
                                    }
                        }
                        Some(a) => r["notes"].as_array().is_some_and(|ns| {
                            ns.iter().any(|n| {
                                matches(n)
                                    && match a {
                                        Action::Reply(a) => r["id"] == a["id"],
                                        Action::Inline(a) => {
                                            ["new_path", "old_path", "new_line", "old_line"]
                                                .iter()
                                                .all(|k| n["position"][*k] == a[*k])
                                                && ["base_sha", "head_sha", "start_sha"]
                                                    .iter()
                                                    .all(|k| n["position"][*k] == t.revision[*k])
                                        }
                                        _ => false,
                                    }
                            })
                        }),
                    })
                })
            }
        };
        Ok(if found {
            l.text(
                "Match found · verify on server before discard",
                "Есть совпадение · проверьте на сервере перед удалением",
            )
        } else {
            l.text(
                "Unconfirmed on first page · retry locked",
                "Первая страница не подтвердила результат · повтор закрыт",
            )
        }
        .into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::Api;
    use std::{
        sync::atomic::AtomicBool,
        time::{Duration, Instant},
    };

    fn preview(p: Provider, a: Action) -> (Api, Check) {
        let host = p.demo_host();
        let mut api = Api::new_for(host, true, Language::En, p).unwrap();
        let detail = match p {
            Provider::Github => "repos/demo/api-gateway/pulls/42",
            Provider::Gitlab => "projects/101/merge_requests/42",
        };
        let Response::Json(mr) = api
            .execute(&Request::get(detail), &AtomicBool::new(false))
            .unwrap()
        else {
            panic!()
        };
        let mut state = State::new(host.into(), true);
        state.provider = p;
        state.context.view = View::MrDetails;
        state.context.project = Some(
            json!({"id":101,"full_name":"demo/api-gateway","path_with_namespace":"demo/api-gateway"}),
        );
        state.context.mr = Some(mr);
        let target = Target::new(&state, Some(a)).unwrap();
        let mut check = Check {
            target,
            actor: 88,
            body: String::new(),
            preview: None,
            reconcile: false,
            checked: Some(Instant::now()),
        };
        let Response::Json(v) = check
            .run(p, host, true, Language::En, |r| {
                api.execute(r, &AtomicBool::new(false))
            })
            .unwrap()
        else {
            panic!()
        };
        check.preview = Some(v);
        (api, check)
    }
    fn blocked(p: Provider, a: Action, alter: impl Fn(&str, &mut Value)) {
        let (mut api, check) = preview(p, a);
        let result = check.run(p, p.demo_host(), true, Language::En, |req| {
            assert!(
                !req.is_mutation(),
                "a stale or unauthorized operation reached transport"
            );
            let mut res = api.execute(req, &AtomicBool::new(false))?;
            if let (Request::Json { endpoint, .. }, Response::Json(value)) = (req, &mut res) {
                alter(endpoint, value);
            }
            Ok(res)
        });
        assert!(!result.unwrap_err().uncertain);
    }
    #[test]
    fn commit_rechecks_identity_revision_and_permissions() {
        for p in [Provider::Gitlab, Provider::Github] {
            for a in [Action::Approve, Action::Merge] {
                blocked(p, a.clone(), |path, v| {
                    if path == "user" {
                        v["id"] = 91.into()
                    }
                });
                blocked(p, a.clone(), |path, v| {
                    if path.ends_with("/42") {
                        v["target_branch"] = "other".into()
                    }
                });
                blocked(p, a.clone(), |path, v| {
                    if path.ends_with("/42") {
                        if p == Provider::Github {
                            v["head"]["sha"] = "f".repeat(40).into()
                        } else {
                            v["sha"] = "f".repeat(40).into();
                            v["diff_refs"]["head_sha"] = v["sha"].clone()
                        }
                    }
                });
                blocked(p, a.clone(), |path, v| {
                    if path.ends_with("/42") {
                        if p == Provider::Github {
                            v["base"]["sha"] = "e".repeat(40).into()
                        } else {
                            v["diff_refs"]["start_sha"] = "e".repeat(40).into()
                        }
                    }
                });
                blocked(p, a, |path, v| {
                    if path.ends_with("/42") {
                        v["id"] = 999.into()
                    }
                });
            }
            let (mut api, mut check) = preview(p, Action::Merge);
            check.checked = Some(Instant::now() - Duration::from_secs(61));
            assert!(
                check
                    .run(p, p.demo_host(), true, Language::En, |r| {
                        assert!(!r.is_mutation());
                        api.execute(r, &AtomicBool::new(false))
                    })
                    .is_err()
            );
        }
    }
    #[test]
    fn deny_self_review_revoked_role_old_pipeline_and_incomplete_checks() {
        blocked(Provider::Github, Action::Approve, |path, v| {
            if path.ends_with("/42") {
                v["user"]["id"] = 88.into()
            }
        });
        blocked(Provider::Github, Action::Merge, |path, v| {
            if path.ends_with("/api-gateway") {
                v["permissions"]["push"] = false.into()
            }
        });
        blocked(Provider::Github, Action::Merge, |path, v| {
            if path.contains("/check-runs?") {
                v["total_count"] = 101.into()
            }
        });
        blocked(Provider::Gitlab, Action::Approve, |path, v| {
            if path.ends_with("/approvals") {
                v["user_can_approve"] = false.into()
            }
        });
        blocked(Provider::Gitlab, Action::Merge, |path, v| {
            if path.ends_with("/42") {
                v["head_pipeline"]["sha"] = "a".repeat(40).into()
            }
        });
        blocked(Provider::Gitlab, Action::Merge, |path, v| {
            if path.ends_with("/42") {
                v["user"]["can_merge"] = false.into()
            }
        });
    }
}
