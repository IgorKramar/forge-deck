use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use gitlab_deck::{
    api::Api,
    app::{App, Effect},
    i18n::Language,
    model::{Method, PAGE_SIZE, Request, Response},
    provider::Provider,
};
use serde_json::json;

fn press(app: &mut App, key: KeyCode) -> Vec<Effect> {
    app.key(KeyEvent::new(key, KeyModifiers::NONE))
}

fn read(app: &mut App, api: &mut Api, key: KeyCode) -> String {
    let mut endpoint = String::new();
    for effect in press(app, key) {
        if let Effect::Fetch {
            id,
            request,
            cancel,
        } = effect
        {
            let Request::Json {
                method: Method::Get,
                endpoint: path,
                body: None,
            } = &request
            else {
                panic!("expected a GET");
            };
            endpoint = path.clone();
            let response = api.execute(&request, &cancel);
            assert!(app.accept(id, response).is_empty());
        }
    }
    assert!(app.state.error.is_none(), "{:?}", app.state.error);
    endpoint
}

#[test]
fn read_assigned_and_project_issues_on_both_forges() {
    use KeyCode::*;
    for provider in [Provider::Github, Provider::Gitlab] {
        let github = provider == Provider::Github;
        for language in [Language::En, Language::Ru] {
            let mut app = App::new(provider.demo_host().into(), true);
            app.state.provider = provider;
            app.state.language = language;
            let mut api = Api::new_for(&app.state.host, true, language, provider).unwrap();
            let mut key = |k| read(&mut app, &mut api, k);
            let assigned = key(Char('4'));
            assert!(assigned.starts_with("issues?"));
            assert!(assigned.contains(if github {
                "filter=assigned"
            } else {
                "scope=assigned_to_me"
            }));
            let base = if github {
                "repos/demo/api-gateway/issues"
            } else {
                "projects/101/issues"
            };
            assert_eq!(key(Enter), format!("{base}/17"));
            assert!(app.state.text.contains("p95"));
            assert!(app.state.text.contains("v0.4"));
            assert!(
                app.state
                    .text
                    .contains(language.text("Assignees", "Исполнители"))
            );
            assert!(app.state.text.contains(language.text("Labels", "Метки")));
            let comments = read(&mut app, &mut api, Char('c'));
            assert!(comments.starts_with(&format!(
                "{base}/17/{}?",
                if github { "comments" } else { "notes" }
            )));
            assert!(app.state.text.contains("alex"));
            read(&mut app, &mut api, Esc);
            assert!(app.state.text.contains("p95"));
            let list = read(&mut app, &mut api, Char('i'));
            assert!(list.starts_with(&format!("{base}?")));
            assert!(app.state.rows.len() >= 2);
            read(&mut app, &mut api, Char('/'));
            app.paste("p95");
            read(&mut app, &mut api, Enter);
            assert_eq!(app.state.rows.len(), 1);
            assert_eq!(app.state.rows[0]["iid"], 17);
        }
    }
}

#[test]
fn pr_only_github_page_does_not_hide_following_issues() {
    let mut app = App::new("github.example.org".into(), false);
    app.state.provider = Provider::Github;
    let effects = press(&mut app, KeyCode::Char('4'));
    let Effect::Fetch { id, .. } = effects[0] else {
        panic!()
    };
    app.accept(
        id,
        Ok(Response::Json(json!(vec![
            json!({"pull_request":{}});
            PAGE_SIZE
        ]))),
    );
    assert!(app.state.rows.is_empty());
    let effects = press(&mut app, KeyCode::Char(']'));
    assert!(
        matches!(&effects[0], Effect::Fetch {request:Request::Json {endpoint,..},..} if endpoint.contains("&page=2"))
    );
}

#[test]
fn disabled_issue_trackers_do_not_emit_requests() {
    for provider in [Provider::Gitlab, Provider::Github] {
        let mut app = App::new(provider.demo_host().into(), false);
        app.state.provider = provider;
        let project = match provider {
            Provider::Github => json!({"id":8,"full_name":"a/b","has_issues":false}),
            Provider::Gitlab => json!({"id":8,"issues_access_level":"disabled"}),
        };
        app.state.rows = vec![project.clone()];
        assert!(press(&mut app, KeyCode::Char('i')).is_empty());
        assert!(app.state.error.is_some());
        app.state.context.project = Some(project);
        assert!(press(&mut app, KeyCode::Char('i')).is_empty());
    }
}

