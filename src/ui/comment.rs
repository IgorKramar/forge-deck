use super::*;
use crate::comment::Mode;

pub(super) fn draw(frame: &mut Frame, area: Rect, s: &State) {
    let Some(d) = &s.draft else {
        return;
    };
    let l = s.language;
    let (heading, keys) = match d.mode {
        Mode::Edit => (
            l.text("Draft · memory only", "Черновик · только в памяти"),
            l.text(
                "Enter newline · F2 preview · Esc keep · Ctrl+D discard",
                "Enter перенос · F2 просмотр · Esc отложить · Ctrl+D удалить",
            ),
        ),
        Mode::Checking => (l.text("Checking destination…", "Проверка адресата…"), ""),
        Mode::Preview => (
            if s.demo {
                l.text("Preview · demo only", "Просмотр · деморежим")
            } else {
                l.text("Publish this comment?", "Опубликовать комментарий?")
            },
            l.text(
                "↑↓ scroll · Esc edit · F4 publish",
                "↑↓ прокрутка · Esc правка · F4 опубликовать",
            ),
        ),
        Mode::Unknown => (
            l.text(
                "Delivery unknown · verify on server",
                "Проверьте на сервере, дошёл ли комментарий",
            ),
            l.text(
                "Retry disabled · Esc close · Ctrl+D discard",
                "Повтор отключён · Esc закрыть · Ctrl+D удалить",
            ),
        ),
        Mode::Discard => (
            l.text("Discard local draft?", "Удалить черновик из памяти?"),
            l.text(
                "Esc keep · F4 discard draft",
                "Esc оставить · F4 удалить черновик",
            ),
        ),
        Mode::Sending => return,
    };
    let mut body = d.text.clone();
    if d.mode == Mode::Edit {
        body.insert(d.cursor, '▏');
    }
    let width = usize::from(area.width.max(1));
    let target = wrap(&d.destination(l), width);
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
    let lines = wrap(&body, width);
    let height = parts[2].height as usize;
    let offset = if d.mode == Mode::Edit {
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
