use crate::{
    demo::Demo,
    github::{self, GitHubDemo},
    i18n::Language,
    model::{ApiError, Method, Request, Response},
    provider::Provider,
};
use serde_json::Value;
use std::{
    io::{self, Read, Write},
    net::Ipv4Addr,
    os::{fd::AsRawFd, unix::process::CommandExt},
    path::PathBuf,
    process::{Child, Command, ExitStatus, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

pub struct Api {
    language: Language,
    provider: Provider,
    github_demo: Option<GitHubDemo>,
    replies: crate::comment::DemoReplies,
    viewer: Option<String>,
    host: String,
    demo: Option<Demo>,
    program: PathBuf,
    timeout: Duration,
    output_limit: usize,
}

impl Api {
    pub fn new(host: &str, demo: bool) -> Result<Self, ApiError> {
        Self::new_in(host, demo, Language::En)
    }

    pub fn new_in(host: &str, demo: bool, language: Language) -> Result<Self, ApiError> {
        Self::new_for(host, demo, language, Provider::Gitlab)
    }

    pub fn new_for(
        host: &str,
        demo: bool,
        language: Language,
        provider: Provider,
    ) -> Result<Self, ApiError> {
        validate_host(host).map_err(|message| ApiError {
            message: language.error_message(&message),
            uncertain: false,
            http_status: None,
        })?;
        Ok(Self {
            language,
            provider,
            github_demo: (demo && provider == Provider::Github).then(|| GitHubDemo::new(language)),
            viewer: None,
            replies: Default::default(),
            host: host.to_owned(),
            demo: (demo && provider == Provider::Gitlab).then(|| Demo::new(language)),
            program: provider.cli().into(),
            timeout: Duration::from_secs(20),
            output_limit: 2 * 1024 * 1024,
        })
    }

    pub fn set_language(&mut self, language: Language) {
        self.language = language;
        if let Some(demo) = &mut self.demo {
            demo.set_language(language);
        }
        if let Some(demo) = &mut self.github_demo {
            demo.set_language(language);
        }
    }

    pub fn execute(
        &mut self,
        request: &Request,
        cancel: &AtomicBool,
    ) -> Result<Response, ApiError> {
        self.execute_inner(request, cancel).map_err(|mut error| {
            error.message = self.language.error_message(&error.message);
            if self.provider == Provider::Github {
                error.message = error
                    .message
                    .replace("GitLab", "GitHub")
                    .replace("glab", "gh");
            }
            error
        })
    }

    fn execute_inner(
        &mut self,
        request: &Request,
        cancel: &AtomicBool,
    ) -> Result<Response, ApiError> {
        if cancel.load(Ordering::Relaxed) {
            return Err(error("Запрос отменён", false));
        }
        if let Request::Review(check) = request {
            return check.run(
                self.provider,
                &self.host.clone(),
                self.demo.is_some() || self.github_demo.is_some(),
                self.language,
                |req| self.execute_inner(req, cancel),
            );
        }
        if let Some(demo) = &mut self.demo {
            return self
                .replies
                .execute(request, |r| demo.execute(r), self.language)
                .map(clean_response);
        }
        if let Some(demo) = &mut self.github_demo {
            return self
                .replies
                .execute(request, |r| demo.execute(r), self.language)
                .map(clean_response);
        }
        if self.provider == Provider::Github
            && let Request::Json { endpoint, .. } = request
            && endpoint.starts_with("search/")
            && endpoint.split_once('?').is_some_and(|(_, query)| {
                query.split('&').any(|part| {
                    part.strip_prefix("page=")
                        .and_then(|value| value.parse::<u32>().ok())
                        .is_some_and(|page| page > 20)
                })
            })
        {
            return Err(error(
                self.language.text(
                    "GitHub search is limited to the first 1,000 results. Narrow the search.",
                    "Поиск GitHub ограничен первыми 1000 результатами. Уточните запрос.",
                ),
                false,
            ));
        }
        let deadline = Instant::now() + self.timeout;
        let resolved;
        let request = if self.provider == Provider::Github
            && let Request::Json {
                endpoint,
                method,
                body,
            } = request
            && endpoint.starts_with("search/issues?")
            && endpoint.contains("involves%3A%40me")
        {
            if self.viewer.is_none() {
                let Response::Json(user) =
                    self.json("user", Method::Get, None, cancel, deadline)?
                else {
                    unreachable!()
                };
                let login = user
                    .get("login")
                    .and_then(Value::as_str)
                    .filter(|login| !login.is_empty())
                    .ok_or_else(|| error("GitLab вернул некорректный JSON", false))?;
                self.viewer = Some(login.into());
            }
            resolved = Request::Json {
                endpoint: github::viewer_query(endpoint, self.viewer.as_deref().unwrap()),
                method: *method,
                body: body.clone(),
            };
            &resolved
        } else {
            request
        };
        let response = match request {
            Request::Review(_) => unreachable!(),
            Request::Json {
                endpoint,
                method,
                body,
            } => self.json(endpoint, *method, body.as_ref(), cancel, deadline),
            Request::Text { endpoint } => {
                let captured = self.run(endpoint, Method::Get, None, cancel, deadline)?;
                if ((self.provider == Provider::Gitlab && endpoint.contains("/repository/blobs/"))
                    || (self.provider == Provider::Github && github::route(endpoint).0 == "blob"))
                    && (captured.stdout.bytes.contains(&0)
                        || std::str::from_utf8(&captured.stdout.bytes).is_err())
                {
                    return Ok(Response::Text {
                        body: self
                            .language
                            .text(
                                "Binary file: content preview is disabled in the terminal.",
                                "Бинарный файл: просмотр содержимого в терминале отключён.",
                            )
                            .into(),
                        truncated: captured.stdout.truncated,
                    });
                }
                Ok(Response::Text {
                    body: String::from_utf8_lossy(&captured.stdout.bytes).into_owned(),
                    truncated: captured.stdout.truncated,
                })
            }
            Request::Projects(ids) => {
                let mut projects = Vec::with_capacity(ids.len());
                for id in ids {
                    // shortcut: GitHub использует недокументированный lookup по ID; хранить owner/name, если маршрут удалят.
                    let response = self.json(
                        &format!(
                            "{}/{id}",
                            if self.provider == Provider::Github {
                                "repositories"
                            } else {
                                "projects"
                            }
                        ),
                        Method::Get,
                        None,
                        cancel,
                        deadline,
                    );
                    let value = match response {
                        Ok(Response::Json(value)) => value,
                        Err(error) if matches!(error.http_status, Some(403 | 404)) => {
                            serde_json::json!({"id":id,"name":crate::tr!(self.language,"Unavailable #{id}","Недоступен #{id}"),"path_with_namespace":self.language.text("* — remove from favorites","* — убрать из избранного"),"_unavailable":true})
                        }
                        Err(error) => return Err(error),
                        _ => unreachable!(),
                    };
                    if value.get("id").and_then(Value::as_u64) != Some(*id) {
                        return Err(error("GitLab вернул неверный проект для избранного", false));
                    }
                    projects.push(value);
                }
                Ok(Response::Json(Value::Array(projects)))
            }
        }?;
        Ok(clean_response(response))
    }

    fn json(
        &self,
        endpoint: &str,
        method: Method,
        body: Option<&Value>,
        cancel: &AtomicBool,
        deadline: Instant,
    ) -> Result<Response, ApiError> {
        let captured = self.run(endpoint, method, body, cancel, deadline)?;
        if captured.stdout.truncated {
            return Err(error(
                "Ответ GitLab превышает 2 МиБ. Сузьте поиск или откройте отдельный ресурс.",
                method != Method::Get,
            ));
        }
        let mut value = if self.provider == Provider::Github
            && method != Method::Get
            && captured.stdout.bytes.iter().all(u8::is_ascii_whitespace)
        {
            Value::Null
        } else {
            serde_json::from_slice(&captured.stdout.bytes)
                .map_err(|_| error("GitLab вернул некорректный JSON", method != Method::Get))?
        };
        if self.provider == Provider::Github
            && endpoint.starts_with("search/")
            && value["incomplete_results"] == true
        {
            return Err(error(
                self.language.text(
                    "GitHub returned incomplete search results. Narrow the search and retry.",
                    "GitHub вернул неполные результаты поиска. Уточните запрос и повторите.",
                ),
                false,
            ));
        }
        if self.provider == Provider::Github
            && method == Method::Get
            && github::route(endpoint).0 == "pull_detail"
            && value.is_object()
            && (!value
                .pointer("/base/repo/id")
                .and_then(Value::as_u64)
                .is_some_and(|id| id > 0)
                || value
                    .pointer("/base/repo/full_name")
                    .and_then(Value::as_str)
                    .is_none())
        {
            let path = endpoint.split('?').next().unwrap_or(endpoint);
            let (repository, _) = path.rsplit_once("/pulls/").unwrap();
            let Response::Json(repo) =
                self.json(repository, Method::Get, None, cancel, deadline)?
            else {
                unreachable!()
            };
            if !repo["id"].as_u64().is_some_and(|id| id > 0) || repo["full_name"].as_str().is_none()
            {
                return Err(error("GitLab вернул некорректный JSON", false));
            }
            if !value["base"].is_object() {
                value["base"] = serde_json::json!({});
            }
            value["base"]["repo"] = repo;
        }
        Ok(Response::Json(if self.provider == Provider::Github {
            github::normalize(endpoint, value)
        } else {
            value
        }))
    }

    fn run(
        &self,
        endpoint: &str,
        method: Method,
        body: Option<&Value>,
        cancel: &AtomicBool,
        deadline: Instant,
    ) -> Result<Captured, ApiError> {
        validate_endpoint(endpoint).map_err(|message| error(message, false))?;
        if cancel.load(Ordering::Relaxed) || Instant::now() >= deadline {
            return Err(error("Запрос отменён до отправки", false));
        }
        let payload = body
            .map(serde_json::to_vec)
            .transpose()
            .map_err(|_| error("Не удалось подготовить JSON запроса", false))?;
        if payload.as_ref().is_some_and(|data| data.len() > 32 * 1024) {
            return Err(error("Тело запроса слишком велико", false));
        }
        let mutation = method != Method::Get;
        let mut command = Command::new(&self.program);
        scope_cli(&mut command, self.provider, &self.host);
        command.args(["api", "--hostname", &self.host, "--method", method.name()]);
        if self.provider == Provider::Github {
            command.args([
                "--header",
                if github::route(endpoint).0 == "blob" {
                    "Accept: application/vnd.github.raw+json"
                } else {
                    "Accept: application/vnd.github+json"
                },
                "--header",
                "X-GitHub-Api-Version: 2022-11-28",
            ]);
        }
        if payload.is_some() {
            command.args(["--input", "-", "--header", "Content-Type: application/json"]);
        }
        command
            .arg(endpoint)
            .process_group(0)
            .stdin(if payload.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let child = {
            #[cfg(test)]
            let _fixture_lock = tests::CLI_FILE_LOCK.lock().unwrap();
            command.spawn()
        }.map_err(|e| {
            if e.kind() == io::ErrorKind::NotFound {
                error("Не найден glab. Установите GitLab CLI и выполните glab auth login для выбранного сервера.", false)
            } else {
                error("Не удалось запустить glab", false)
            }
        })?;
        let mut running = RunningChild::new(child);
        let mut stdout = running
            .child
            .stdout
            .take()
            .ok_or_else(|| error("Не открыт stdout glab", mutation))?;
        let mut stderr = running
            .child
            .stderr
            .take()
            .ok_or_else(|| error("Не открыт stderr glab", mutation))?;
        let mut stdin = running.child.stdin.take();
        nonblocking(&stdout)
            .and_then(|()| nonblocking(&stderr))
            .and_then(|()| {
                if let Some(stream) = &stdin {
                    nonblocking(stream)
                } else {
                    Ok(())
                }
            })
            .map_err(|_| error("Не удалось настроить неблокирующий обмен с glab", mutation))?;
        let mut captured = Captured {
            stdout: Capture::default(),
            stderr: Capture::default(),
        };
        let mut status: Option<ExitStatus> = None;
        let mut stdout_done = false;
        let mut stderr_done = false;
        let mut written = 0;
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err(error("Ожидание ответа отменено", mutation));
            }
            if Instant::now() >= deadline {
                return Err(error("GitLab не ответил за отведённое время", mutation));
            }
            if let (Some(stream), Some(data)) = (&mut stdin, &payload) {
                match stream.write(&data[written..]) {
                    Ok(count) => written += count,
                    Err(e)
                        if matches!(
                            e.kind(),
                            io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                        ) => {}
                    Err(_) => return Err(error("Не удалось передать запрос glab", mutation)),
                }
                if written == data.len() {
                    stdin = None;
                }
            }
            if !stdout_done {
                stdout_done = drain(&mut stdout, &mut captured.stdout, self.output_limit)
                    .map_err(|_| error("Не удалось прочитать ответ glab", mutation))?;
            }
            if !stderr_done {
                stderr_done = drain(&mut stderr, &mut captured.stderr, 16 * 1024)
                    .map_err(|_| error("Не удалось прочитать состояние glab", mutation))?;
            }
            if status.is_none() {
                status = running
                    .child
                    .try_wait()
                    .map_err(|_| error("Не удалось дождаться glab", mutation))?;
            }
            if let Some(status) = status.filter(|_| stdout_done && stderr_done && stdin.is_none()) {
                running.armed = false;
                if !status.success() {
                    let mut failure = classify_error(&captured.stderr.bytes, mutation);
                    failure.uncertain |= mutation && captured.stderr.truncated;
                    return Err(failure);
                }
                return Ok(captured);
            }
            thread::sleep(Duration::from_millis(10));
        }
    }
}

struct RunningChild {
    child: Child,
    armed: bool,
}
impl RunningChild {
    fn new(child: Child) -> Self {
        Self { child, armed: true }
    }
}
impl Drop for RunningChild {
    fn drop(&mut self) {
        if self.armed {
            // Потомки CLI могут удерживать pipe после завершения родителя.
            unsafe {
                libc::kill(-(self.child.id() as i32), libc::SIGKILL);
            }
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

fn nonblocking(stream: &impl AsRawFd) -> io::Result<()> {
    let descriptor = stream.as_raw_fd();
    // Дескриптор принадлежит открытому pipe и остаётся живым на время fcntl.
    let flags = unsafe { libc::fcntl(descriptor, libc::F_GETFL) };
    if flags < 0 || unsafe { libc::fcntl(descriptor, libc::F_SETFL, flags | libc::O_NONBLOCK) } < 0
    {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

#[derive(Default)]
struct Capture {
    bytes: Vec<u8>,
    truncated: bool,
}
struct Captured {
    stdout: Capture,
    stderr: Capture,
}

fn drain(stream: &mut impl Read, capture: &mut Capture, limit: usize) -> io::Result<bool> {
    let mut buffer = [0_u8; 8192];
    // Ограничение порции оставляет время для проверки отмены при непрерывном выводе.
    for _ in 0..8 {
        match stream.read(&mut buffer) {
            Ok(0) => return Ok(true),
            Ok(count) => {
                let keep = count.min(limit.saturating_sub(capture.bytes.len()));
                capture.bytes.extend_from_slice(&buffer[..keep]);
                capture.truncated |= keep < count;
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => return Ok(false),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        }
    }
    Ok(false)
}

fn error(message: impl Into<String>, uncertain: bool) -> ApiError {
    ApiError {
        message: message.into(),
        uncertain,
        http_status: None,
    }
}

// A token inherited from the shell has no inherent host binding. Never
// forward it to a different CLI or a server selected later in the TUI.
fn scope_cli(cmd: &mut Command, provider: Provider, host: &str) {
    let host_var = match provider {
        Provider::Github => "GH_HOST",
        Provider::Gitlab => "GITLAB_HOST",
    };
    let explicit = std::env::var_os(host_var);
    let ambiguous = explicit.is_none()
        && [
            "GITLAB_URI",
            "GITLAB_URL",
            "GITLAB_API_HOST",
            "CI_SERVER_HOST",
        ]
        .iter()
        .any(|key| std::env::var_os(key).is_some());
    let bound = explicit
        .as_deref()
        .map_or(provider.default_host(), |s| s.to_str().unwrap_or(""));
    if provider != Provider::Gitlab || ambiguous || !bound.eq_ignore_ascii_case(host) {
        for name in [
            "GITLAB_TOKEN",
            "GITLAB_ACCESS_TOKEN",
            "OAUTH_TOKEN",
            "GLAB_TOKEN",
            "CI_JOB_TOKEN",
        ] {
            cmd.env_remove(name);
        }
    }
    if provider != Provider::Github || !bound.eq_ignore_ascii_case(host) {
        for name in [
            "GH_TOKEN",
            "GITHUB_TOKEN",
            "GH_ENTERPRISE_TOKEN",
            "GITHUB_ENTERPRISE_TOKEN",
        ] {
            cmd.env_remove(name);
        }
    }
    for name in [
        "GH_DEBUG",
        "GH_FORCE_TTY",
        "GLAB_DEBUG_HTTP",
        "GITLAB_URI",
        "GITLAB_URL",
        "GITLAB_API_HOST",
        "GITLAB_API_PROTOCOL",
        "GITLAB_SKIP_TLS_VERIFY",
        "GLAB_SKIP_TLS_VERIFY",
        "DEBUG",
    ] {
        cmd.env_remove(name);
    }
    cmd.env(host_var, host)
        .env("GH_PROMPT_DISABLED", "1")
        .env("GH_NO_UPDATE_NOTIFIER", "1");
}

fn classify_error(stderr: &[u8], mutation: bool) -> ApiError {
    let message = String::from_utf8_lossy(stderr).to_ascii_lowercase();
    let status = |code: &str| {
        message.contains(&format!("http {code}"))
            || message.contains(&format!("status code: {code}"))
    };
    let failure = if status("401")
        || message.contains("401 unauthorized")
        || message.contains("not logged")
        || message.contains("auth login")
    {
        error(
            "Нет авторизации GitLab. Выполните glab auth login для выбранного сервера.",
            false,
        )
    } else if status("403") && message.contains("rate limit") {
        error(
            "Достигнут лимит запросов GitLab (429). Повторите чтение позже.",
            false,
        )
    } else if status("403") || message.contains("403 forbidden") {
        ApiError {
            http_status: Some(403),
            ..error("GitLab отклонил запрос: недостаточно прав (403)", false)
        }
    } else if status("404") || message.contains("404 not found") {
        ApiError {
            http_status: Some(404),
            ..error("Ресурс GitLab не найден или недоступен (404)", false)
        }
    } else if status("429") || message.contains("429 too many requests") {
        error(
            "Достигнут лимит запросов GitLab (429). Повторите чтение позже.",
            false,
        )
    } else if status("409") || message.contains("409 conflict") {
        error("Конфликт данных (409). Обновите экран.", false)
    } else if status("400")
        || status("422")
        || message.contains("400 bad request")
        || message.contains("422 unprocessable")
    {
        error(
            "GitLab отклонил переданные значения. Проверьте настройки и права.",
            false,
        )
    } else {
        error(
            "glab завершился с ошибкой. Проверьте подключение и выбранный сервер.",
            mutation,
        )
    };
    let code = [400, 401, 403, 404, 409, 422, 429, 500, 502, 503, 504]
        .into_iter()
        .find(|c| status(&c.to_string()));
    // CLI diagnostics may combine an HTTP status, server text and auth hints.
    // Only one unambiguous rejection can clear a write-ahead record.
    let statuses = message
        .replace("status code: ", "http ")
        .split("http ")
        .skip(1)
        .map(|part| {
            part.chars()
                .take_while(char::is_ascii_digit)
                .collect::<String>()
                .parse::<u16>()
                .ok()
        })
        .collect::<Vec<_>>();
    let rejected = matches!(
        statuses.as_slice(),
        [Some(400 | 401 | 403 | 404 | 409 | 422 | 429)]
    );
    ApiError {
        uncertain: mutation && !rejected,
        http_status: if code == Some(403) && message.contains("rate limit") {
            Some(429)
        } else {
            failure.http_status.or(code)
        },
        ..failure
    }
}

pub fn validate_host(host: &str) -> Result<(), String> {
    let invalid = || {
        "Укажите только имя сервера и необязательный порт, например gitlab.example.org:443"
            .to_owned()
    };
    if host.is_empty()
        || host.len() > 259
        || !host.is_ascii()
        || host.starts_with('-')
        || host.contains(['/', '@', '?', '#'])
        || host.chars().any(char::is_whitespace)
    {
        return Err(invalid());
    }
    let domain = if let Some((domain, port)) = host.split_once(':') {
        if port.parse::<u16>().ok().filter(|p| *p > 0).is_none() {
            return Err(invalid());
        }
        domain
    } else {
        host
    };
    if domain.is_empty() || domain.len() > 253 {
        return Err(invalid());
    }
    if domain.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
        return domain
            .parse::<Ipv4Addr>()
            .map(|_| ())
            .map_err(|_| invalid());
    }
    if domain.split('.').any(|label| {
        label.is_empty()
            || label.len() > 63
            || label.starts_with('-')
            || label.ends_with('-')
            || !label
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
    }) {
        return Err(invalid());
    }
    Ok(())
}

fn validate_endpoint(endpoint: &str) -> Result<(), String> {
    if endpoint.is_empty()
        || endpoint.len() > 8192
        || endpoint.starts_with(['-', '/'])
        || endpoint.contains("://")
        || endpoint
            .chars()
            .any(|c| c.is_whitespace() || c.is_control())
        || endpoint
            .split('?')
            .next()
            .is_some_and(|path| path.split('/').any(|part| part == ".."))
    {
        Err("Некорректный путь GitLab API".into())
    } else {
        Ok(())
    }
}

pub fn sanitize_text(text: &str) -> String {
    terminal_text(text, true)
}

fn terminal_text(text: &str, expand_tabs: bool) -> String {
    struct Output {
        text: String,
        expand_tabs: bool,
    }
    impl vte::Perform for Output {
        fn print(&mut self, character: char) {
            if !character.is_control()
                && !matches!(character,'\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
            {
                self.text.push(character);
            }
        }
        fn execute(&mut self, byte: u8) {
            match byte {
                b'\n' => self.text.push('\n'),
                b'\t' => self
                    .text
                    .push_str(if self.expand_tabs { "    " } else { "\t" }),
                _ => (),
            }
        }
    }
    let mut output = Output {
        text: String::with_capacity(text.len()),
        expand_tabs,
    };
    vte::Parser::new().advance(&mut output, text.as_bytes());
    output.text
}

fn clean_response(response: Response) -> Response {
    match response {
        Response::Json(mut value) => {
            clean_json(&mut value);
            Response::Json(value)
        }
        Response::Text { body, truncated } => Response::Text {
            body: sanitize_text(&body),
            truncated,
        },
    }
}

fn clean_json(value: &mut Value) {
    match value {
        Value::String(text) => *text = terminal_text(text, false),
        Value::Array(values) => values.iter_mut().for_each(clean_json),
        Value::Object(values) => {
            let mut changed = false;
            for (key, value) in values.iter_mut() {
                if matches!(
                    key.as_str(),
                    "old_path"
                        | "new_path"
                        | "diff"
                        | "source_branch"
                        | "target_branch"
                        | "id"
                        | "sha"
                        | "head_sha"
                        | "base_sha"
                        | "start_sha"
                ) && let Value::String(text) = value
                {
                    let cleaned = terminal_text(text, false);
                    changed |= cleaned != *text;
                    *text = cleaned;
                } else {
                    clean_json(value);
                }
            }
            if changed {
                values.insert("_unsafe_binding".into(), Value::Bool(true));
            }
        }
        _ => (),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::{fs, os::unix::fs::PermissionsExt, sync::Arc, time::SystemTime};

    // fork соседнего теста не должен унаследовать дескриптор записи новой фикстуры.
    pub(super) static CLI_FILE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    struct FakeCli {
        directory: PathBuf,
        path: PathBuf,
    }
    impl FakeCli {
        fn new(body: &str) -> Self {
            let _fixture_lock = CLI_FILE_LOCK.lock().unwrap();
            let unique = SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let directory =
                std::env::temp_dir().join(format!("deck-api-test-{}-{unique}", std::process::id()));
            fs::create_dir(&directory).unwrap();
            let path = directory.join("glab");
            fs::write(&path, format!("#!/usr/bin/python3\n{body}\n")).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
            Self { directory, path }
        }
        fn client(&self) -> Api {
            let mut api = Api::new_in("gitlab.example.org", false, Language::Ru).unwrap();
            api.program = self.path.clone();
            api.timeout = Duration::from_secs(2);
            api
        }
    }
    impl Drop for FakeCli {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.directory);
        }
    }

    #[test]
    fn comments_use_json_stdin_on_both_forges() {
        let fake = FakeCli::new(
            r#"import json,sys
assert sys.argv[sys.argv.index('--method')+1]=='POST'
assert sys.argv[sys.argv.index('--input')+1]=='-'
assert not any('draft-marker' in arg for arg in sys.argv)
assert sys.argv[-1] in ['repos/example/deck/issues/42/comments','projects/101/merge_requests/42/notes']
data=json.load(sys.stdin)
assert data == {'body':'draft-marker\n東京'}
print(json.dumps({'id':123,'body':data['body']}))
"#,
        );
        for (provider, path) in [
            (Provider::Github, "repos/example/deck/issues/42/comments"),
            (Provider::Gitlab, "projects/101/merge_requests/42/notes"),
        ] {
            let mut api = Api::new_for("test.example.org", false, Language::En, provider).unwrap();
            api.program = fake.path.clone();
            let request = Request::Json {
                method: Method::Post,
                endpoint: path.into(),
                body: Some(json!({"body":"draft-marker\n東京"})),
            };
            let response = api.execute(&request, &AtomicBool::new(false)).unwrap();
            assert!(
                matches!(response,Response::Json(v) if v["id"]==123 && v["body"]=="draft-marker\n東京")
            );
        }
    }

    #[test]
    fn github_native_contract_and_empty_mutation_use_the_hardened_transport() {
        let fake = FakeCli::new(
            "import json,sys\nassert 'Accept: application/vnd.github+json' in sys.argv\nassert 'X-GitHub-Api-Version: 2022-11-28' in sys.argv\nif 'PATCH' in sys.argv:\n assert json.load(sys.stdin)=={'description':'Моё описание'}\n assert 'Моё описание' not in sys.argv\nelif 'POST' in sys.argv:\n assert sys.argv[-1].endswith('/rerun')\nelse:\n print(json.dumps([{'id':101,'name':'deck','full_name':'demo/deck','html_url':'https://github.com/demo/deck','updated_at':'2026-10-28','private':False}]))",
        );
        let mut api = Api::new_for(
            "github.com",
            false,
            Language::En,
            crate::provider::Provider::Github,
        )
        .unwrap();
        api.program = fake.path.clone();
        let Response::Json(rows) = api
            .execute(
                &Request::get("user/repos?per_page=50&page=1"),
                &AtomicBool::new(false),
            )
            .unwrap()
        else {
            panic!()
        };
        assert_eq!(rows[0]["path_with_namespace"], "demo/deck");
        assert_eq!(rows[0]["visibility"], "public");
        let response = api
            .execute(
                &Request::Json {
                    endpoint: "repos/demo/deck".into(),
                    method: Method::Patch,
                    body: Some(json!({"description":"Моё описание"})),
                },
                &AtomicBool::new(false),
            )
            .unwrap();
        assert!(matches!(response, Response::Json(Value::Null)));
        assert!(matches!(
            api.execute(
                &Request::post("repos/demo/deck/actions/runs/7/rerun"),
                &AtomicBool::new(false)
            )
            .unwrap(),
            Response::Json(Value::Null)
        ));
    }

    #[test]
    fn github_blob_media_and_missing_pull_repository_use_structural_routes() {
        let fake = FakeCli::new(
            "import json,sys\nep=sys.argv[-1]\nif ep=='repos/git/blobs/actions/jobs/7/logs':\n assert 'Accept: application/vnd.github+json' in sys.argv\n sys.stdout.buffer.write(b'log\\x00tail')\nelif ep=='repos/demo/pulls/git/blobs/123':\n assert 'Accept: application/vnd.github.raw+json' in sys.argv\n sys.stdout.buffer.write(b'file\\x00data')\nelif ep=='repos/demo/deck/pulls/42':\n print(json.dumps({'number':42,'title':'Мой PR','base':{'ref':'main'},'repository_url':'https://api.github.com/repos/demo/deck'}))\nelif ep=='repos/demo/deck':\n print(json.dumps({'id':101,'name':'deck','full_name':'demo/deck','default_branch':'main'}))\nelse: raise AssertionError(ep)",
        );
        let mut api = Api::new_for("github.com", false, Language::En, Provider::Github).unwrap();
        api.program = fake.path.clone();
        let Response::Text { body, .. } = api
            .execute(
                &Request::text("repos/git/blobs/actions/jobs/7/logs"),
                &AtomicBool::new(false),
            )
            .unwrap()
        else {
            panic!()
        };
        assert_eq!(body, "logtail");
        let Response::Text { body, .. } = api
            .execute(
                &Request::text("repos/demo/pulls/git/blobs/123"),
                &AtomicBool::new(false),
            )
            .unwrap()
        else {
            panic!()
        };
        assert!(body.starts_with("Binary file:"));
        let Response::Json(pull) = api
            .execute(
                &Request::get("repos/demo/deck/pulls/42"),
                &AtomicBool::new(false),
            )
            .unwrap()
        else {
            panic!()
        };
        assert_eq!(pull["_project"]["id"], 101);
        assert_eq!(pull["_project"]["path_with_namespace"], "demo/deck");
        assert_eq!(pull["title"], "Мой PR");
    }

    #[test]
    fn github_viewer_favorites_and_incomplete_search_contracts() {
        let fake = FakeCli::new(
            "import json,sys\nep=sys.argv[-1]\nif ep=='user': print(json.dumps({'login':'igor'}))\nelif ep.startswith('search/issues'):\n assert 'involves%3Aigor' in ep\n print(json.dumps({'items':[{'number':42,'repository_url':'https://api.github.com/repos/igor/deck','user':{'login':'igor'}}]}))\nelif ep=='repositories/101': print(json.dumps({'id':101,'name':'deck','full_name':'igor/deck'}))\nelse:\n print('HTTP 404 SECRET',file=sys.stderr)\n sys.exit(1)",
        );
        let mut api = Api::new_for(
            "github.com",
            false,
            Language::En,
            crate::provider::Provider::Github,
        )
        .unwrap();
        api.program = fake.path.clone();
        let Response::Json(rows) = api
            .execute(
                &Request::get(
                    "search/issues?per_page=50&page=1&q=is%3Apr%20is%3Aopen%20involves%3A%40me",
                ),
                &AtomicBool::new(false),
            )
            .unwrap()
        else {
            panic!()
        };
        assert_eq!(rows[0]["_project"]["full_name"], "igor/deck");
        let Response::Json(rows) = api
            .execute(&Request::Projects(vec![101, 102]), &AtomicBool::new(false))
            .unwrap()
        else {
            panic!()
        };
        assert_eq!(rows[0]["path_with_namespace"], "igor/deck");
        assert_eq!(rows[1]["_unavailable"], true);
        assert!(!rows.to_string().contains("SECRET"));
        let missing = api
            .execute(&Request::get("repos/a/b"), &AtomicBool::new(false))
            .unwrap_err();
        assert!(missing.message.contains("GitHub"));
        assert!(!missing.message.contains("GitLab"));
        assert!(!missing.message.contains("SECRET"));
        let rate_limited = FakeCli::new(
            "import sys\nprint('API rate limit exceeded (HTTP 403) SECRET',file=sys.stderr)\nsys.exit(1)",
        );
        api.program = rate_limited.path.clone();
        let error = api
            .execute(
                &Request::post("repos/a/b/actions/runs/7/rerun"),
                &AtomicBool::new(false),
            )
            .unwrap_err();
        assert!(error.message.contains("429"));
        assert_eq!(
            api.execute(&Request::Projects(vec![1, 2]), &AtomicBool::new(false))
                .unwrap_err()
                .http_status,
            Some(429)
        );
        assert!(!error.message.contains("SECRET"));
        assert!(!error.uncertain);
        let incomplete = FakeCli::new("print('{\"items\":[],\"incomplete_results\":true}')");
        api.program = incomplete.path.clone();
        assert!(
            api.execute(
                &Request::get("search/repositories?q=deck&page=1"),
                &AtomicBool::new(false)
            )
            .unwrap_err()
            .message
            .contains("incomplete")
        );
        assert!(
            api.execute(
                &Request::get("search/repositories?q=deck&page=21"),
                &AtomicBool::new(false)
            )
            .unwrap_err()
            .message
            .contains("1,000")
        );
    }

    #[test]
    fn host_and_terminal_text_are_validated_at_the_boundary() {
        for host in ["gitlab.example.org", "localhost:8080", "127.0.0.1:443"] {
            assert!(validate_host(host).is_ok(), "{host}");
        }
        for host in [
            "",
            "--help",
            "https://gitlab.com",
            "user@gitlab.com",
            "x/y",
            "x\ny",
            "x:0",
            "x:65536",
            "999.999.999.999",
        ] {
            assert!(validate_host(host).is_err(), "{host}");
        }
        assert_eq!(
            sanitize_text("\x1b[31mred\x1b[0m\x1b]52;c;bad\x07\nnext\tline\0"),
            "red\nnext    line"
        );
    }

    #[test]
    fn diagnostics_are_typed_and_do_not_repeat_uncertain_changes() {
        for code in [401, 403, 404, 409, 429, 500, 502, 503, 504] {
            let error = classify_error(format!("PRIVATE HTTP {code}").as_bytes(), true);
            assert_eq!(error.http_status, Some(code));
            assert_eq!(error.uncertain, code >= 500);
            assert!(!error.message.contains("PRIVATE"));
        }
        for message in [
            "HTTP 502 auth login",
            "HTTP 404 HTTP 503",
            "HTTP 4010",
            "404 not found",
            "HTTP 501 · HTTP 409",
        ] {
            assert!(classify_error(message.as_bytes(), true).uncertain);
        }
        assert_eq!(sanitize_text("ab\u{202e}cd\u{2069}"), "abcd");
    }
    #[test]
    fn body_uses_stdin_and_json_values_are_sanitized() {
        let fake = FakeCli::new(
            "import json, sys\nassert '--input' in sys.argv\nassert '--method' in sys.argv\nassert 'PUT' in sys.argv\nassert 'Новое описание' not in sys.argv\ndata=json.load(sys.stdin)\nassert data == {'description':'Новое описание'}\nprint(json.dumps({'nested':[{'name':'\\x1b[31mПривет\\x1b[0m','description':'строка 1\\n\\tстрока 2'}]}))",
        );
        let result = fake
            .client()
            .execute(
                &Request::put("projects/101", json!({"description":"Новое описание"})),
                &AtomicBool::new(false),
            )
            .unwrap();
        let Response::Json(value) = result else {
            panic!("expected json")
        };
        assert_eq!(value["nested"][0]["name"], "Привет");
        assert_eq!(value["nested"][0]["description"], "строка 1\n\tстрока 2");
    }

    #[test]
    fn null_bad_json_and_errors_do_not_leak_cli_output() {
        let fake = FakeCli::new("print('null')");
        assert!(matches!(
            fake.client()
                .execute(&Request::get("projects/101"), &AtomicBool::new(false))
                .unwrap(),
            Response::Json(Value::Null)
        ));
        let bad = FakeCli::new("print('not-json SECRET')");
        let error = bad
            .client()
            .execute(
                &Request::post("projects/101/jobs/9271/cancel"),
                &AtomicBool::new(false),
            )
            .unwrap_err();
        assert!(error.uncertain);
        assert!(!error.message.contains("SECRET"));
        let denied = FakeCli::new(
            "import sys\nprint('401 Unauthorized (HTTP 401) PRIVATE-TOKEN: SECRET',file=sys.stderr)\nsys.exit(1)",
        );
        let error = denied
            .client()
            .execute(&Request::get("projects"), &AtomicBool::new(false))
            .unwrap_err();
        assert!(!error.uncertain);
        assert!(error.message.contains("авторизации"));
        assert!(!error.message.contains("SECRET"));
        let failed = FakeCli::new(
            "import sys\nprint('SECRET unknown failure',file=sys.stderr)\nsys.exit(2)",
        );
        assert!(
            failed
                .client()
                .execute(
                    &Request::post("projects/101/jobs/9271/cancel"),
                    &AtomicBool::new(false)
                )
                .unwrap_err()
                .uncertain
        );
    }

    #[test]
    fn limits_both_pipes_without_deadlocking_and_marks_text_truncated() {
        let fake =
            FakeCli::new("import sys\nsys.stdout.write('a'*500000)\nsys.stderr.write('b'*500000)");
        let mut api = fake.client();
        api.output_limit = 128;
        let response = api
            .execute(
                &Request::text("projects/101/jobs/9271/trace"),
                &AtomicBool::new(false),
            )
            .unwrap();
        let Response::Text { body, truncated } = response else {
            panic!("expected text")
        };
        assert_eq!(body.len(), 128);
        assert!(truncated);
        assert!(
            api.execute(&Request::get("projects"), &AtomicBool::new(false))
                .is_err()
        );
        let binary = FakeCli::new("import sys\nsys.stdout.buffer.write(b'hello\\x00world')");
        let Response::Text { body, .. } = binary
            .client()
            .execute(
                &Request::text("projects/101/repository/blobs/123/raw"),
                &AtomicBool::new(false),
            )
            .unwrap()
        else {
            panic!("expected text")
        };
        assert!(body.starts_with("Бинарный файл"));
        assert!(!body.contains("hello"));
    }

    #[test]
    fn timeout_and_cancel_reap_cli_even_when_descendant_keeps_pipes() {
        let fake = FakeCli::new(
            "import os, time\nif os.fork() == 0:\n    time.sleep(10)\n    os._exit(0)\nos._exit(0)",
        );
        let mut api = fake.client();
        api.timeout = Duration::from_millis(80);
        let start = Instant::now();
        let error = api
            .execute(
                &Request::post("projects/101/jobs/9271/cancel"),
                &AtomicBool::new(false),
            )
            .unwrap_err();
        assert!(start.elapsed() < Duration::from_secs(1));
        assert!(error.uncertain);
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        let raised = thread::spawn(move || {
            thread::sleep(Duration::from_millis(40));
            flag.store(true, Ordering::Relaxed);
        });
        api.timeout = Duration::from_secs(2);
        let start = Instant::now();
        let error = api.execute(&Request::get("projects"), &cancel).unwrap_err();
        raised.join().unwrap();
        assert!(start.elapsed() < Duration::from_secs(1));
        assert!(!error.uncertain);
        assert!(error.message.contains("отменено"));
    }

    #[test]
    fn blocked_stdin_obeys_the_same_deadline_and_requests_validate_before_spawn() {
        let fake = FakeCli::new("import time\ntime.sleep(10)");
        let mut api = fake.client();
        api.timeout = Duration::from_millis(80);
        let start = Instant::now();
        let error = api
            .execute(
                &Request::put("projects/101", json!({"description":"x".repeat(30000)})),
                &AtomicBool::new(false),
            )
            .unwrap_err();
        assert!(error.uncertain);
        assert!(start.elapsed() < Duration::from_secs(1));
        for endpoint in [
            "--help",
            "https://elsewhere.example/api",
            "/projects",
            "projects/../tokens",
            "projects\n--help",
        ] {
            assert!(
                !api.execute(&Request::get(endpoint), &AtomicBool::new(false))
                    .unwrap_err()
                    .uncertain
            );
        }
    }

    #[test]
    fn favorite_batch_keeps_server_errors_and_checks_identity() {
        let fake = FakeCli::new(
            "import json,sys\nproject_id=int(sys.argv[-1].split('/')[-1])\nprint(json.dumps({'id':project_id}))",
        );
        let Response::Json(projects) = fake
            .client()
            .execute(&Request::Projects(vec![101, 102]), &AtomicBool::new(false))
            .unwrap()
        else {
            panic!("expected JSON")
        };
        assert_eq!(projects, json!([{"id":101},{"id":102}]));
        let missing = FakeCli::new(
            "import json,sys\nproject_id=int(sys.argv[-1].split('/')[-1])\nif project_id==101:\n print('HTTP 404',file=sys.stderr)\n sys.exit(1)\nprint(json.dumps({'id':project_id}))",
        );
        let Response::Json(projects) = missing
            .client()
            .execute(&Request::Projects(vec![101, 102]), &AtomicBool::new(false))
            .unwrap()
        else {
            panic!()
        };
        assert_eq!(projects[0]["id"], 101);
        assert_eq!(projects[0]["_unavailable"], true);
        assert_eq!(projects[1]["id"], 102);
        let failed = FakeCli::new("import sys\nprint('HTTP 401',file=sys.stderr)\nsys.exit(1)");
        assert!(
            failed
                .client()
                .execute(&Request::Projects(vec![101, 102]), &AtomicBool::new(false))
                .is_err()
        );
        let wrong = FakeCli::new("print('{\"id\":999}')");
        assert!(
            wrong
                .client()
                .execute(&Request::Projects(vec![101]), &AtomicBool::new(false))
                .is_err()
        );
    }
}