#[test]
fn reject_unknown_identity_and_unexpected_issue_detail() {
    let mut app = App::new("gitlab.example.org".into(), false);
    let list = press(&mut app, KeyCode::Char('4'));
    let Effect::Fetch { id, .. } = list[0] else {
        panic!()
    };
    app.accept(
        id,
        Ok(Response::Json(json!([{"iid":7,"title":"Missing project"}]))),
    );
    assert!(app.state.error.is_some());
    let list = press(&mut app, KeyCode::Char('4'));
    let Effect::Fetch { id, .. } = list[0] else {
        panic!()
    };
    app.accept(
        id,
        Ok(Response::Json(
            json!([{"iid":7,"title":"Expected","project_id":77}]),
        )),
    );
    let detail = press(&mut app, KeyCode::Enter);
    let Effect::Fetch { id, .. } = detail[0] else {
        panic!()
    };
    app.accept(
        id,
        Ok(Response::Json(
            json!({"iid":7,"title":"Unrelated","project_id":78}),
        )),
    );
    assert!(app.state.error.is_some());
    assert!(app.state.text.is_empty());
    assert!(press(&mut app, KeyCode::Char('c')).is_empty());
}

#[test]
fn github_page_filter_does_not_jump_to_the_first_page() {
    let mut app = App::new("github.example.org".into(), false);
    app.state.provider = Provider::Github;
    let _ = press(&mut app, KeyCode::Char('4'));
    app.state.context.page = 2;
    press(&mut app, KeyCode::Char('/'));
    app.paste("СЕТЬ");
    let effects = press(&mut app, KeyCode::Enter);
    let Effect::Fetch {
        id,
        request: Request::Json { endpoint, .. },
        ..
    } = &effects[0]
    else {
        panic!()
    };
    assert!(endpoint.contains("&page=2"));
    assert!(!endpoint.contains("search="));
    app.accept(*id, Ok(Response::Json(json!([
        {"title":"Привести в порядок сеть","iid":2,"repository_url":"https://example.org/api/v3/repos/team/engine"},
        {"title":"Другой заголовок","iid":3,"repository_url":"https://example.org/api/v3/repos/team/engine","labels":[{"name":"сеть"}]},
        {"title":"Просто вопрос","iid":4,"repository_url":"https://example.org/api/v3/repos/team/engine"}
    ]))));
    assert_eq!(app.state.rows.len(), 2);
}

#[test]
fn gitlab_search_keeps_the_assigned_scope_and_escapes_the_query() {
    let mut app = App::new("gitlab.example.org".into(), false);
    press(&mut app, KeyCode::Char('4'));
    press(&mut app, KeyCode::Char('/'));
    app.paste("test &scope=all");
    let effects = press(&mut app, KeyCode::Enter);
    let Effect::Fetch {
        request: Request::Json { endpoint, .. },
        ..
    } = &effects[0]
    else {
        panic!()
    };
    assert!(endpoint.contains("&scope=assigned_to_me&"));
    assert!(endpoint.ends_with("&search=test%20%26scope%3Dall"));
}

#[test]
fn language_switch_relabels_details_without_rewriting_issue_text() {
    for provider in [Provider::Gitlab, Provider::Github] {
        let mut app = App::new(provider.demo_host().into(), true);
        app.state.provider = provider;
        app.state.language = Language::En;
        let mut api = Api::new_for(&app.state.host, true, Language::En, provider).unwrap();
        read(&mut app, &mut api, KeyCode::Char('4'));
        read(&mut app, &mut api, KeyCode::Enter);
        let before = app.state.object.clone();
        api.set_language(Language::Ru);
        read(&mut app, &mut api, KeyCode::Char('L'));
        assert!(app.state.text.contains("Исполнители"));
        assert_eq!(app.state.object, before);
    }
}
