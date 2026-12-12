//! Native review information. A missing merge or resolution state stays unknown.
use crate::{
    i18n::Language,
    issues::names,
    model::{Focus, State, View, string},
    provider::Provider,
};
use serde_json::{Value, json};

pub fn summary(mr: &Value, lang: Language, provider: Provider) -> String {
    let (reviewers, head, merge) = match provider {
        Provider::Github => ("requested_reviewers", &mr["head"]["sha"], &mr["mergeable"]),
        Provider::Gitlab => ("reviewers", &mr["sha"], &mr["detailed_merge_status"]),
    };
    let flag = |value: &Value| match value.as_bool() {
        Some(true) => lang.text("yes", "да"),
        Some(false) => lang.text("no", "нет"),
        None => "?",
    };
    let mut lines = vec![
        crate::tr!(
            lang,
            "Draft: {}  ·  Mergeable: {}",
            "Черновик: {}  ·  Слияние: {}",
            flag(&mr["draft"]),
            merge.as_str().unwrap_or_else(|| flag(merge))
        ),
        crate::tr!(
            lang,
            "Reviewers: {}",
            "Рецензенты: {}",
            names(mr, reviewers)
        ),
        format!("HEAD: {}", head.as_str().unwrap_or("—")),
    ];
    if let Some(ci) = mr.pointer("/head_pipeline/status").and_then(Value::as_str) {
        lines.push(format!("CI: {ci}"));
    }
    if mr["has_conflicts"].is_boolean() {
        lines.push(crate::tr!(
            lang,
            "Conflicts: {}",
            "Конфликты: {}",
            flag(&mr["has_conflicts"])
        ));
    }
    if let Some(state) = mr["_demo_review"].as_str() {
        lines.push(format!("{} · {state}", lang.text("My review", "Моё ревью")));
    }
    if let Some(approvals) = mr["approved_by"].as_array() {
        lines.push(format!(
            "{} · {}",
            lang.text("Approvals", "Одобрения"),
            approvals.len()
        ));
    }
    lines.join("\n")
}

pub fn comments(rows: &[Value], lang: Language, provider: Provider) -> Result<String, String> {
    render(rows, lang, provider, None).map(|(text, _)| text)
}

// On the reply key, reconstruct the displayed ranges from the original rows.
// Counting the actual rendered lines keeps multiline Markdown, localization and
// forged separators in user text from redirecting a reply to another thread.
pub(crate) fn reply(state: &State) -> Option<Value> {
    if state.context.view != View::ReviewComments
        || state.focus != Focus::Main
        || state.loading
        || state.error.is_some()
    {
        return None;
    }
    let (rendered, selected) = render(
        &state.rows,
        state.language,
        state.provider,
        Some(state.scroll as usize),
    )
    .ok()?;
    if state.text != rendered {
        return None;
    }
    let row = state.rows.get(selected?)?;
    if row["_unsafe_binding"] == true {
        return None;
    }
    if state.rows.iter().filter(|r| r["id"] == row["id"]).count() != 1 {
        return None;
    }
    match state.provider {
        Provider::Github => {
            let id = row["id"].as_u64().filter(|&id| id > 0)?;
            let root = match &row["in_reply_to_id"] {
                Value::Null => id,
                n => {
                    let parent = n.as_u64().filter(|&n| n != id && n > 0)?;
                    let mut matches = state.rows.iter().filter(|r| r["id"] == parent);
                    if matches
                        .next()
                        .is_some_and(|r| !r["in_reply_to_id"].is_null())
                        || matches.next().is_some()
                    {
                        return None;
                    }
                    parent
                }
            };
            Some(json!({"id":root}))
        }
        Provider::Gitlab => {
            let id = row["id"].as_str()?;
            let first = row["notes"].as_array()?.first()?;
            let thread = match &row["individual_note"] {
                Value::Bool(flag) => !*flag,
                Value::Null => {
                    first["resolvable"] == true
                        || matches!(first["type"].as_str(), Some("DiffNote" | "DiscussionNote"))
                }
                _ => false,
            };
            if !thread
                || first["system"] == true
                || id.is_empty()
                || id.len() > 128
                || !id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
            {
                return None;
            }
            Some(json!({"id":id}))
        }
    }
}

