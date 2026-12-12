use super::*;
use crate::diff::{Kind, Row as DiffRow};

fn gutter(number: Option<u32>, digits: usize) -> String {
    number.map_or_else(|| " ".repeat(digits), |n| format!("{n:>digits$}"))
}

// Keep patch signs and whitespace intact. Only highlight Rust line prefixes,
// without guessing string boundaries or building a second copy of the patch.
fn rust_line(source: &str, style: Style) -> Line<'_> {
    let code = source
        .strip_prefix(['+', '-', ' '])
        .unwrap_or(source)
        .trim_start();
    let prefix = &source[..source.len() - code.len()];
    let keyword = code.split_whitespace().next().unwrap_or_default();
    if code.starts_with("//") {
        Line::from(vec![
            Span::styled(prefix, style),
            Span::styled(code, style.add_modifier(Modifier::ITALIC)),
        ])
    } else if matches!(
        keyword,
        "pub"
            | "fn"
            | "const"
            | "let"
            | "use"
            | "impl"
            | "trait"
            | "enum"
            | "struct"
            | "async"
            | "match"
            | "return"
            | "mod"
            | "type"
    ) {
        Line::from(vec![
            Span::styled(prefix, style),
            Span::styled(keyword, bold(CYAN)),
            Span::styled(&code[keyword.len()..], style),
        ])
    } else {
        Line::styled(source, style)
    }
}

enum Column {
    Old,
    New,
    Unified,
}

fn line(frame: &mut Frame, area: Rect, row: &DiffRow, state: &State, query: &str, side: Column) {
    let source = row.text(&state.text);
    let color = match row.kind {
        Kind::File => bold(BLUE),
        Kind::Hunk => fg(PURPLE),
        Kind::Warning => bold(YELLOW),
        Kind::Code if source.starts_with('+') => fg(GREEN),
        Kind::Code if source.starts_with('-') => fg(RED),
        Kind::Code => fg(SOFT),
    };
    let content = if !query.is_empty() && source.to_lowercase().contains(query) {
        Line::styled(source, fg(BG).bg(YELLOW))
    } else if row.rust {
        rust_line(source, color)
    } else {
        Line::styled(source, color)
    };
    let mut body = area;
    if row.kind == Kind::Code {
        let digits = state.diff.digits;
        let numbers = match side {
            Column::New => gutter(row.new, digits),
            Column::Old => gutter(row.old, digits),
            Column::Unified => format!("{} {}", gutter(row.old, digits), gutter(row.new, digits)),
        };
        let offset = (numbers.len() as u16 + 2).min(area.width);
        let selected = state.focus == Focus::Main
            && state
                .diff
                .rows
                .get(state.scroll as usize)
                .is_some_and(|r| std::ptr::eq(row, r))
            && (row.old.is_some() || row.new.is_some())
            && !(matches!(side, Column::Old) && row.new.is_some());
        if selected {
            frame.render_widget(Line::styled(format!(">{numbers}"), bold(YELLOW)), area);
        } else {
            frame.render_widget(Line::styled(format!(" {numbers}"), fg(MUTED)), area);
        }
        body.x += offset;
        body.width -= offset;
    }
    let offset = if row.kind == Kind::Warning {
        0
    } else {
        state.scroll_x
    };
    if body.width > 1 && content.width() > usize::from(body.width) + usize::from(offset) {
        body.width -= 1;
        frame.render_widget(
            Span::styled("›", fg(YELLOW)),
            Rect::new(body.right(), body.y, 1, 1),
        );
    }
    frame.render_widget(Paragraph::new(content).scroll((0, offset)), body);
}

