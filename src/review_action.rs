//! Provider-specific review writes. The caller validates the viewer, permissions
//! and freshness of the preview. Neither forge promises compare-and-swap on a reply.
use crate::{
    model::{Method, Request, Response},
    provider::Provider,
};
use serde_json::{Value, json};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Action {
    Inline(Value),
    Reply(Value),
    Approve,
    Changes,
    Comment,
    Merge,
}

fn sha(value: &Value) -> Option<&str> {
    value.as_str().filter(|s| {
        matches!(s.len(), 40 | 64)
            && s.bytes().all(|b| b.is_ascii_hexdigit())
            && !s.bytes().all(|b| b == b'0')
    })
}

/// Pin both sides. GitLab's three SHAs have distinct meanings and may not
/// be populated yet when the merge request is first opened.
pub(crate) fn revision(provider: Provider, mr: &Value) -> Option<Value> {
    if [mr, &mr["head"], &mr["base"], &mr["diff_refs"]]
        .iter()
        .any(|v| v["_unsafe_binding"] == true)
    {
        return None;
    }
    match provider {
        Provider::Github => Some(json!({
            "head_sha": sha(&mr["head"]["sha"])?,
            "base_sha": sha(&mr["base"]["sha"])?,
        })),
        Provider::Gitlab => {
            let refs = &mr["diff_refs"];
            let head = sha(&refs["head_sha"])?;
            if sha(&mr["sha"])? != head {
                return None;
            }
            Some(json!({
                "head_sha": head,
                "base_sha": sha(&refs["base_sha"])?,
                "start_sha": sha(&refs["start_sha"])?,
            }))
        }
    }
}

fn positive(v: &Value) -> Option<u64> {
    v.as_u64().filter(|&n| n != 0)
}

fn segment(s: &str) -> bool {
    !matches!(s, "" | "." | "..")
        && s.len() <= 255
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
}

fn endpoint(provider: Provider, mr: &Value) -> Option<String> {
    match provider {
        Provider::Github => {
            let name = mr["base"]["repo"]["full_name"].as_str()?;
            let (owner, repo) = name.split_once('/')?;
            let n = positive(mr.get("number").unwrap_or(&mr["iid"]))?;
            (segment(owner)
                && segment(repo)
                && mr.get("iid").is_none_or(|v| positive(v) == Some(n)))
            .then(|| format!("repos/{name}/pulls/{n}"))
        }
        Provider::Gitlab => Some(format!(
            "projects/{}/merge_requests/{}",
            positive(&mr["project_id"])?,
            positive(&mr["iid"])?
        )),
    }
}

fn path(v: &Value) -> Option<&str> {
    v.as_str().filter(|s| {
        !s.chars().any(char::is_control)
            && s.split('/').all(|part| !matches!(part, "" | "." | ".."))
    })
}

fn inline(
    provider: Provider,
    rev: Value,
    anchor: &Value,
    body: &str,
) -> Option<(&'static str, Value)> {
    let old = path(&anchor["old_path"])?;
    let new = path(&anchor["new_path"])?;
    let line = |key| match &anchor[key] {
        Value::Null => Some(None),
        v => Some(Some(u32::try_from(positive(v)?).ok()?)),
    };
    let before = line("old_line")?;
    let after = line("new_line")?;
    let number = after.or(before)?;
    match provider {
        Provider::Github => {
            // 'path' is the name from the PR files endpoint, including renames.
            // Context lines are anchored on the right, deletions on the left.
            let side = if after.is_some() { "RIGHT" } else { "LEFT" };
            Some((
                "comments",
                json!({
                    "body":body, "commit_id":rev["head_sha"], "path":new, "line":number, "side":side
                }),
            ))
        }
        Provider::Gitlab => {
            let mut position = rev;
            position["position_type"] = "text".into();
            position["old_path"] = old.into();
            position["new_path"] = new.into();
            // The absent side must be omitted, not encoded as null.
            if let Some(n) = before {
                position["old_line"] = n.into();
            }
            if let Some(n) = after {
                position["new_line"] = n.into();
            }
            Some(("discussions", json!({"body":body, "position":position})))
        }
    }
}