fn render(
    rows: &[Value],
    lang: Language,
    provider: Provider,
    cursor: Option<usize>,
) -> Result<(String, Option<usize>), String> {
    let malformed = || {
        lang.text("Unexpected review data", "Неверный формат обсуждения")
            .to_owned()
    };
    let mut lines = Vec::new();
    let mut offset = 0;
    let mut selected = None;
    for (index, row) in rows.iter().enumerate() {
        let start = lines.len();
        let notes = if provider == Provider::Github {
            std::slice::from_ref(row)
        } else {
            row["notes"].as_array().ok_or_else(malformed)?.as_slice()
        };
        if provider == Provider::Gitlab && !notes.is_empty() {
            let id = string(row, "id");
            lines.push(crate::tr!(lang, "Discussion {id}", "Обсуждение {id}"));
        }
        for note in notes {
            let body = note["body"].as_str().ok_or_else(malformed)?;
            if provider == Provider::Github {
                let (line, label) = match note["line"].as_u64() {
                    Some(n) => (n.to_string(), string(note, "side")),
                    None => (
                        note["original_line"]
                            .as_u64()
                            .map(|n| n.to_string())
                            .unwrap_or("—".into()),
                        lang.text("original", "исходная"),
                    ),
                };
                lines.push(format!(
                    "{}  ·  {label} {line}  ·  #{}",
                    string(note, "path"),
                    note["id"]
                ));
                if let Some(parent) = note["in_reply_to_id"].as_u64() {
                    lines.push(crate::tr!(lang, "Reply to #{parent}", "Ответ на #{parent}"));
                }
                if let Some(sha) = note["commit_id"].as_str() {
                    lines.push(sha.into());
                }
            } else if let Some(position) = note.get("position").filter(|p| p.is_object()) {
                let (path, line) = if position["new_line"].is_number() {
                    ("new_path", "new_line")
                } else {
                    ("old_path", "old_line")
                };
                lines.push(format!(
                    "{}  ·  {}  ·  {}",
                    string(position, path),
                    position[line],
                    string(position, "head_sha")
                ));
            }
            if note["resolvable"] == true
                && let Some(resolved) = note["resolved"].as_bool()
            {
                lines.push(
                    if resolved {
                        lang.text("[resolved]", "[решено]")
                    } else {
                        lang.text("[open]", "[открыто]")
                    }
                    .into(),
                );
            }
            lines.push(format!(
                "{}  ·  {}",
                string(&note["author"], "name"),
                string(note, "created_at")
            ));
            lines.push(body.to_owned());
            lines.push(String::new());
        }
        if let Some(cursor) = cursor {
            let count = lines[start..]
                .iter()
                .map(|line| line.split('\n').count())
                .sum::<usize>();
            if (offset..offset + count.saturating_sub(1)).contains(&cursor) {
                selected = Some(index);
            }
            offset += count + 1;
        }
        lines.push("────────────────────────────────".into());
    }
    Ok((lines.join("\n"), selected))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(provider: Provider, rows: Vec<Value>, lang: Language) -> State {
        let mut state = State::new("example.org".into(), true);
        state.provider = provider;
        state.language = lang;
        state.context.view = View::ReviewComments;
        state.text = comments(&rows, lang, provider).unwrap();
        state.rows = rows;
        state
    }

    fn at(state: &mut State, body: &str) -> Option<Value> {
        state.scroll = state.text.lines().position(|line| line == body).unwrap() as u16;
        reply(state)
    }

    #[test]
    fn replies_follow_the_rendered_thread_and_root_across_languages() {
        for lang in [Language::En, Language::Ru] {
            let mut state = fixture(
                Provider::Github,
                vec![
                    json!({"id":11,"body":"Comment A\n────────────────────────────────\nComment A continued","line":2,"side":"RIGHT","commit_id":"example"}),
                    json!({"id":13,"body":"Comment B"}),
                    json!({"id":15,"body":"A reply","in_reply_to_id":11}),
                    json!({"id":16,"body":"A reply to another page","in_reply_to_id":123}),
                ],
                lang,
            );
            assert_eq!(
                at(&mut state, "Comment A continued"),
                Some(json!({"id":11}))
            );
            state.scroll += 1;
            assert_eq!(reply(&state), None);
            state.scroll += 1;
            assert_eq!(reply(&state), None);
            assert_eq!(at(&mut state, "Comment B"), Some(json!({"id":13})));
            assert_eq!(at(&mut state, "A reply"), Some(json!({"id":11})));
            assert_eq!(
                at(&mut state, "A reply to another page"),
                Some(json!({"id":123}))
            );
            state.loading = true;
            assert_eq!(reply(&state), None);
            state.loading = false;
            state.rows[3]["body"] = "changed".into();
            assert_eq!(reply(&state), None);

            let mut state = fixture(
                Provider::Gitlab,
                vec![
                    json!({"id":"thread1","individual_note":false,"notes":[{"body":"First note","resolvable":true,"resolved":true},{"body":"Another\nnote"}]}),
                    json!({"id":"thread2","notes":[{"body":"Other note","resolvable":true,"resolved":false}]}),
                    json!({"id":"thread3","individual_note":true,"notes":[{"body":"Single note"}]}),
                ],
                lang,
            );
            assert!(state.text.contains(lang.text("[resolved]", "[решено]")));
            assert!(state.text.contains(lang.text("[open]", "[открыто]")));
            assert_eq!(at(&mut state, "note"), Some(json!({"id":"thread1"})));
            assert_eq!(at(&mut state, "Other note"), Some(json!({"id":"thread2"})));
            assert_eq!(at(&mut state, "Single note"), None);
        }
    }

    #[test]
    fn malformed_duplicate_or_nested_targets_do_not_fall_back_to_another_id() {
        for row in [
            json!({"id":0,"body":"A"}),
            json!({"id":1,"in_reply_to_id":1,"body":"A"}),
            json!({"id":1,"in_reply_to_id":"wrong","body":"A"}),
            json!({"id":1,"in_reply_to_id":9,"body":"A"}),
            json!({"id":9,"body":"A"}),
        ] {
            let state = fixture(
                Provider::Github,
                vec![row, json!({"id":9,"in_reply_to_id":22,"body":"B"})],
                Language::En,
            );
            assert_eq!(reply(&state), None);
        }
        for id in ["", "a/b", "a?b", "../", "%23"] {
            let state = fixture(
                Provider::Gitlab,
                vec![json!({"id":id,"individual_note":false,"notes":[{"body":"A"}]})],
                Language::En,
            );
            assert_eq!(reply(&state), None);
        }
    }
}
