//! Session-only shortcuts. Never persist project data or use a cached row for a write.
use crate::model::{State, View, number, string};
use crate::provider::Provider;
use serde_json::{Value, json};

#[derive(Debug, Clone)]
pub struct Visit {
    pub project: Value,
    pub view: View,
    pub ci: Option<(usize, usize)>,
}

pub(crate) fn remember(state: &mut State) {
    let Some(project) = state.context.project.as_ref() else {
        return;
    };
    let id = number(project, "id");
    if id == 0 || !project["path_with_namespace"].is_string() {
        return;
    }
    let mut ci = state
        .recent
        .iter()
        .find(|r| number(&r.project, "id") == id)
        .and_then(|r| r.ci);
    state.recent.retain(|r| number(&r.project, "id") != id);
    let view = state.context.view;
    if view == View::Pipelines && state.context.page == 1 && state.context.query.is_empty() {
        let failed = state
            .rows
            .iter()
            .filter(|row| string(row, "status") == "failed")
            .count();
        ci = Some((failed, state.rows.len()));
    }
    let project = json!({"id":id,"name":project["name"],"path_with_namespace":project["path_with_namespace"],
        "default_branch":project["default_branch"],"full_name":project["full_name"]});
    state.recent.insert(0, Visit { project, view, ci });
    state.recent.truncate(12);
}

#[derive(Clone, Copy)]
pub(crate) enum Action {
    Key(char),
    Open(usize),
}

pub(crate) struct Command {
    pub key: String,
    pub label: String,
    pub detail: String,
    pub action: Action,
}

pub(crate) fn commands(state: &State, query: &str) -> Vec<Command> {
    let l = state.language;
    let mut entries = Vec::new();
    for (i, visit) in state.recent.iter().enumerate() {
        let star = state.favorites.contains(&number(&visit.project, "id"));
        let mut detail = state.title(visit.view).to_owned();
        if let Some((bad, total)) = visit.ci {
            detail.push_str(&crate::tr!(
                l,
                " · last CI: {bad}/{total} failed",
                " · прошлый CI: {bad}/{total} с ошибкой"
            ));
        }
        entries.push(Command {
            key: if star { "*" } else { "↗" }.into(),
            label: string(&visit.project, "path_with_namespace").into(),
            detail,
            action: Action::Open(i),
        });
    }
    let project = state.context.project.as_ref().or_else(|| {
        if matches!(state.context.view, View::Projects | View::Favorites) {
            state.selected().filter(|r| r["_unavailable"] != true)
        } else {
            None
        }
    });
    let mut push = |key: char, label: &str, detail: &str| {
        entries.push(Command {
            key: key.to_string(),
            label: label.into(),
            detail: detail.into(),
            action: Action::Key(key),
        })
    };
    push(
        'F',
        state.title(View::Favorites),
        &state.favorites.len().to_string(),
    );
    push('4', l.text("Assigned issues", "Мои задачи"), &state.host);
    push(
        '3',
        if state.provider == Provider::Github {
            l.text("My pull requests", "Мои pull request")
        } else {
            l.text("Open merge requests", "Открытые merge request")
        },
        state.provider.name(),
    );
    push(
        '5',
        if state.provider == Provider::Github {
            l.text("Unread notifications", "Непрочитанные уведомления")
        } else {
            l.text("Pending to-dos", "Ожидают внимания")
        },
        state.provider.name(),
    );
    push('1', state.title(View::Projects), &state.host);
    push('2', state.title(View::Groups), &state.host);
    if let Some(repo) = project {
        let name = string(repo, "name");
        for (key, view) in [
            ('p', View::Pipelines),
            ('m', View::MergeRequests),
            ('f', View::Repository),
            ('b', View::Branches),
            ('s', View::Settings),
        ] {
            push(key, state.title(view), name);
        }
        if crate::issues::enabled(state) {
            push('i', l.text("Project issues", "Задачи проекта"), name);
        }
        push('h', l.text("Commit history", "История коммитов"), name);
        push('t', l.text("Releases", "Релизы"), name);
    }
    push(
        'G',
        l.text("Switch platform", "Сменить платформу"),
        state.provider.toggle().name(),
    );
    push('H', l.text("Change server", "Сменить сервер"), &state.host);
    push('T', l.text("Next theme", "Сменить тему"), "");
    push('L', l.text("Language", "Язык"), "EN / RU");
    let filter = query.to_lowercase();
    entries.retain(|e| {
        e.key == query
            || e.label.to_lowercase().contains(&filter)
            || e.detail.to_lowercase().contains(&filter)
    });
    entries.sort_by_key(|entry| entry.key != query);
    entries
}
