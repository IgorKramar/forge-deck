use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use gitlab_deck::{
    app::App,
    i18n::Language,
    model::{Response, View},
    provider::Provider,
    ui,
};
use ratatui::{Terminal, backend::TestBackend};
use serde_json::{Value, json};

fn request_diff(app: &mut App) -> u64 {
    app.state.context.project = Some(json!({"id":101,"full_name":"demo/api-gateway"}));
    app.state.context.mr = Some(json!({"iid":42}));
    let effects = app.refresh();
    let [gitlab_deck::app::Effect::Fetch { id, .. }] = effects.as_slice() else {
        panic!("missing diff request")
    };
    *id
}

fn fixture(files: Value) -> App {
    let mut app = App::new("example.org".into(), true);
    app.state.context.view = View::MrDiff;
    let id = request_diff(&mut app);
    app.accept(id, Ok(Response::Json(files)));
    app
}

fn press(app: &mut App, key: KeyCode) {
    assert!(app.key(KeyEvent::new(key, KeyModifiers::NONE)).is_empty());
}

fn render(app: &App, width: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, 24)).unwrap();
    terminal.draw(|frame| ui::draw(frame, &app.state)).unwrap();
    terminal
        .backend()
        .buffer()
        .content()
        .chunks(width as usize)
        .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn diff_shortcuts_search_and_resize_share_logical_lines() {
    let mut app = fixture(json!([
        {"old_path":"old.rs","new_path":"new.rs","renamed_file":true,
         "diff":"@@ -10,2 +26,2 @@ fn main()\n normal\n-before\n+после\n@@ -30 +90 @@\n-more\n+done"},
        {"old_path":"other","new_path":"other","diff":""}
    ]));
    let unified = render(&app, 80);
    assert!(unified.contains("old.rs") && unified.contains("new.rs"));
    assert!(
        unified
            .lines()
            .any(|line| line.contains("10") && line.contains("26") && line.contains("normal"))
    );
    press(&mut app, KeyCode::Char('v'));
    let split = render(&app, 120);
    assert!(
        split
            .lines()
            .any(|line| line.contains("-before") && line.contains("+после")),
        "{split}"
    );
    assert!(render(&app, 80).contains("Unified"));
    press(&mut app, KeyCode::Char('J'));
    assert_eq!(app.state.scroll, 1);
    press(&mut app, KeyCode::Char('J'));
    assert_eq!(app.state.scroll, 5);
    press(&mut app, KeyCode::Char('K'));
    assert_eq!(app.state.scroll, 1);
    press(&mut app, KeyCode::Char('}'));
    assert!(
        app.state
            .text
            .lines()
            .nth(app.state.scroll as usize)
            .unwrap()
            .contains("other")
    );
    assert!(render(&app, 120).contains("No text patch"));
    press(&mut app, KeyCode::Char('{'));
    assert_eq!(app.state.scroll, 0);
    press(&mut app, KeyCode::Char('/'));
    app.paste("после");
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.state.scroll, 4);
    assert!(render(&app, 120).contains("+после"));
}

#[test]
fn github_page_limit_and_gitlab_warnings_are_visible() {
    let mut app = App::new("example.org".into(), true);
    app.state.context.view = View::MrDiff;
    app.state.context.page = 60;
    app.state.provider = Provider::Github;
    let id = request_diff(&mut app);
    app.accept(
        id,
        Ok(Response::Json(Value::Array(vec![
            json!({"old_path":"asset","new_path":"asset","collapsed":true});
            50
        ]))),
    );
    assert!(render(&app, 80).contains("3000"));
    press(&mut app, KeyCode::Char(']'));
    assert_eq!(app.state.context.page, 60);
    let mut app = App::new("example.org".into(), true);
    app.state.context.view = View::MrDiff;
    app.state.language = Language::Ru;
    let id = request_diff(&mut app);
    app.accept(
        id,
        Ok(Response::Json(json!([
            {"old_path":"a\n@@","new_path":"a\n@@","too_large":true},
            {"old_path":"с","new_path":"с","collapsed":true},
        ]))),
    );
    let screen = render(&app, 100);
    assert!(
        screen.contains("слишком велик") && screen.contains("скрыт"),
        "{screen}"
    );
    assert!(!app.state.text.contains("\n@@"));
}