pub(crate) fn request(
    provider: Provider,
    detail: &str,
    mr: &Value,
    action: &Action,
    body: &str,
) -> Option<Request> {
    if !detail.eq_ignore_ascii_case(&endpoint(provider, mr)?) {
        return None;
    }
    let rev = revision(provider, mr)?;
    let head = &rev["head_sha"];
    let post = |suffix: &str, payload| Request::Json {
        endpoint: format!("{detail}/{suffix}"),
        method: Method::Post,
        body: Some(payload),
    };
    if body.trim().is_empty() && !matches!(action, Action::Approve | Action::Merge)
        || provider == Provider::Gitlab && body.lines().any(|s| s.trim_start().starts_with('/'))
    {
        return None;
    }
    let req = match (provider, action) {
        (_, Action::Inline(a)) => {
            let (suffix, payload) = inline(provider, rev, a, body)?;
            post(suffix, payload)
        }
        (Provider::Github, Action::Reply(a)) => {
            let root = positive(&a["id"])?;
            post(&format!("comments/{root}/replies"), json!({"body":body}))
        }
        (Provider::Gitlab, Action::Reply(a)) => {
            let id = a["id"].as_str().filter(|s| segment(s))?;
            post(&format!("discussions/{id}/notes"), json!({"body":body}))
        }
        (_, Action::Merge) if body.is_empty() => {
            let payload = match provider {
                Provider::Github => json!({"sha":head, "merge_method":"merge"}),
                Provider::Gitlab => json!({"sha":head, "should_remove_source_branch":false}),
            };
            Request::put(format!("{detail}/merge"), payload)
        }
        (Provider::Gitlab, Action::Approve) if body.is_empty() => {
            post("approve", json!({"sha":head}))
        }
        (Provider::Github, kind) => {
            let event = match kind {
                Action::Approve => "APPROVE",
                Action::Changes => "REQUEST_CHANGES",
                Action::Comment => "COMMENT",
                _ => return None,
            };
            let mut payload = json!({"event":event, "commit_id":head});
            if !body.is_empty() {
                payload["body"] = body.into();
            }
            post("reviews", payload)
        }
        _ => return None,
    };
    Some(req)
}

