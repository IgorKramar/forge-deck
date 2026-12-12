//! Native issue routes and shared read-only presentation.
use crate::{
    i18n::Language,
    model::{Context, State, View, encode, number, string},
    provider::Provider,
};
use serde_json::{Value, json};

pub(crate) fn endpoint(
    context: &Context,
    provider: Provider,
    project: Option<String>,
    page: &str,
    language: Language,
) -> Result<String, String> {
    let path = project
        .as_ref()
        .map_or_else(|| "issues".to_owned(), |base| format!("{base}/issues"));
    if context.view == View::Issues {
        return Ok(match provider {
            Provider::Github => {
                let filter = if project.is_none() {
                    "&filter=assigned"
                } else {
                    ""
                };
                format!("{path}?{page}&state=open&sort=updated&direction=desc{filter}")
            }
            Provider::Gitlab => {
                let scope = if project.is_some() {
                    "all"
                } else {
                    "assigned_to_me"
                };
                let search = encode(&context.query);
                format!(
                    "{path}?{page}&scope={scope}&state=opened&order_by=updated_at&sort=desc&search={search}"
                )
            }
        });
    }
    let Some(iid) = context.issue.filter(|n| *n > 0 && project.is_some()) else {
        return Err(language
            .text("No issue selected", "Задача не выбрана")
            .into());
    };
    Ok(match (context.view, provider) {
        (View::IssueComments, Provider::Github) => format!("{path}/{iid}/comments?{page}"),
        (View::IssueComments, Provider::Gitlab) => {
            format!(
                "{path}/{iid}/notes?{page}&sort=asc&order_by=created_at&activity_filter=only_comments"
            )
        }
        _ => format!("{path}/{iid}"),
    })
}

// The assigned feed is cross-project. Never follow a URL from a response.
// Reconstruct the project on the selected server using only the native ID or name.
pub(crate) fn project(row: &Value, provider: Provider) -> Option<Value> {
    match provider {
        Provider::Github => {
            let repo = &row["repository"];
            let name = repo["full_name"].as_str().or_else(|| {
                row["repository_url"]
                    .as_str()?
                    .split_once("/repos/")
                    .map(|(_, path)| path)
            })?;
            let (owner, slug) = name.split_once('/')?;
            if ![owner, slug].iter().all(|part| {
                !matches!(*part, "" | "." | "..")
                    && part
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
            }) {
                return None;
            }
            Some(
                json!({"id":number(repo, "id"), "name":slug, "path_with_namespace":name, "full_name":name, "default_branch":repo["default_branch"],"has_issues":repo["has_issues"]}),
            )
        }
        Provider::Gitlab => {
            let id = number(row, "project_id");
            let name = row
                .pointer("/references/full")
                .and_then(Value::as_str)
                .and_then(|r| r.split_once('#'))
                .map(|(name, _)| name.to_owned())
                .unwrap_or_else(|| format!("#{id}"));
            (id > 0).then(|| json!({"id":id, "name":name, "path_with_namespace":name}))
        }
    }
}

pub(crate) fn enabled(state: &State) -> bool {
    let Some(repo) = state
        .context
        .project
        .as_ref()
        .or_else(|| match state.context.view {
            View::Projects | View::Favorites => state.selected(),
            _ => None,
        })
    else {
        return true;
    };
    match state.provider {
        Provider::Github => repo["has_issues"] != false,
        Provider::Gitlab => {
            repo["issues_access_level"] != "disabled" && repo["issues_enabled"] != false
        }
    }
}

pub(crate) fn validate(row: &Value, state: &State) -> Result<(), String> {
    let identity = project(row, state.provider);
    let belongs = identity.is_some_and(|identity| {
        state
            .context
            .project
            .as_ref()
            .is_none_or(|active| match state.provider {
                Provider::Github => {
                    string(&identity, "full_name").eq_ignore_ascii_case(string(active, "full_name"))
                }
                Provider::Gitlab => identity["id"] == active["id"],
            })
    });
    let iid = number(row, "iid");
    if !belongs
        || iid == 0
        || state.context.issue.is_some_and(|selected| selected != iid)
        || !row["title"].is_string()
        || row.get("pull_request").is_some()
    {
        return Err(state
            .language
            .text("Unexpected issue response", "Сервер вернул неверную задачу")
            .into());
    }
    Ok(())
}

pub(crate) fn names(row: &Value, key: &str) -> String {
    let values = row[key]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|value| {
            value
                .as_str()
                .or_else(|| value["username"].as_str())
                .or_else(|| value["login"].as_str())
                .or_else(|| value["name"].as_str())
        })
        .collect::<Vec<_>>()
        .join(", ");
    if values.is_empty() {
        "—".into()
    } else {
        values
    }
}