pub(super) fn draw(frame: &mut Frame, mut area: Rect, state: &State) {
    let diff = &state.diff;
    let language = state.language;
    let split = diff.split_at(frame.area().width, state.focus);
    let mode = if split {
        language.text("Split", "В два столбца")
    } else {
        language.text("Unified", "Единый")
    };
    let note = if diff.clipped {
        language.text(
            "! Partial view · line limit reached",
            "! Показана часть строк",
        )
    } else if diff.wide {
        language.text(
            "! Wide lines may be truncated",
            "! Показана часть длинных строк",
        )
    } else if diff.partial && state.provider == Provider::Github {
        language.text(
            "! Partial · GitHub cap 3000 files",
            "! Неполные данные · до 3000 файлов",
        )
    } else if diff.partial {
        language.text("! Some patches incomplete", "! Показаны не все изменения")
    } else if state.provider == Provider::Github {
        language.text(
            "GitHub API limit: 3000 files",
            "Лимит GitHub API: 3000 файлов",
        )
    } else {
        language.text("GitLab may omit files", "GitLab может пропускать файлы")
    };
    let page = crate::tr!(
        language,
        "Page {} · File {}/{}",
        "Стр. {} · файл {}/{}",
        state.context.page,
        diff.file_at(state.scroll) + 1,
        state.rows.len()
    );
    frame.render_widget(
        Line::from(vec![
            Span::styled(format!("{mode}  "), bold(CYAN)),
            Span::styled(format!("{page}  "), fg(SOFT)),
            Span::styled(
                note,
                if diff.clipped || diff.wide || diff.partial {
                    bold(YELLOW)
                } else {
                    fg(MUTED)
                },
            ),
        ]),
        area,
    );
    let query = state.context.query.to_lowercase();
    let first = if split {
        diff.anchor(state.scroll as usize)
    } else {
        state.scroll as usize
    };
    let bottom = area.bottom();
    area.height = 1;
    for (index, row) in diff.rows.iter().enumerate().skip(first) {
        if area.y + 1 >= bottom {
            break;
        }
        let partner = row.partner.map(usize::from);
        if split && partner.is_some_and(|p| p < index) {
            continue;
        }
        area.y += 1;
        if !split || row.kind != Kind::Code || (row.old.is_none() && row.new.is_none()) {
            line(frame, area, row, state, &query, Column::Unified);
            continue;
        }
        let middle = area.x + area.width / 2;
        let left = Rect::new(area.x, area.y, area.width / 2, 1);
        let right = Rect::new(middle + 1, area.y, area.right() - middle - 1, 1);
        frame.render_widget(
            Span::styled("│", fg(BORDER)),
            Rect::new(middle, area.y, 1, 1),
        );
        let other = partner.map(|p| &diff.rows[p]);
        if let Some(old) = row.old.map(|_| row).or(other) {
            line(frame, left, old, state, &query, Column::Old);
        }
        if let Some(new) = row.new.map(|_| row).or(other) {
            line(frame, right, new, state, &query, Column::New);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::{Terminal, backend::TestBackend};
    use serde_json::json;

    fn render(state: &State, width: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, 10)).unwrap();
        terminal
            .draw(|frame| draw(frame, frame.area(), state))
            .unwrap();
        terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|c| c.symbol())
            .collect()
    }

    #[test]
    fn cursor_marks_one_logical_target_across_side_switch_and_resize() {
        let mut state = State::new("example.org".into(), true);
        state.context.view = View::MrDiff;
        state.rows = vec![
            json!({"old_path":"file","new_path":"file","diff":"@@ -10,2 +30,2 @@\n-old\n+new\n same"}),
        ];
        state.text = state.diff.load(&state.rows, state.language, state.provider);
        state.diff.split = true;
        state.diff.terminal_width = 120;
        state.scroll = 2;
        let old = render(&state, 120);
        assert!(old.contains("> 10 -old") && !old.contains("> 30"));
        crate::diff::switch_side(&mut state);
        let new = render(&state, 120);
        assert!(new.contains("> 30 +new") && !new.contains("> 10"));
        assert!(render(&state, 80).contains(">     30 +new"));
        state.scroll = 4;
        let context = render(&state, 120);
        assert!(context.contains("> 31  same") && !context.contains("> 11"));
    }
}