/// Check the shape of an acknowledgement. Missing or pending state is
/// ambiguous, never permission to replay the request.
pub(crate) fn receipt(provider: Provider, action: &Action, response: &Response) -> bool {
    let Response::Json(v) = response else {
        return false;
    };
    let identified = positive(&v["id"]).is_some();
    let note = |n: &Value| positive(&n["id"]).is_some() && n["body"].is_string();
    match (provider, action) {
        (Provider::Github, Action::Merge) => v["merged"] == true && sha(&v["sha"]).is_some(),
        (Provider::Gitlab, Action::Merge) => identified && v["state"] == "merged",
        (Provider::Gitlab, Action::Approve) => {
            identified
                && v.get("user_has_approved")
                    .is_none_or(|approved| approved == true)
                && v["approved_by"]
                    .as_array()
                    .is_some_and(|users| users.iter().any(|u| positive(&u["user"]["id"]).is_some()))
        }
        (Provider::Github, Action::Inline(_)) => note(v) && sha(&v["commit_id"]).is_some(),
        (Provider::Github, Action::Reply(a)) => {
            note(v) && positive(&v["in_reply_to_id"]).is_some() && v["in_reply_to_id"] == a["id"]
        }
        (Provider::Gitlab, Action::Inline(_)) => {
            v["id"].as_str().is_some_and(segment)
                && v["notes"]
                    .as_array()
                    .and_then(|n| n.first())
                    .is_some_and(note)
        }
        (Provider::Gitlab, Action::Reply(_)) => note(v),
        (Provider::Github, kind) => {
            let state = match kind {
                Action::Approve => "APPROVED",
                Action::Changes => "CHANGES_REQUESTED",
                Action::Comment => "COMMENTED",
                _ => return false,
            };
            identified && v["state"] == state && sha(&v["commit_id"]).is_some()
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Action::*;
    use Provider::*;

    const HEAD: &str = "1111111111111111111111111111111111111111";
    const BASE: &str = "2222222222222222222222222222222222222222";
    const START: &str = "3333333333333333333333333333333333333333";
    const PR: &str = "repos/demo/deck/pulls/4";
    const MR: &str = "projects/8/merge_requests/4";

    fn fixture(provider: Provider) -> (&'static str, Value) {
        match provider {
            Github => (
                PR,
                json!({"iid":4,"number":4,"head":{"sha":HEAD},
                "base":{"sha":BASE,"repo":{"full_name":"demo/deck"}}}),
            ),
            Gitlab => (
                MR,
                json!({"iid":4,"project_id":8,"sha":HEAD,
                "diff_refs":{"head_sha":HEAD,"base_sha":BASE,"start_sha":START}}),
            ),
        }
    }

    fn build(provider: Provider, action: &Action, body: &str) -> Option<Request> {
        let (detail, mr) = fixture(provider);
        request(provider, detail, &mr, action, body)
    }

    fn payload(provider: Provider, action: &Action, text: &str, suffix: &str) -> Value {
        let Some(Request::Json {
            endpoint,
            method,
            body: Some(body),
        }) = build(provider, action, text)
        else {
            panic!("missing request")
        };
        assert_eq!(
            method,
            if *action == Merge {
                Method::Put
            } else {
                Method::Post
            }
        );
        assert_eq!(endpoint, format!("{}/{suffix}", fixture(provider).0));
        body
    }

    #[test]
    fn inline_uses_absolute_numbers_without_zero_or_null_placeholders() {
        for (old, new, side) in [
            (Some(8), None, "LEFT"),
            (None, Some(12), "RIGHT"),
            (Some(8), Some(12), "RIGHT"),
        ] {
            let anchor = Inline(
                json!({"old_path":"old","new_path":"src/новый.rs","old_line":old,"new_line":new}),
            );
            assert_eq!(
                payload(Github, &anchor, "?", "comments"),
                json!({"commit_id":HEAD,"path":"src/новый.rs","body":"?","line":new.or(old),"side":side})
            );
            let mut pos = json!({"base_sha":BASE,"head_sha":HEAD,"start_sha":START,"position_type":"text","old_path":"old","new_path":"src/новый.rs"});
            if let Some(n) = old {
                pos["old_line"] = n.into();
            }
            if let Some(n) = new {
                pos["new_line"] = n.into();
            }
            assert_eq!(
                payload(Gitlab, &anchor, "?", "discussions"),
                json!({"position":pos,"body":"?"})
            );
        }
    }

    #[test]
    fn replies_never_fall_back_to_an_unrelated_comment() {
        let root = Reply(json!({"id":817}));
        let thread = Reply(json!({"id":"review1"}));
        assert_eq!(
            payload(Github, &root, "ok", "comments/817/replies"),
            json!({"body":"ok"})
        );
        assert_eq!(
            payload(Gitlab, &thread, "ok", "discussions/review1/notes"),
            json!({"body":"ok"})
        );
        assert!(build(Github, &thread, "ok").is_none());
        assert!(build(Gitlab, &root, "ok").is_none());
        assert!(build(Gitlab, &thread, "hey\n /merge").is_none());
        for id in ["", "..", "one/two", "id?x=1", "%2f"] {
            assert!(build(Gitlab, &Reply(json!({"id":id})), "ok").is_none());
        }
    }

    #[test]
    fn no_implicit_pending_review_or_unsupported_gitlab_decision() {
        for (action, event, state) in [
            (Approve, "APPROVE", "APPROVED"),
            (Changes, "REQUEST_CHANGES", "CHANGES_REQUESTED"),
            (Comment, "COMMENT", "COMMENTED"),
        ] {
            assert_eq!(
                payload(Github, &action, "review", "reviews"),
                json!({"body":"review","event":event,"commit_id":HEAD})
            );
            assert!(receipt(
                Github,
                &action,
                &Response::Json(json!({"id":1,"state":state,"commit_id":HEAD}))
            ));
            assert!(!receipt(
                Github,
                &action,
                &Response::Json(json!({"id":1,"state":"PENDING","commit_id":HEAD}))
            ));
            assert!(build(Gitlab, &action, "review").is_none());
            if action != Approve {
                assert!(build(Github, &action, " ").is_none());
                assert!(build(Gitlab, &action, "").is_none());
            }
        }
        assert_eq!(
            payload(Github, &Approve, "", "reviews"),
            json!({"commit_id":HEAD,"event":"APPROVE"})
        );
        assert_eq!(
            payload(Gitlab, &Approve, "", "approve"),
            json!({"sha":HEAD})
        );
    }

    #[test]
    fn same_head_and_changed_base_is_a_different_review() {
        for (provider, key) in [
            (Github, "/base/sha"),
            (Gitlab, "/diff_refs/base_sha"),
            (Gitlab, "/diff_refs/start_sha"),
        ] {
            let (detail, mut mr) = fixture(provider);
            let original = revision(provider, &mr).unwrap();
            *mr.pointer_mut(key).unwrap() = "4".repeat(40).into();
            assert_ne!(original, revision(provider, &mr).unwrap());
            *mr.pointer_mut(key).unwrap() = Value::Null;
            assert!(request(provider, detail, &mr, &Merge, "").is_none());
        }
        let (_, mut mr) = fixture(Gitlab);
        mr["sha"] = BASE.into();
        assert!(revision(Gitlab, &mr).is_none());
    }

    #[test]
    fn reject_invalid_targets_and_bad_positions() {
        for provider in [Github, Gitlab] {
            let (detail, mut mr) = fixture(provider);
            assert!(request(provider, &format!("{detail}0"), &mr, &Approve, "").is_none());
            assert!(request(provider, &format!("{detail}?"), &mr, &Approve, "").is_none());
            mr["iid"] = 5.into();
            assert!(request(provider, detail, &mr, &Approve, "").is_none());
            for n in [
                json!(null),
                json!(0),
                json!(-1),
                json!(1u64 << 32),
                json!("4"),
            ] {
                let action = Inline(json!({"new_path":"a","old_path":"a","new_line":n}));
                assert!(build(provider, &action, "text").is_none());
            }
            for bad in ["abcd", &"0".repeat(40), &"g".repeat(40)] {
                let (_, mut mr) = fixture(provider);
                mr["head"]["sha"] = bad.into();
                mr["sha"] = bad.into();
                mr["diff_refs"]["head_sha"] = bad.into();
                assert!(request(provider, detail, &mr, &Merge, "").is_none());
            }
        }
    }

    #[test]
    fn only_direct_merges_with_a_server_side_head_guard() {
        assert_eq!(
            payload(Github, &Merge, "", "merge"),
            json!({"sha":HEAD,"merge_method":"merge"})
        );
        assert_eq!(
            payload(Gitlab, &Merge, "", "merge"),
            json!({"sha":HEAD,"should_remove_source_branch":false})
        );
        for provider in [Github, Gitlab] {
            assert!(build(provider, &Merge, "silently discarded").is_none());
            assert!(!receipt(
                provider,
                &Merge,
                &Response::Json(json!({"id":1,"state":"opened","merged":false}))
            ));
        }
        assert!(receipt(
            Github,
            &Merge,
            &Response::Json(json!({"merged":true,"sha":HEAD}))
        ));
        assert!(receipt(
            Gitlab,
            &Merge,
            &Response::Json(json!({"id":1,"state":"merged"}))
        ));
    }

    #[test]
    fn ambiguous_acknowledgements_are_not_success() {
        for provider in [Github, Gitlab] {
            for action in [
                Approve,
                Changes,
                Comment,
                Merge,
                Inline(json!({})),
                Reply(json!({"id":4})),
            ] {
                assert!(!receipt(provider, &action, &Response::Json(Value::Null)));
                assert!(!receipt(
                    provider,
                    &action,
                    &Response::Json(json!({"id":1}))
                ));
            }
        }
        let reply = Reply(json!({"id":4}));
        assert!(!receipt(
            Github,
            &reply,
            &Response::Json(json!({"id":1,"in_reply_to_id":7,"body":"ok"}))
        ));
        assert!(receipt(
            Github,
            &reply,
            &Response::Json(json!({"id":1,"in_reply_to_id":4,"body":"ok"}))
        ));
        let mut approval =
            json!({"id":1,"approved_by":[{"user":{"id":99}}],"user_has_approved":false});
        assert!(!receipt(
            Gitlab,
            &Approve,
            &Response::Json(approval.clone())
        ));
        approval["user_has_approved"] = true.into();
        assert!(receipt(Gitlab, &Approve, &Response::Json(approval)));
    }
}