pub(crate) fn details(row: &Value, language: Language) -> String {
    crate::tr!(
        language,
        "#{}  {}\n\nState: {}   Author: {}\nAssignees: {}\nLabels: {}\nMilestone: {}\n\n{}\n\n{}",
        "#{}  {}\n\nСтатус: {}   Автор: {}\nИсполнители: {}\nМетки: {}\nЭтап: {}\n\n{}\n\n{}",
        number(row, "iid"),
        string(row, "title"),
        string(row, "state"),
        string(&row["author"], "username"),
        names(row, "assignees"),
        names(row, "labels"),
        string(&row["milestone"], "title"),
        string(row, "description"),
        string(row, "web_url")
    )
}

// GitHub includes PRs in the raw response. Navigation uses the raw page size.
pub(crate) fn list(items: &[Value], state: &State) -> Result<Vec<Value>, String> {
    let github = state.provider == Provider::Github;
    let query = state.context.query.to_lowercase();
    let mut rows = Vec::new();
    for row in items {
        if github && row.get("pull_request").is_some() {
            continue;
        }
        validate(row, state)?;
        if !github || matches_filter(row, &query) {
            rows.push(row.clone());
        }
    }
    Ok(rows)
}

fn matches_filter(row: &Value, query: &str) -> bool {
    query.is_empty()
        || ["title", "description"]
            .iter()
            .any(|key| string(row, key).to_lowercase().contains(query))
        || ["labels", "assignees"]
            .iter()
            .any(|key| names(row, key).to_lowercase().contains(query))
}

pub(crate) fn demo(project: &Value, language: Language, provider: Provider) -> Vec<Value> {
    let name = string(project, "name");
    let (title, description) = match name {
        "api-gateway" => (
            language.text("Track p95 latency during retries", "Измерить задержку p95 при повторных запросах"),
            language.text("Export a latency histogram for each route.\n\n- [x] Measure the baseline\n- [ ] Compare results under load", "Измерить задержку для каждого маршрута.\n\n- [x] Замерить текущее время\n- [ ] Сравнить результаты под нагрузкой"),
        ),
        "web-console" => (
            language.text("Keep the active filter on reload", "Сохранять фильтр после обновления"),
            language.text("Reload the table without losing the selection.", "При обновлении таблицы сохранить выделение."),
        ),
        _ => return vec![],
    };
    let details = [
        (17, title, description, "performance", "demo"),
        (
            19,
            language.text("Document error codes", "Описать коды ошибок"),
            language.text(
                "Include an example for denied access.",
                "Добавить пример отказа в доступе.",
            ),
            "docs",
            "sam",
        ),
    ];
    details
        .into_iter()
        .map(|(iid, title, body, label, assignee)| {
            let url = string(project, "web_url");
            let mut row = match provider {
                Provider::Github => json!({
                    "number":iid,"body":body,"state":"open","user":{"login":"alex"},
                    "labels":[{"name":label}],"assignees":[{"login":assignee}],
                    "html_url": format!("https://github.com/demo/{name}/issues/{iid}"),
                    "repository_url":format!("https://api.github.com/repos/demo/{name}"),
                    "repository":project
                }),
                Provider::Gitlab => json!({
                    "iid":iid,"description":body,"state":"opened","author":{"username":"alex"},
                    "labels":[label],"assignees":[{"username":assignee}],
                    "project_id":project["id"], "web_url":format!("{url}/-/issues/{iid}"),
                    "references":{"full":format!("{}#{iid}",string(project,"path_with_namespace"))}
                }),
            };
            row["id"] = (number(project, "id") * 100 + iid as u64).into();
            row["title"] = title.into();
            row["milestone"] = json!({"title":"v0.4"});
            row["updated_at"] = "2026-10-28T02:30:00Z".into();
            row
        })
        .collect()
}

pub(crate) fn demo_comment(language: Language, provider: Provider) -> Value {
    let mut row = json!({"created_at":"2026-10-28T02:30:00Z","body":language.text("Let's include a reproducible example in the guide.", "Добавим в руководство воспроизводимый пример.")});
    match provider {
        Provider::Github => row["user"] = json!({"login":"alex"}),
        Provider::Gitlab => row["author"] = json!({"name":"alex"}),
    }
    row
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn enterprise_routes_extract_names_only() {
        let git = Provider::Github;
        let row = json!({"repository_url":"https://example.org/api/v3/repos/team/engine"});
        assert_eq!(project(&row, git).unwrap()["full_name"], "team/engine");
        for bad in [
            "../repo",
            "team/..",
            "team/foo/bar",
            "team/foo?x",
            "team/%2e",
        ] {
            assert!(project(&json!({"repository":{"full_name":bad}}), git).is_none());
        }
    }
}
