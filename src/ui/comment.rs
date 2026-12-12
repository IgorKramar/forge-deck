use super::*;
use crate::comment::Mode;

pub(super) fn height(s: &State, width: u16, height: u16) -> u16 {
    let Some(d) = &s.draft else { return height };
    let rows = wrap(
        &d.destination(s.language),
        usize::from(width.saturating_sub(6).max(1)),
    )
    .len()
    .min(1000) as u16;
    (rows + if d.takes_text() { 18 } else { 10 }).min(height)
}

pub(super) fn fits(s: &State, width: u16, height: u16) -> bool {
    let Some(d) = &s.draft else { return true };
    if d.mode != Mode::Preview {
        return true;
    }
    let cols = usize::from(width.saturating_sub(6).min(104).saturating_sub(6).max(1));
    wrap(&d.destination(s.language), cols).len() + 12 <= usize::from(height)
}

pub(super) fn draw(frame: &mut Frame, area: Rect, s: &State) {
    let Some(d) = &s.draft else {
        return;
    };
    let l = s.language;
    let (heading, keys) = match d.mode {
        Mode::Identify | Mode::Reconciling => (
            l.text(
                "Checking account and server…",
                "Проверка аккаунта и сервера…",
            ),
            "",
        ),
        Mode::Edit if !d.editable() => (
            l.text("Review action", "Действие с запросом"),
            l.text(
                "F2 preview · Esc close · Ctrl+D discard",
                "F2 просмотр · Esc закрыть · Ctrl+D удалить",
            ),
        ),
        Mode::Edit => (
            if d.saved() {
                l.text("Draft · saved locally", "Черновик · сохранён на диске")
            } else {
                l.text("Draft · memory only", "Черновик · только в памяти")
            },
            l.text(
                "F2 preview · F3 $EDITOR · Esc keep · Ctrl+D discard",
                "F2 просмотр · F3 $EDITOR · Esc отложить · Ctrl+D удалить",
            ),
        ),
        Mode::Checking => (l.text("Checking destination…", "Проверка адресата…"), ""),
        Mode::Preview => (
            if s.demo {
                l.text("Preview · demo only", "Просмотр · деморежим")
            } else {
                l.text("Confirm action?", "Подтвердить действие?")
            },
            l.text(
                "↑↓ scroll · Esc edit · F4 confirm",
                "↑↓ прокрутка · Esc правка · F4 подтвердить",
            ),
        ),
        Mode::Unknown => (
            l.text(
                "Delivery unknown · verify on server",
                "Результат неизвестен · сверьте с сервером",
            ),
            l.text(
                "F6 check server · Esc close · Ctrl+D discard",
                "F6 сверить · Esc закрыть · Ctrl+D удалить",
            ),
        ),
        Mode::Discard => (
            l.text("Discard local draft?", "Удалить локальный черновик?"),
            l.text(
                "Esc keep · F4 discard draft",
                "Esc оставить · F4 удалить черновик",
            ),
        ),
        Mode::Sending => return,
    };
    let mut body = d.text.clone();
    if d.editable() {
        body.insert(d.cursor, '▏');
    }
    let width = usize::from(area.width.max(1));
    let mut target = wrap(&d.destination(l), width);
    if target.len() + 5 > area.height as usize {
        target.truncate(usize::from(area.height.saturating_sub(6)));
        target.push(Line::styled(
            l.text(
                "Enlarge terminal to see full destination",
                "Увеличьте окно для просмотра адресата",
            ),
            bold(RED),
        ));
    }
    target.push(Line::styled("─".repeat(width), fg(BORDER)));
    let parts = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(target.len() as u16),
        Constraint::Min(1),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .split(area);
    frame.render_widget(Paragraph::new(heading).style(bold(YELLOW)), parts[0]);
    frame.render_widget(Paragraph::new(Text::from(target)).style(fg(CYAN)), parts[1]);
    let mut lines = wrap(&body, width);
    if !d.takes_text() && d.mode == Mode::Preview {
        lines = vec![Line::styled(
            l.text(
                "HEAD and permissions will be checked again.",
                "Перед отправкой ещё раз проверим HEAD и права.",
            ),
            fg(SOFT),
        )];
    }
    if d.mode == Mode::Preview && !fits(s, frame.area().width, frame.area().height) {
        lines = vec![Line::styled(
            l.text(
                "Confirmation locked · enlarge the terminal",
                "Подтверждение заблокировано · увеличьте окно",
            ),
            bold(RED),
        )];
    }
    let height = parts[2].height as usize;
    let offset = if d.editable() {
        wrap(&body[..d.cursor + '▏'.len_utf8()], width)
            .len()
            .saturating_sub(height)
    } else {
        usize::from(s.popup_scroll).min(lines.len().saturating_sub(height))
    };
    frame.render_widget(
        Paragraph::new(Text::from(lines)).scroll((offset as u16, 0)),
        parts[2],
    );
    let warning = if d.message.is_empty() {
        s.error.as_deref().unwrap_or("")
    } else {
        &d.message
    };
    frame.render_widget(Paragraph::new(warning).style(fg(RED)), parts[3]);
    frame.render_widget(Paragraph::new(keys).style(bold(BLUE)), parts[4]);
}

fn wrap(text: &str, width: usize) -> Vec<Line<'static>> {
    let mut rows = Vec::new();
    for line in text.split('\n') {
        let mut row = String::new();
        let mut cells = 0;
        for ch in line.chars() {
            let mut buf = [0; 4];
            let symbol: &str = if ch == '\t' {
                "    "
            } else {
                ch.encode_utf8(&mut buf)
            };
            let n = if symbol.is_ascii() {
                symbol.len()
            } else {
                Span::raw(symbol).width()
            };
            if cells + n > width {
                rows.push(Line::from(std::mem::take(&mut row)));
                cells = 0;
            }
            row.push_str(symbol);
            cells += n;
        }
        rows.push(Line::from(row));
    }
    rows
}
