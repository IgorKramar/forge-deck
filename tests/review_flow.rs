use crossterm::event::{
    KeyCode::{self, *},
    KeyEvent, KeyModifiers,
};
use gitlab_deck::{
    api::Api,
    app::{App, Effect},
    i18n::Language,
    model::{Popup, View},
    provider::Provider,
};

struct Session(App, Api);
impl Session {
    fn start(p: Provider) -> Self {
        let mut a = App::new(p.demo_host().into(), true);
        a.state.provider = p;
        let mut session = Self(
            a,
            Api::new_for(p.demo_host(), true, Language::En, p).unwrap(),
        );
        session.keys("1m\r");
        assert_eq!(session.0.state.context.view, View::MrDetails);
        session
    }
    fn keys(&mut self, keys: &str) {
        for c in keys.chars() {
            assert_eq!(self.key(if c == '\r' { Enter } else { Char(c) }), 0);
        }
    }
    fn key(&mut self, k: KeyCode) -> u32 {
        let app = &mut self.0;
        let mut effects = app.key(KeyEvent::new(k, KeyModifiers::NONE));
        let mut writes = 0;
        while let Some(effect) = effects.pop() {
            if let Effect::Fetch {
                id,
                request,
                cancel,
            } = effect
            {
                writes += request.is_mutation() as u32;
                let response = self.1.execute(&request, &cancel);
                effects.extend(app.accept(id, response));
            }
        }
        assert!(app.state.error.is_none(), "{k:?}: {:?}", app.state.error);
        writes
    }
    fn send(&mut self, text: &str) {
        assert!(matches!(self.0.state.popup, Some(Popup::Comment)));
        if !text.is_empty() {
            self.0.paste(text)
        }
        assert_eq!(self.key(F(4)), 0);
        assert_eq!(self.key(F(2)), 0);
        assert_eq!(self.key(Enter), 0);
        assert_eq!(self.key(F(4)), 1);
        assert_eq!(self.key(F(4)), 0);
        assert!(self.0.state.popup.is_none());
    }
}
#[test]
fn inline_reply_review_and_merge() {
    for provider in [Provider::Github, Provider::Gitlab] {
        let mut session = Session::start(provider);
        session.keys("djja");
        session.send("Код · 日本語");
        session.keys("u");
        assert!(
            session.0.state.text.contains("Код · 日本語"),
            "{}",
            session.0.state.text
        );
        session.keys("a");
        session.send("Reply to thread");
        assert!(session.0.state.text.contains("Reply to thread"));
        session.key(Esc);
        session.key(Esc);
        assert_eq!(session.0.state.context.view, View::MrDetails);
        if provider == Provider::Github {
            session.keys("C");
            session.send("No decision");
            session.keys("X");
            session.send("Please add tests");
        } else {
            session.keys("CX");
            assert!(session.0.state.popup.is_none());
        }
        session.keys("A");
        session.send("");
        session.keys("M");
        session.send("");
        assert_eq!(session.0.state.object["state"], "merged");
        session.keys("M");
        assert!(session.0.state.popup.is_none());
    }
}
#[test]
fn read_only_and_missing_positions_never_open_an_editor() {
    for provider in [Provider::Github, Provider::Gitlab] {
        let mut s = Session::start(provider);
        s.0.state.read_only = true;
        for k in ['A', 'M', 'C', 'X'] {
            assert!(
                s.0.key(KeyEvent::new(Char(k), KeyModifiers::NONE))
                    .is_empty()
            );
            assert!(s.0.state.popup.is_none());
        }
        let mut s = Session::start(provider);
        s.keys("da");
        assert!(s.0.state.popup.is_none());
    }
}
