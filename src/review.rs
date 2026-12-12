//! Native review information. A missing merge or resolution state stays unknown.
use crate::{i18n::Language, issues::names, model::string, provider::Provider};
use serde_json::Value;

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
    lines.join("\n")
}

pub fn comments(rows: &[Value], lang: Language, provider: Provider) -> Result<String, String> {
    let malformed = || {
        lang.text("Unexpected review data", "Неверный формат обсуждения")
            .to_owned()
    };
    let mut lines = Vec::new();
    for row in rows {
        let notes = if provider == Provider::Github {
            std::slice::from_ref(row)
        } else {
            row["notes"].as_array().ok_or_else(malformed)?.as_slice()
        };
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
        lines.push("────────────────────────────────".into());
    }
    Ok(lines.join("\n"))
}
