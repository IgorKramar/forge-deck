use KeyCode::*;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use gitlab_deck::{
    api::Api,
    app::{App, Effect},
    i18n::Language,
    model::{ApiError, Method, Request, Response},
    provider::Provider,
};
fn key(app: &mut App, code: KeyCode) -> Vec<Effect> {
    app.key(KeyEvent::new(code, KeyModifiers::NONE))
}
fn settle(app: &mut App, api: &mut Api, code: KeyCode) {
    let mut effects = key(app, code);
    while let Some(effect) = effects.pop() {
        if let Effect::Fetch {
            id,
            request,
            cancel,
        } = effect
        {
            effects.extend(app.accept(id, api.execute(&request, &cancel)));
        }
    }
    assert!(app.state.error.is_none(), "{:?}", app.state.error);
}

fn start(provider: Provider, issue: bool) -> (App, Api) {
    let mut app = App::new(provider.demo_host().into(), true);
    app.state.provider = provider;
    let mut api = Api::new_for(&app.state.host, true, Language::En, provider).unwrap();
    for code in [
        Char('1'),
        Char(if issue { 'i' } else { 'm' }),
        Enter,
        Char('c'),
        Char('a'),
    ] {
        settle(&mut app, &mut api, code);
    }
    assert!(app.state.popup.is_some());
    (app, api)
}

#[test]
fn comment_round_trip_requires_separate_preview_and_confirmation() {
    for provider in [Provider::Github, Provider::Gitlab] {
        for issue in [false, true] {
            let (mut app, mut api) = start(provider, issue);
            assert!(key(&mut app, Char('q')).is_empty());
            assert!(key(&mut app, Enter).is_empty());
            app.paste("Итог **OK**\r\n東京");
            settle(&mut app, &mut api, Esc);
            settle(&mut app, &mut api, Char('a'));
            settle(&mut app, &mut api, F(2));
            assert!(key(&mut app, Enter).is_empty());
            let sent = key(&mut app, F(4));
            let Effect::Fetch {
                id,
                request:
                    request @ Request::Json {
                        endpoint,
                        method: Method::Post,
                        body: Some(body),
                    },
                cancel,
            } = &sent[0]
            else {
                panic!()
            };
            assert_eq!(
                endpoint,
                match (provider, issue) {
                    (Provider::Github, true) => "repos/demo/api-gateway/issues/17/comments",
                    (Provider::Github, false) => "repos/demo/api-gateway/issues/42/comments",
                    (Provider::Gitlab, true) => "projects/101/issues/17/notes",
                    (Provider::Gitlab, false) => "projects/101/merge_requests/42/notes",
                }
            );
            assert_eq!(body["body"], "q\nИтог **OK**\n東京");
            let result = api.execute(request, cancel);
            let refresh = app.accept(*id, result);
            let Effect::Fetch {
                id,
                request,
                cancel,
            } = &refresh[0]
            else {
                panic!()
            };
            assert!(!request.is_mutation());
            app.accept(*id, api.execute(request, cancel));
            assert!(
                app.state.text.contains("q\nИтог **OK**\n東京"),
                "{}",
                app.state.text
            );
            assert!(matches!(
                key(&mut app, Char('q')).as_slice(),
                [Effect::Exit]
            ));
        }
    }
}

#[test]
fn ambiguous_result_does_not_repeat_or_lose_the_draft() {
    let (mut app, mut api) = start(Provider::Gitlab, true);
    app.paste("still here");
    settle(&mut app, &mut api, F(2));
    let sent = key(&mut app, F(4));
    let Effect::Fetch { id, .. } = sent[0] else {
        panic!()
    };
    let follow = app.accept(
        id,
        Err(ApiError {
            message: "timeout".into(),
            http_status: None,
            uncertain: true,
        }),
    );
    for effect in follow {
        let Effect::Fetch {
            id,
            request,
            cancel,
        } = effect
        else {
            panic!()
        };
        assert!(!request.is_mutation());
        app.accept(id, api.execute(&request, &cancel));
    }
    for k in [Char('a'), F(2), F(4), Enter, Esc, Char('q')] {
        assert!(key(&mut app, k).is_empty());
    }
    assert!(app.state.popup.is_some());
}

#[test]
fn no_write_on_invalid_or_changed_data() {
    let (mut app, _api) = start(Provider::Gitlab, true);
    app.paste("notes\n /approve");
    assert!(key(&mut app, F(2)).is_empty());
    key(&mut app, Esc);
    assert!(key(&mut app, Char('q')).is_empty());
    for (field, invalid) in [
        ("id", serde_json::json!(888)),
        ("locked", serde_json::json!(true)),
        ("state", serde_json::json!("closed")),
    ] {
        let (mut app, mut api) = start(Provider::Github, false);
        app.paste("hello");
        let effects = key(&mut app, F(2));
        let Effect::Fetch {
            id,
            request,
            cancel,
        } = &effects[0]
        else {
            panic!()
        };
        let Response::Json(mut data) = api.execute(request, cancel).unwrap() else {
            panic!()
        };
        data[field] = invalid;
        assert!(app.accept(*id, Ok(Response::Json(data))).is_empty());
        assert!(key(&mut app, F(4)).is_empty(), "{field}");
    }
}

