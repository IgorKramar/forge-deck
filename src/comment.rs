//! One volatile draft. Its destination is immutable across navigation and retries.
use crate::{
    model::{ApiError, Method, Popup, Request, Response, State, View, number, string},
    provider::Provider,
};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use serde_json::{Value, json};
use std::fmt;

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
}
impl Target {
    fn new(state: &State) -> Option<Self> {
        let c = &state.context;
        let repo = c.project.as_ref()?;
        let issue = c.view == View::IssueComments;
        let (iid, id) = match c.view {
            View::IssueComments => (c.issue?, c.issue_id?),
            View::MrNotes => {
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
        Some(Self {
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
        format!(
            "{} · {}{}\n{}\n{}",
            t.provider.name(),
            kind,
            t.iid,
            t.host,
            t.project
        )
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

pub(crate) fn available(s: &State) -> bool {
    !s.read_only
        && !s.loading
        && s.error.is_none()
        && !s.text.is_empty()
        && Target::new(s).is_some()
}
pub(crate) fn open(s: &mut State) {
    let l = s.language;
    let Some(target) = Target::new(s) else {
        return;
    };
    if s.loading || !available(s) && s.draft.as_ref().is_none_or(|d| d.target != target) {
        return;
    }
    let draft = s.draft.get_or_insert_with(|| Draft {
        target: target.clone(),
        mode: Mode::Edit,
        text: String::new(),
        cursor: 0,
        message: String::new(),
        uncertain: false,
        checked: None,
    });
    if draft.target != target {
        s.error = Some(
            l.text(
                "Finish the other draft first · q to review it",
                "Сначала завершите другой черновик · q для просмотра",
            )
            .into(),
        );
        return;
    }
    s.error = None;
    draft.mode = if draft.uncertain {
        Mode::Unknown
    } else {
        Mode::Edit
    };
    s.popup_scroll = 0;
    s.popup = Some(Popup::Comment);
}
pub(crate) fn guard_exit(s: &mut State) -> bool {
    let Some(d) = &mut s.draft else { return false };
    if d.mode != Mode::Sending && d.mode != Mode::Checking {
        d.mode = Mode::Discard;
        s.popup = Some(Popup::Comment);
        s.popup_scroll = 0;
    }
    true
}
pub(crate) fn key(s: &mut State, k: KeyEvent) -> Option<Request> {
    use KeyCode::*;
    let l = s.language;
    let current = Target::new(s);
    let d = s.draft.as_mut()?;
    if matches!(d.mode, Mode::Sending | Mode::Checking) {
        return None;
    }
    if k.code == Esc {
        if d.mode == Mode::Preview {
            d.mode = Mode::Edit;
        } else {
            if d.text.is_empty() {
                s.draft = None;
            } else {
                s.status = l
                    .text(
                        "Draft in memory · a to resume here",
                        "Черновик в памяти · a продолжить здесь",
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
    match (d.mode, k.code) {
        (Mode::Discard, F(4)) => {
            s.draft = None;
            s.popup = None;
            s.status = l.text("Draft discarded", "Черновик удалён").into();
        }
        (Mode::Edit, F(2)) if !s.read_only && current.as_ref() == Some(&d.target) => {
            if d.text.trim().is_empty() {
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
            } else if d.message.is_empty() {
                d.mode = Mode::Checking;
                s.popup_scroll = 0;
                return Some(Request::get(&d.target.detail));
            }
        }
        (Mode::Preview, F(4))
            if !s.read_only && current.as_ref() == Some(&d.target) && !d.uncertain =>
        {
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
            d.mode = Mode::Sending;
            s.popup = None;
            return Some(Request::Json {
                method: Method::Post,
                endpoint: d.target.path.clone(),
                body: Some(d.payload()),
            });
        }
        (Mode::Edit, _) => d.edit(k, l),
        (_, Up | PageUp) => {
            s.popup_scroll = s
                .popup_scroll
                .saturating_sub(if k.code == Up { 1 } else { 8 })
        }
        (_, Down | PageDown) => {
            s.popup_scroll = s
                .popup_scroll
                .saturating_add(if k.code == Down { 1 } else { 8 })
        }
        _ => {}
    }
    None
}

pub(crate) fn receive(s: &mut State, result: &mut Result<Response, ApiError>) -> bool {
    let l = s.language;
    if s.draft.is_none() {
        return false;
    }
    let current = Target::new(s);
    let project_id = s.project_id();
    let Some(d) = &mut s.draft else { return false };
    match d.mode {
        Mode::Checking => {
            if matches!(result,Ok(Response::Json(v)) if d.target.valid(v,project_id))
                && current.as_ref() == Some(&d.target)
                && !s.read_only
            {
                d.mode = Mode::Preview;
                d.checked = Some(std::time::Instant::now());
                s.status = l.text("Target checked", "Объект проверен").into();
            } else {
                d.mode = Mode::Edit;
                s.status = l
                    .text("Draft retained", "Черновик сохранён в памяти")
                    .into();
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
            if matches!(result,Ok(Response::Json(v)) if number(v,"id")>0 && v["body"]==d.text) {
                s.draft = None;
            } else {
                if result.is_ok() {
                    *result = Err(ApiError {
                        message: l
                            .text(
                                "Invalid comment receipt",
                                "Не удалось подтвердить публикацию",
                            )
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
                if !d.uncertain {
                    s.popup = Some(Popup::Comment);
                }
            }
            false
        }
        _ => false,
    }
}

// Both demos already provide the original comment pages. Layer bounded session
// replies on top of those same pages after the demo validates the endpoint.
#[derive(Default)]
pub(crate) struct DemoReplies(Vec<(String, Value)>);
impl DemoReplies {
    pub fn execute(
        &mut self,
        req: &Request,
        mut run: impl FnMut(&Request) -> Result<Response, ApiError>,
        lang: crate::i18n::Language,
    ) -> Result<Response, ApiError> {
        let Request::Json {
            endpoint,
            method,
            body,
        } = req
        else {
            return run(req);
        };
        let (path, query) = endpoint.split_once('?').unwrap_or((endpoint, ""));
        if !path.ends_with("/notes") && !path.ends_with("/comments") {
            return run(req);
        }
        if *method == Method::Post
            && let Some(text) = body.as_ref().and_then(|b| b["body"].as_str())
        {
            run(&Request::get(path))?;
            if self.0.len() >= 32 || text.len() > LIMIT {
                return Err(ApiError {
                    message: lang
                        .text(
                            "Demo comment limit reached",
                            "Слишком много комментариев в деморежиме",
                        )
                        .into(),
                    uncertain: false,
                    http_status: None,
                });
            }
            let note = json!({"id":10000+self.0.len(),"body":text,"author":{"name":"demo"},"created_at":"DEMO"});
            self.0.push((path.to_owned(), note.clone()));
            return Ok(Response::Json(note));
        }
        let mut response = run(req)?;
        if *method == Method::Get
            && !query
                .split('&')
                .any(|p| p.starts_with("page=") && p != "page=1")
            && let Response::Json(Value::Array(rows)) = &mut response
        {
            rows.extend(
                self.0
                    .iter()
                    .filter(|(p, _)| p == path)
                    .map(|(_, note)| note.clone()),
            );
        }
        Ok(response)
    }
}
