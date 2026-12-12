//! One active editor. Disk records stay scoped to the viewer and destination.
mod guard;
mod recovery;
use crate::{
    i18n::Language,
    review_action::{self, Action},
};
use crate::{
    model::{ApiError, Method, Popup, Request, Response, State, View, number, string},
    provider::Provider,
};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
pub use guard::Check;
use serde_json::{Value, json};
use std::fmt;
use std::rc::Rc;

const LIMIT: usize = 32 * 1024;

#[derive(Clone, PartialEq, Eq)]
struct Target {
    provider: Provider,
    host: String,
    project: String,
    path: String,
    detail: String,
    id: u64,
    iid: u64,
    issue: bool,
    demo: bool,
    project_id: Option<u64>,
    action: Option<Action>,
    revision: Value,
    branches: Value,
}
impl Target {
    fn new(state: &State, action: Option<Action>) -> Option<Self> {
        let c = &state.context;
        let repo = c.project.as_ref()?;
        let issue = c.view == View::IssueComments;
        let (iid, id) = match c.view {
            View::IssueComments => (c.issue?, c.issue_id?),
            View::MrNotes | View::MrDetails | View::MrDiff | View::ReviewComments => {
                let mr = c.mr.as_ref()?;
                (number(mr, "iid"), number(mr, "id"))
            }
            _ => return None,
        };
        if iid == 0 || id == 0 {
            return None;
        }
        let (project, path, detail) = match state.provider {
            Provider::Github => {
                let name = string(repo, "full_name");
                let (owner, slug) = name.split_once('/')?;
                if ![owner, slug].iter().all(|s| {
                    !matches!(*s, "" | "." | "..")
                        && s.bytes()
                            .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
                }) {
                    return None;
                }
                let resource = if issue { "issues" } else { "pulls" };
                (
                    name.into(),
                    format!("repos/{name}/issues/{iid}/comments"),
                    format!("repos/{name}/{resource}/{iid}"),
                )
            }
            Provider::Gitlab => {
                let project = state.project_id().filter(|n| *n > 0)?;
                let resource = if issue { "issues" } else { "merge_requests" };
                let detail = format!("projects/{project}/{resource}/{iid}");
                let name = string(repo, "path_with_namespace");
                (
                    format!("{name} (ID {project})"),
                    format!("{detail}/notes"),
                    detail,
                )
            }
        };
        if project.len() > 300 || project.chars().any(unsafe_char) || project.contains(['\n', '\t'])
        {
            return None;
        }
        let mr = c.mr.as_ref().unwrap_or(&Value::Null);
        let (revision, branches) = if action.is_some() {
            (
                review_action::revision(state.provider, mr)?,
                json!([mr["source_branch"], mr["target_branch"]]),
            )
        } else {
            (Value::Null, Value::Null)
        };
        Some(Self {
            project_id: state.project_id().filter(|n| *n > 0),
            action,
            revision,
            branches,
            provider: state.provider,
            host: state.host.clone(),
            project,
            path,
            detail,
            id,
            iid,
            issue,
            demo: state.demo,
        })
    }
    fn valid(&self, value: &Value, project_id: Option<u64>) -> bool {
        let project_matches = match self.provider {
            Provider::Gitlab => value["project_id"].as_u64() == project_id,
            Provider::Github if self.issue => crate::issues::project(value, self.provider)
                .is_some_and(|p| string(&p, "full_name").eq_ignore_ascii_case(&self.project)),
            Provider::Github => value
                .pointer("/base/repo/full_name")
                .and_then(Value::as_str)
                .is_some_and(|name| name.eq_ignore_ascii_case(&self.project)),
        };
        project_matches
            && number(value, "id") == self.id
            && number(value, "iid") == self.iid
            && matches!(value["state"].as_str(), Some("open" | "opened"))
            && value["locked"] != true
            && value["discussion_locked"] != true
            && !(self.issue && value.get("pull_request").is_some())
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Mode {
    Edit,
    Identify,
    Reconciling,
    Checking,
    Preview,
    Sending,
    Unknown,
    Discard,
}
#[derive(Clone)]
pub(crate) struct Draft {
    target: Target,
    pub mode: Mode,
    pub text: String,
    pub cursor: usize,
    pub message: String,
    uncertain: bool,
    checked: Option<std::time::Instant>,
    actor: u64,
    store: Option<Rc<crate::draft_io::Store>>,
    preview: Value,
    saved: bool,
    stale: bool,
    original: Option<Value>,
}
impl fmt::Debug for Draft {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Draft [redacted]")
    }
}
fn unsafe_char(ch: char) -> bool {
    (ch.is_control() && !matches!(ch, '\n' | '\t'))
        || matches!(ch,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'|'\u{2028}'|'\u{2029}')
}
impl Draft {
    pub fn destination(&self, lang: crate::i18n::Language) -> String {
        let t = &self.target;
        let kind = if t.issue {
            lang.text("Issue #", "Задача #")
        } else if t.provider == Provider::Github {
            "PR #"
        } else {
            "MR !"
        };
        let mut label = format!(
            "{} · {}{} · {}\n{}",
            t.provider.name(),
            kind,
            t.iid,
            t.host,
            t.project
        );
        if self.actor > 0 {
            label.push_str(&format!(
                " · {} #{}",
                lang.text("account", "аккаунт"),
                self.actor
            ));
        }
        if let Some(original) = &self.original {
            label.push_str(&format!(
                "\n{} {}",
                lang.text("Previous binding", "Прежняя позиция"),
                original
            ));
            return label;
        }
        if let Some(action) = &t.action {
            label.push_str(&format!(
                "\n{} · {} → {}\nHEAD {}",
                action_name(action, t.provider, lang),
                t.branches[0].as_str().unwrap_or("?"),
                t.branches[1].as_str().unwrap_or("?"),
                string(&t.revision, "head_sha")
            ));
            match action {
                Action::Inline(a) => {
                    let old = string(a, "old_path");
                    let new = string(a, "new_path");
                    label.push('\n');
                    if old != new {
                        label.push_str(&format!("{old} → "));
                    }
                    label.push_str(new);
                    if let Some(n) = a["old_line"].as_u64() {
                        label.push_str(&format!("  −{n}"))
                    }
                    if let Some(n) = a["new_line"].as_u64() {
                        label.push_str(&format!("  +{n}"))
                    }
                }
                Action::Reply(a) => label.push_str(&format!(
                    " · #{}",
                    a["id"]
                        .as_str()
                        .map_or_else(|| a["id"].to_string(), str::to_owned)
                )),
                Action::Merge => {
                    if let Some(method) = self.preview["merge_method"].as_str() {
                        label.push_str(&format!(
                            "\n{} · squash {}",
                            method,
                            self.preview["squash"].as_bool().map_or("?", |v| if v {
                                lang.text("yes", "да")
                            } else {
                                lang.text("no", "нет")
                            })
                        ));
                    }
                    label.push_str(&format!(
                        "\nCI {} · {} {}",
                        self.preview["ci"].as_str().unwrap_or("?"),
                        lang.text("Approvals", "Одобрения"),
                        self.preview["approvals"].as_str().unwrap_or("?")
                    ));
                }
                _ => {}
            }
        }
        label
    }
    fn payload(&self) -> Value {
        json!({"body":self.text})
    }
    pub fn insert(&mut self, input: &str, lang: crate::i18n::Language) {
        if self.mode != Mode::Edit {
            return;
        }
        if input.len() > LIMIT {
            self.message = lang
                .text(
                    "Paste rejected · 32 KiB limit",
                    "Вставка отменена · предел 32 КиБ",
                )
                .into();
            return;
        }
        let input = input.replace("\r\n", "\n").replace('\r', "\n");
        if input.chars().any(unsafe_char) {
            self.message = lang
                .text(
                    "Control characters rejected",
                    "Управляющие символы запрещены",
                )
                .into();
            return;
        }
        self.text.insert_str(self.cursor, &input);
        if self.payload().to_string().len() > LIMIT {
            self.text.drain(self.cursor..self.cursor + input.len());
            self.message = lang
                .text(
                    "Not inserted · JSON exceeds 32 KiB",
                    "Текст не вставлен · JSON больше 32 КиБ",
                )
                .into();
            return;
        }
        self.cursor += input.len();
        self.message.clear();
    }
    fn edit(&mut self, key: KeyEvent, lang: crate::i18n::Language) {
        use KeyCode::*;
        let prev = self.text[..self.cursor]
            .char_indices()
            .next_back()
            .map_or(0, |(i, _)| i);
        let next = self.cursor
            + self.text[self.cursor..]
                .chars()
                .next()
                .map_or(0, char::len_utf8);
        let start = self.text[..self.cursor].rfind('\n').map_or(0, |i| i + 1);
        let end = self.text[self.cursor..]
            .find('\n')
            .map_or(self.text.len(), |i| self.cursor + i);
        match key.code {
            Left => self.cursor = prev,
            Right => self.cursor = next,
            Home => self.cursor = start,
            End => self.cursor = end,
            Up | Down => {
                let col = self.text[start..self.cursor].chars().count();
                let line = if key.code == Up && start > 0 {
                    self.text[..start - 1].rfind('\n').map_or(0, |i| i + 1)
                } else if key.code == Down && end < self.text.len() {
                    end + 1
                } else {
                    return;
                };
                self.cursor = line
                    + self.text[line..]
                        .chars()
                        .take(col)
                        .take_while(|c| *c != '\n')
                        .map(char::len_utf8)
                        .sum::<usize>();
            }
            Backspace => {
                self.text.drain(prev..self.cursor);
                self.cursor = prev;
                self.message.clear();
            }
            Delete => {
                self.text.drain(self.cursor..next);
                self.message.clear();
            }
            Enter => self.insert("\n", lang),
            Tab => self.insert("    ", lang),
            Char(ch)
                if !key
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
            {
                self.insert(&ch.to_string(), lang)
            }
            _ => {}
        }
    }
}

pub(crate) fn can_merge(s: &State) -> bool {
    let m = &s.object;
    !s.read_only
        && m["draft"] == false
        && m["merged"] != true
        && m["has_conflicts"] != true
        && matches!(m["state"].as_str(), Some("opened" | "open"))
        && match s.provider {
            Provider::Github => {
                m["mergeable"] == true && m["base"]["repo"]["allow_merge_commit"] != false
            }
            Provider::Gitlab => {
                m["user"]["can_merge"] == true && m["detailed_merge_status"] == "mergeable"
            }
        }
}

fn action_name(a: &Action, p: Provider, l: Language) -> &'static str {
    match a {
        Action::Inline(_) => l.text("Line comment", "Комментарий к строке"),
        Action::Reply(_) => l.text("Reply", "Ответ"),
        Action::Approve => l.text("Approve", "Одобрить"),
        Action::Changes => l.text("Request changes", "Запросить изменения"),
        Action::Comment => l.text("Comment-only review", "Ревью без решения"),
        Action::Merge if p == Provider::Github => l.text("Merge commit", "Слияние с коммитом"),
        Action::Merge => l.text("Merge · project strategy", "Слияние по правилам проекта"),
    }
}

impl Draft {
    pub(crate) fn takes_text(&self) -> bool {
        !matches!(self.target.action, Some(Action::Merge))
            && !(self.target.provider == Provider::Gitlab
                && matches!(self.target.action, Some(Action::Approve)))
    }
    pub(crate) fn editable(&self) -> bool {
        self.mode == Mode::Edit && !self.stale && self.takes_text()
    }
    pub(crate) fn saved(&self) -> bool {
        self.saved
    }
    pub(crate) fn paste(&mut self, text: &str, l: Language) {
        if self.editable() {
            self.insert(text, l);
            if self.message.is_empty() {
                self.persist(false, l);
            }
        }
    }
    fn receipt(&self, resp: &Response) -> bool {
        let Response::Json(v) = resp else {
            return false;
        };
        let actor = if self.target.provider == Provider::Github {
            &v["user"]
        } else {
            &v["author"]
        };
        if actor["id"].is_number()
            && actor["id"] != self.actor
            && !matches!(self.target.action, Some(Action::Merge | Action::Approve))
        {
            return false;
        }
        let Some(a) = &self.target.action else {
            return number(v, "id") > 0 && v["body"] == self.text;
        };
        let p = self.target.provider;
        if !review_action::receipt(p, a, resp) {
            return false;
        }
        if p == Provider::Github {
            if !matches!(a, Action::Merge | Action::Reply(_))
                && v["commit_id"] != self.target.revision["head_sha"]
            {
                return false;
            }
            if v["user"]["id"].is_number() && v["user"]["id"] != self.actor {
                return false;
            }
        } else if matches!(a, Action::Merge | Action::Approve) {
            return v["id"] == self.target.id
                && (matches!(a, Action::Merge)
                    || v["approved_by"]
                        .as_array()
                        .is_some_and(|users| users.iter().any(|u| u["user"]["id"] == self.actor)));
        }
        let note = if p == Provider::Gitlab && matches!(a, Action::Inline(_)) {
            &v["notes"][0]
        } else {
            v
        };
        if note["author"]["id"].is_number()
            && note["author"]["id"] != self.actor
            && !matches!(a, Action::Merge | Action::Approve)
        {
            return false;
        }
        if let Action::Inline(pos) = a {
            if p == Provider::Github {
                let (side, line) = if pos["new_line"].is_null() {
                    ("LEFT", &pos["old_line"])
                } else {
                    ("RIGHT", &pos["new_line"])
                };
                if note["path"] != pos["new_path"] || note["side"] != side || &note["line"] != line
                {
                    return false;
                }
            } else if !["old_line", "new_line", "old_path", "new_path"]
                .iter()
                .all(|k| note["position"][*k] == pos[*k])
                || note["position"]["head_sha"] != self.target.revision["head_sha"]
            {
                return false;
            }
        }
        self.text.is_empty() || note["body"] == self.text
    }
}
pub(crate) fn available(s: &State) -> bool {
    !s.read_only
        && !s.loading
        && s.error.is_none()
        && !s.text.is_empty()
        && Target::new(s, None).is_some()
}
pub(crate) fn open(s: &mut State, action: Option<Action>) -> Option<Request> {
    let l = s.language;
    if s.read_only || s.loading || s.text.is_empty() {
        return None;
    }
    let Some(target) = Target::new(s, action) else {
        s.error = Some(
            l.text(
                "Required revision unavailable · reload the change",
                "Нет данных о версии · обновите запрос",
            )
            .into(),
        );
        return None;
    };
    if let Some(d) = &mut s.draft {
        if d.target != target {
            s.error = Some(
                l.text(
                    "Return to the first draft or discard it",
                    "Вернитесь к первому черновику или удалите его",
                )
                .into(),
            );
            return None;
        }
        d.mode = if d.uncertain {
            Mode::Unknown
        } else {
            Mode::Edit
        };
    } else {
        s.draft = Some(Draft {
            target,
            mode: if s.demo { Mode::Edit } else { Mode::Identify },
            text: String::new(),
            cursor: 0,
            message: String::new(),
            uncertain: false,
            checked: None,
            actor: if s.demo { 88 } else { 0 },
            store: None,
            preview: Value::Null,
            saved: false,
            stale: false,
            original: None,
        });
    }
    s.error = None;
    s.popup_scroll = 0;
    s.popup = Some(Popup::Comment);
    (s.draft.as_ref()?.mode == Mode::Identify).then(|| Request::get("user"))
}
pub(crate) fn guard_exit(s: &mut State) -> bool {
    let Some(d) = &mut s.draft else { return false };
    if d.saved && d.mode != Mode::Sending {
        return false;
    }
    if !matches!(
        d.mode,
        Mode::Sending | Mode::Checking | Mode::Identify | Mode::Reconciling
    ) {
        d.mode = Mode::Discard;
        s.popup = Some(Popup::Comment);
        s.popup_scroll = 0;
    }
    true
}
pub(crate) fn key(s: &mut State, k: KeyEvent) -> Option<Request> {
    use KeyCode::*;
    let l = s.language;
    let action = s.draft.as_ref()?.target.action.clone();
    let current = Target::new(s, action.clone());
    let d = s.draft.as_mut()?;
    if matches!(
        d.mode,
        Mode::Identify | Mode::Sending | Mode::Checking | Mode::Reconciling
    ) {
        return None;
    }
    if k.code == Esc {
        if d.mode == Mode::Preview {
            d.mode = Mode::Edit;
        } else {
            if d.saved || (d.text.is_empty() && !d.uncertain) {
                if d.saved {
                    s.status = l
                        .text(
                            "Saved locally · repeat the same action to resume",
                            "Сохранено на диске · повторите действие для возврата",
                        )
                        .into();
                }
                s.draft = None;
            } else {
                s.status = l
                    .text(
                        "Draft in memory · resume here",
                        "Черновик в памяти · продолжите здесь",
                    )
                    .into();
            }
            s.popup = None;
        }
        return None;
    }
    if k.code == Char('d') && k.modifiers.contains(KeyModifiers::CONTROL) {
        d.mode = Mode::Discard;
        return None;
    }
    let bound = !s.read_only && current.as_ref() == Some(&d.target) && !d.stale;
    match (d.mode, k.code) {
        (Mode::Discard, F(4)) => {
            if !d.remove() {
                d.message = l
                    .text("Could not remove draft", "Не удалось удалить черновик")
                    .into();
                return None;
            }
            s.draft = None;
            s.popup = None;
            s.status = l.text("Draft discarded", "Черновик удалён").into();
        }
        (Mode::Unknown, F(6)) if bound => {
            d.mode = Mode::Reconciling;
            d.message.clear();
            return Some(d.check(false));
        }
        (Mode::Edit, F(2)) if bound && !d.uncertain => {
            if d.text.trim().is_empty() && !matches!(action, Some(Action::Approve | Action::Merge))
            {
                d.message = l.text("Enter a comment", "Введите комментарий").into();
            } else if d.target.provider == Provider::Gitlab
                && d.text
                    .lines()
                    .any(|line| line.trim_start().starts_with('/'))
            {
                d.message = l
                    .text(
                        "GitLab quick actions blocked · remove leading /",
                        "Команды GitLab запрещены · уберите / в начале строки",
                    )
                    .into();
            } else if d.message.is_empty() && d.persist(false, l) {
                d.mode = Mode::Checking;
                s.popup_scroll = 0;
                return Some(if s.demo && action.is_none() {
                    Request::get(&d.target.detail)
                } else {
                    d.check(false)
                });
            }
        }
        (Mode::Preview, F(4)) if bound && !d.uncertain => {
            if d.checked.is_none_or(|t| t.elapsed().as_secs() >= 60) {
                d.mode = Mode::Edit;
                s.error = Some(
                    l.text(
                        "Preview expired · press F2 to recheck",
                        "Просмотр устарел · F2 для повторной проверки",
                    )
                    .into(),
                );
                return None;
            }
            // Persist an in-flight marker *before* handing the request to the worker.
            if !d.persist(true, l) {
                return None;
            }
            d.mode = Mode::Sending;
            s.popup = None;
            return Some(if s.demo && action.is_none() {
                Request::Json {
                    method: Method::Post,
                    endpoint: d.target.path.clone(),
                    body: Some(d.payload()),
                }
            } else {
                d.check(true)
            });
        }
        (_, Up | PageUp) if !d.editable() => {
            s.popup_scroll = s
                .popup_scroll
                .saturating_sub(if k.code == Up { 1 } else { 8 })
        }
        (_, Down | PageDown) if !d.editable() => {
            s.popup_scroll = s
                .popup_scroll
                .saturating_add(if k.code == Down { 1 } else { 8 })
        }
        (Mode::Edit, _) if d.editable() => {
            let len = d.text.len();
            d.edit(k, l);
            if d.text.len() != len {
                d.persist(false, l);
            }
        }
        _ => {}
    }
    None
}

pub(crate) fn receive(s: &mut State, result: &mut Result<Response, ApiError>) -> bool {
    let l = s.language;
    let Some(old) = s.draft.as_ref() else {
        return false;
    };
    let current = Target::new(s, old.target.action.clone());
    let project_id = s.project_id();
    let d = s.draft.as_mut().unwrap();
    match d.mode {
        Mode::Identify => {
            if let Ok(Response::Json(v)) = result
                && current.as_ref() == Some(&d.target)
                && number(v, "id") > 0
                && d.restore(number(v, "id"), l).is_ok()
            {
                s.status = l.text("Draft ready", "Черновик открыт").into();
            } else {
                s.draft = None;
                s.popup = None;
                s.error=Some(match result {Err(e)=>e.message.clone(),_=>l.text("Cannot open private draft · check account, permissions or another session","Не удалось открыть черновик · проверьте аккаунт, права или другую сессию").into()});
            }
            true
        }
        Mode::Reconciling => {
            d.mode = Mode::Unknown;
            d.message = match result {
                Ok(Response::Json(v)) => string(v, "result").into(),
                Err(e) => e.message.clone(),
                _ => l.text("Unconfirmed", "Не подтверждено").into(),
            };
            true
        }
        Mode::Checking => {
            let legacy = s.demo && d.target.action.is_none();
            if let Ok(Response::Json(v)) = result
                && current.as_ref() == Some(&d.target)
                && !s.read_only
                && (if legacy {
                    d.target.valid(v, project_id)
                } else {
                    number(v, "project") > 0
                })
            {
                d.mode = Mode::Preview;
                d.preview = v.take();
                d.checked = Some(std::time::Instant::now());
                s.status = l.text("Target checked", "Объект проверен").into();
            } else {
                d.mode = Mode::Edit;
                s.status = l.text("Draft retained", "Черновик сохранён").into();
                s.error = Some(match result {
                    Err(e) => e.message.clone(),
                    _ => l
                        .text(
                            "Target changed, closed or locked",
                            "Объект изменился, закрыт или заблокирован",
                        )
                        .into(),
                });
            }
            true
        }
        Mode::Sending => {
            if result.as_ref().is_ok_and(|v| d.receipt(v)) {
                if !d.remove() {
                    s.status = l
                        .text(
                            "Sent · local pending marker remains",
                            "Отправлено · на диске осталась отметка об отправке",
                        )
                        .into();
                }
                s.draft = None;
            } else {
                if result.is_ok() {
                    *result = Err(ApiError {
                        message: l
                            .text("Invalid receipt", "Не удалось подтвердить отправку")
                            .into(),
                        uncertain: true,
                        http_status: None,
                    });
                }
                d.uncertain = result.as_ref().is_err_and(|e| e.uncertain);
                d.mode = if d.uncertain {
                    Mode::Unknown
                } else {
                    Mode::Edit
                };
                if d.uncertain && !s.demo {
                    s.popup = Some(Popup::Comment);
                }
                if !d.uncertain {
                    d.persist(false, l);
                    s.popup = Some(Popup::Comment);
                }
            }
            false
        }
        _ => false,
    }
}

mod demo;
pub(crate) use demo::DemoReplies;