#[test]
fn disconnected_worker_keeps_draft_and_releases_input() {
    for sending in [false, true] {
        let (mut app, mut api) = start(Provider::Github, false);
        app.paste("remember me");
        if sending {
            settle(&mut app, &mut api, F(2));
            assert_eq!(key(&mut app, F(4)).len(), 1);
        } else {
            assert_eq!(key(&mut app, F(2)).len(), 1);
        }
        let follow = app.worker_lost(true);
        if sending {
            assert!(
                matches!(follow.as_slice(),[Effect::Fetch{request,..}] if !request.is_mutation())
            );
            app.worker_lost(false);
        }
        assert!(!app.state.loading);
        key(&mut app, Esc);
        assert!(key(&mut app, Char('q')).is_empty());
        assert!(matches!(
            app.state.popup,
            Some(gitlab_deck::model::Popup::Comment)
        ));
        key(&mut app, F(4));
        assert!(matches!(
            key(&mut app, Char('q')).as_slice(),
            [Effect::Exit]
        ));
    }
}

#[test]
fn editor_rejects_unsafe_paste_and_json_overflow_atomically() {
    let (mut app, mut api) = start(Provider::Gitlab, false);
    app.paste("界\nline");
    key(&mut app, Up);
    key(&mut app, Left);
    key(&mut app, Char('☀'));
    app.paste(&"\"".repeat(17_000));
    assert!(key(&mut app, F(2)).is_empty());
    app.paste("\x1b]52;bad\x07");
    assert!(key(&mut app, F(2)).is_empty());
    app.paste("OK");
    settle(&mut app, &mut api, F(2));
    let sent = key(&mut app, F(4));
    let Effect::Fetch {
        request: Request::Json {
            body: Some(body), ..
        },
        ..
    } = &sent[0]
    else {
        panic!()
    };
    assert_eq!(body["body"], "☀OK界\nline");
}

#[test]
fn draft_is_bound_to_the_initial_host_and_disabled_in_read_only_mode() {
    let (mut app, mut api) = start(Provider::Github, true);
    app.paste("Never forward this");
    settle(&mut app, &mut api, F(2));
    app.state.host = "different.example.org".into();
    assert!(key(&mut app, F(4)).is_empty());
    app.state.host = Provider::Github.demo_host().into();
    app.state.read_only = true;
    assert!(key(&mut app, F(4)).is_empty());
    key(&mut app, Esc);
    key(&mut app, Esc);
    assert!(key(&mut app, Char('a')).is_empty());
    assert!(app.state.popup.is_none());
}

#[test]
fn failure_retains_body_and_a_missing_receipt_blocks_a_second_post() {
    let (mut app, mut api) = start(Provider::Github, true);
    app.paste("short");
    settle(&mut app, &mut api, F(2));
    let sent = key(&mut app, F(4));
    let Effect::Fetch { id, .. } = sent[0] else {
        panic!()
    };
    app.accept(
        id,
        Err(ApiError {
            message: "forbidden".into(),
            http_status: Some(403),
            uncertain: false,
        }),
    );
    assert!(app.state.popup.is_some());
    app.paste(" note");
    settle(&mut app, &mut api, F(2));
    let sent = key(&mut app, F(4));
    let Effect::Fetch {
        id,
        request: Request::Json {
            body: Some(body), ..
        },
        ..
    } = &sent[0]
    else {
        panic!()
    };
    assert_eq!(body["body"], "short note");
    let follow = app.accept(*id, Ok(Response::Json(serde_json::Value::Null)));
    assert!(matches!(follow.as_slice(),[Effect::Fetch{request,..}] if !request.is_mutation()));
    for k in [Char('a'), F(2), F(4), Esc, Char('q')] {
        assert!(key(&mut app, k).is_empty());
    }
}

#[test]
fn draft_never_crosses_provider_switch() {
    let (mut app, mut api) = start(Provider::Gitlab, false);
    app.paste("keep this");
    settle(&mut app, &mut api, Esc);
    assert!(
        app.connect(Provider::Github, "github.example.org".into())
            .is_empty()
    );
    assert_eq!(app.state.provider, Provider::Gitlab);
}

#[test]
fn no_review_navigation_until_details_match_search_target() {
    for provider in [Provider::Github, Provider::Gitlab] {
        for wrong_project in [false, true] {
            let mut app = App::new(provider.demo_host().into(), true);
            app.state.provider = provider;
            let mut api = Api::new_for(&app.state.host, true, Language::En, provider).unwrap();
            settle(&mut app, &mut api, Char('1'));
            settle(&mut app, &mut api, Char('m'));
            let Effect::Fetch {
                id,
                request,
                cancel,
            } = key(&mut app, Enter).pop().unwrap()
            else {
                panic!()
            };
            for ch in ['c', 'u', 'd'] {
                assert!(key(&mut app, Char(ch)).is_empty());
            }
            let Response::Json(mut value) = api.execute(&request, &cancel).unwrap() else {
                panic!()
            };
            if wrong_project {
                value["project_id"] = 999.into();
                value["_project"]["full_name"] = "other/repo".into();
            } else {
                value["iid"] = 999.into();
            }
            app.accept(id, Ok(Response::Json(value)));
            assert!(app.state.error.is_some());
            assert!(app.state.object.is_null());
            for ch in ['c', 'u', 'd'] {
                assert!(key(&mut app, Char(ch)).is_empty());
            }
        }
    }
}