#[test]
fn scrolling_skips_paired_rows_only_in_the_wide_main_pane() {
    let mut app = fixture(json!([{"old_path":"file","new_path":"file",
        "diff":"@@ -10,3 +10,3 @@\n-A\n-B\n+C\n+D\n unchanged"}]));
    press(&mut app, KeyCode::Char('v'));
    app.resize(110);
    app.state.scroll = 3;
    let screen = render(&app, 110);
    assert!(
        screen.contains("-B") && screen.contains("+D") && !screen.contains("-A"),
        "{screen}"
    );
    press(&mut app, KeyCode::Down);
    assert_eq!(app.state.scroll, 6);
    press(&mut app, KeyCode::Up);
    assert_eq!(app.state.scroll, 3);
    press(&mut app, KeyCode::Tab);
    assert!(render(&app, 160).contains("Unified"));
    press(&mut app, KeyCode::BackTab);
    app.resize(80);
    press(&mut app, KeyCode::Down);
    assert_eq!(app.state.scroll, 4);
    app.resize(160);
    assert!(
        render(&app, 160)
            .lines()
            .any(|line| line.contains("-A") && line.contains("+C"))
    );
    press(&mut app, KeyCode::Down);
    assert_eq!(app.state.scroll, 3);
}

#[test]
fn malformed_or_truncated_hunks_warn_without_inventing_positions() {
    for patch in [
        "@@ -1,3 +1,3 @@\n row",
        "@@ -4294967295,1 +1,2 @@\n-err",
        "@@\n+ctx",
    ] {
        let app = fixture(json!([{"old_path":"x","new_path":"x","diff":patch}]));
        assert!(render(&app, 80).contains("Incomplete"));
    }
    let patch = format!("@@ -0,0 +1,70000 @@\n{}", "+ok\n".repeat(70000));
    let mut app = fixture(json!([{"old_path":"x","new_path":"x","diff":patch}]));
    assert!(app.state.text.lines().count() <= 65536);
    press(&mut app, KeyCode::End);
    let screen = render(&app, 80);
    assert!(
        screen.contains("Partial view") && screen.contains("+ok"),
        "{screen}"
    );
}

#[test]
fn demo_diff_on_both_platforms_exposes_realistic_changes() {
    use gitlab_deck::{api::Api, app::Effect};
    for provider in [Provider::Github, Provider::Gitlab] {
        let mut app = App::new("example.org".into(), true);
        app.state.provider = provider;
        let mut api = Api::new_for(&app.state.host, true, Language::En, provider).unwrap();
        for key in [
            KeyCode::Char('1'),
            KeyCode::Enter,
            KeyCode::Char('m'),
            KeyCode::Enter,
            KeyCode::Char('d'),
        ] {
            for effect in app.key(KeyEvent::new(key, KeyModifiers::NONE)) {
                if let Effect::Fetch {
                    id,
                    request,
                    cancel,
                } = effect
                {
                    assert!(!request.is_mutation());
                    app.accept(id, api.execute(&request, &cancel));
                }
            }
        }
        assert_eq!(app.state.context.view, View::MrDiff);
        assert!(app.state.text.contains("MAX_RETRIES"));
        assert!(!app.state.text.contains("Incomplete"));
        assert!(app.state.text.contains("Renamed"));
        assert!(
            app.state.text.contains("tests/client.rs") && app.state.text.contains("tests/retry.rs")
        );
    }
}

#[test]
fn split_does_not_hide_unexpected_extra_lines() {
    let mut app = fixture(json!([{"old_path":"file","new_path":"file",
        "diff":"@@ -10,1 +10,0 @@\n-A\n+B\n@@ -12,0 +12,1 @@\n-C\n+D"}]));
    press(&mut app, KeyCode::Char('v'));
    let screen = render(&app, 120);
    for marker in ["-A", "+B", "-C", "+D"] {
        assert_eq!(screen.matches(marker).count(), 1, "{screen}");
    }
}

#[test]
fn rust_prefixes_and_wide_lines_preserve_the_source() {
    use ratatui::style::Modifier;
    let long = format!("+const MESSAGE: &str = \"{}\";", "x".repeat(70000));
    let patch = format!("@@ -0,0 +1,2 @@\n+// Message\n{long}");
    let mut app =
        fixture(json!([{"old_path":"file.rs","new_path":"file.rs","new_file":true,"diff":patch}]));
    assert!(app.state.text.contains(&long));
    let screen = render(&app, 100);
    assert!(screen.contains("Wide lines") && screen.contains("Added"));
    assert!(
        screen
            .lines()
            .any(|line| line.contains("+const MESSAGE") && line.contains('›'))
    );
    let mut terminal = Terminal::new(TestBackend::new(100, 30)).unwrap();
    terminal.draw(|frame| ui::draw(frame, &app.state)).unwrap();
    assert!(
        terminal
            .backend()
            .buffer()
            .content()
            .windows(5)
            .any(
                |span| span.iter().map(|cell| cell.symbol()).collect::<String>() == "const"
                    && span
                        .iter()
                        .all(|cell| cell.modifier.contains(Modifier::BOLD))
            )
    );
    app.state.scroll_x = u16::MAX;
    let screen = render(&app, 80);
    assert!(screen.contains("xxxx") && screen.contains("Wide lines"));
}
