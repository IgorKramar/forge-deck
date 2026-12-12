//! One logical line per search result, with byte offsets for viewport-only rendering.
use crate::{
    i18n::Language,
    model::{Focus, State, View, string},
    provider::Provider,
};
use serde_json::{Value, json};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    File,
    Hunk,
    Code,
    Warning,
}

#[derive(Clone, Debug)]
pub(crate) struct Row {
    start: usize,
    pub kind: Kind,
    pub old: Option<u32>,
    pub new: Option<u32>,
    pub partner: Option<u16>,
    pub rust: bool,
}

impl Row {
    pub fn text<'a>(&self, text: &'a str) -> &'a str {
        text.get(self.start..)
            .and_then(|s| s.lines().next())
            .unwrap_or_default()
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Diff {
    pub rows: Vec<Row>,
    files: Vec<u16>,
    pub split: bool,
    pub terminal_width: u16,
    pub clipped: bool,
    pub partial: bool,
    pub wide: bool,
    pub digits: usize,
}

#[derive(Clone, Copy)]
struct Range {
    line: u32,
    left: u32,
}

impl Range {
    fn parse(value: &str) -> Option<Self> {
        let (start, count) = value.split_once(',').unwrap_or((value, "1"));

        if ![start, count]
            .iter()
            .all(|n| n.bytes().all(|c| c.is_ascii_digit()))
        {
            return None;
        }
        let line: u32 = start.parse().ok()?;
        let left: u32 = count.parse().ok()?;
        line.checked_add(left)?;
        (line != 0 || left == 0).then_some(Self { line, left })
    }

    fn take(&mut self) -> Option<u32> {
        self.left = self.left.checked_sub(1)?;
        self.line += 1;
        Some(self.line - 1)
    }
}

fn hunk(header: &str) -> Option<(Range, Range)> {
    let (ranges, suffix) = header.strip_prefix("@@ -")?.split_once(" @@")?;
    if !suffix.is_empty() && !suffix.starts_with(' ') {
        return None;
    }
    let (old, new) = ranges.split_once(" +")?;
    Some((Range::parse(old)?, Range::parse(new)?))
}

pub(crate) fn path(file: &Value, key: &str) -> String {
    string(file, key)
        .replace('\\', "\\\\")
        .replace('\n', "\\n")
        .replace('\t', "\\t")
}

fn file_header(file: &Value, language: Language) -> String {
    let old = path(file, "old_path");
    let new = path(file, "new_path");
    let label = if file["new_file"] == true || file["status"] == "added" {
        language.text("Added", "Добавлен")
    } else if file["deleted_file"] == true || file["status"] == "removed" {
        language.text("Deleted", "Удалён")
    } else if file["renamed_file"] == true || file["status"] == "renamed" {
        language.text("Renamed", "Переименован")
    } else {
        language.text("Changed", "Изменён")
    };
    format!("{label}  diff --git a/{old} b/{new}")
}

impl Diff {
    // At 110 columns the workspace leaves 100 after the margins and panel.
    // Tab restores a single column so the newly focused pane has enough room.
    pub fn split_at(&self, width: u16, focus: Focus) -> bool {
        self.split && width >= 110 && focus == Focus::Main
    }

    pub fn file_at(&self, scroll: u16) -> usize {
        self.files
            .partition_point(|&start| start <= scroll)
            .saturating_sub(1)
    }

    // Search and history use unified offsets. An insertion paired with a deletion
    // anchors the same visual row when returning from search or after a resize.
    pub fn anchor(&self, index: usize) -> usize {
        self.rows
            .get(index)
            .and_then(|row| row.partner)
            .map_or(index, |p| index.min(p as usize))
    }

    pub fn scroll(&self, current: u16, delta: isize, focus: Focus) -> u16 {
        let last = self.rows.len().saturating_sub(1);
        let mut position = (current as usize).min(last);
        if !self.split_at(self.terminal_width, focus) {
            return position.saturating_add_signed(delta).min(last) as u16;
        }
        position = self.anchor(position);
        let step = delta.signum();
        for _ in 0..delta.unsigned_abs() {
            let mut next = position;
            loop {
                let Some(i) = next.checked_add_signed(step).filter(|i| *i <= last) else {
                    return position as u16;
                };
                next = i;
                if self.anchor(next) == next {
                    position = next;
                    break;
                }
            }
        }
        position as u16
    }

    fn push(&mut self, text: &mut String, kind: Kind, line: &str) -> &mut Row {
        self.partial |= kind == Kind::Warning;
        let start = text.len();
        if line.contains('\t') {
            text.push_str(&line.replace('\t', "    "));
        } else {
            text.push_str(line);
        }
        // A wider logical line cannot be explored fully with the u16 x offset.
        if text.len() - start > u16::MAX as usize / 2 {
            self.wide |= ratatui::text::Line::from(&text[start..]).width() > u16::MAX as usize;
        }
        text.push('\n');
        self.rows.push(Row {
            start,
            kind,
            old: None,
            new: None,
            partner: None,
            rust: false,
        });
        self.rows.last_mut().unwrap()
    }

    fn patch(&mut self, text: &mut String, patch: &str, language: Language, rust: bool) {
        let mut ranges: Option<(Range, Range)> = None;
        let mut incomplete = false;
        let mut previous_end = (0_u64, 0_u64);
        let mut deletions = 0..0;
        for line in patch.lines() {
            if self.rows.len() >= u16::MAX as usize {
                self.clipped = true;
                return;
            }
            if line.starts_with("@@") {
                incomplete |= ranges.is_some_and(|(a, b)| a.left != 0 || b.left != 0);
                ranges = hunk(line);
                // A zero-count range identifies the line *before* an insertion.
                // Compare half-open intervals on each side so a zero-length
                // hunk cannot hide duplicate or out-of-order source numbers.
                if let Some((a, b)) = ranges {
                    let start = |r: Range| u64::from(r.line) + u64::from(r.left == 0);
                    incomplete |= start(a) < previous_end.0 || start(b) < previous_end.1;
                    previous_end = (start(a) + u64::from(a.left), start(b) + u64::from(b.left));
                }
                incomplete |= ranges.is_none();
                self.push(text, Kind::Hunk, line);
                deletions = 0..0;
                continue;
            }
            let index = self.rows.len();
            let row = self.push(text, Kind::Code, line);
            row.rust = rust;
            if line == "\\ No newline at end of file" {
                incomplete |= index == 0
                    || !self
                        .rows
                        .get(index - 1)
                        .is_some_and(|r| r.old.is_some() || r.new.is_some());
                deletions = 0..0;
                continue;
            }
            let Some((old, new)) = &mut ranges else {
                incomplete = true;
                continue;
            };
            let sign = line.as_bytes().first();
            if !matches!(sign, Some(b'-' | b'+' | b' ')) {
                ranges = None;
                incomplete = true;
                continue;
            }
            let removed = sign == Some(&b'-');
            let added = sign == Some(&b'+');
            if (!added && old.left == 0) || (!removed && new.left == 0) {
                ranges = None;
                incomplete = true;
                continue;
            }
            if !added {
                row.old = old.take();
            }
            if !removed {
                row.new = new.take();
            }
            // Pair adjacent deletion/insertion runs by order, never across hunks.
            match sign {
                Some(b'-') => {
                    if deletions.end != index {
                        deletions.start = index;
                    }
                    deletions.end = index + 1;
                }
                Some(b'+') => {
                    if let Some(other) = deletions.next() {
                        row.partner = Some(other as u16);
                        self.rows[other].partner = Some(index as u16);
                    }
                }
                _ => deletions = 0..0,
            }
        }
        if incomplete || ranges.is_some_and(|(a, b)| a.left != 0 || b.left != 0) {
            self.push(
                text,
                Kind::Warning,
                language.text(
                    "! Incomplete or unrecognized patch. Check the original diff.",
                    "! Неполный или неизвестный формат. Сверь изменения на сервере.",
                ),
            );
        }
    }

    pub fn load(&mut self, files: &[Value], language: Language, provider: Provider) -> String {
        self.rows.clear();
        self.files.clear();
        self.clipped = false;
        self.partial = false;
        self.wide = false;
        let mut text = String::new();
        for file in files {
            // Reserve room for a file header and warning even for a missing patch.
            if self.rows.len() >= u16::MAX as usize - 1 {
                self.clipped = true;
                break;
            }
            self.files.push(self.rows.len() as u16);
            self.push(&mut text, Kind::File, &file_header(file, language));
            let patch = file["diff"].as_str().unwrap_or_default();
            if file["too_large"] == true || file["collapsed"] == true || patch.is_empty() {
                let warning = if provider == Provider::Github {
                    language.text(
                        "! GitHub did not include a text patch",
                        "! GitHub не вернул текст изменений",
                    )
                } else if file["too_large"] == true {
                    language.text(
                        "! Patch too large for GitLab",
                        "! Дифф слишком велик для GitLab",
                    )
                } else if file["collapsed"] == true {
                    language.text("! Patch collapsed by GitLab", "! Дифф скрыт в GitLab")
                } else {
                    language.text("! No text patch returned", "! Нет текста изменений")
                };
                self.push(&mut text, Kind::Warning, warning);
            }
            if !patch.is_empty() {
                self.patch(
                    &mut text,
                    patch,
                    language,
                    string(file, "new_path").ends_with(".rs"),
                );
            }
        }
        self.digits = self
            .rows
            .iter()
            .filter_map(|row| row.old.max(row.new))
            .max()
            .unwrap_or(1)
            .to_string()
            .len()
            .max(3);
        text
    }
}

// Split rendering folds pairs visually. The cursor stays on one logical
// line so the chosen side survives resizing, toggling views and search.
pub(crate) fn switch_side(state: &mut State) {
    if state.context.view == View::MrDiff
        && state.diff.split_at(state.diff.terminal_width, state.focus)
        && let Some(partner) = state
            .diff
            .rows
            .get(state.scroll as usize)
            .and_then(|row| row.partner)
    {
        state.scroll = partner;
    }
}

pub(crate) fn anchor(state: &State) -> Option<Value> {
    if state.context.view != View::MrDiff
        || state.focus != Focus::Main
        || state.loading
        || state.error.is_some()
    {
        return None;
    }
    let diff = &state.diff;
    let row = diff.rows.get(state.scroll as usize)?;
    if row.kind != Kind::Code || (row.old.is_none() && row.new.is_none()) {
        return None;
    }
    let index = diff.file_at(state.scroll);
    let start = usize::from(*diff.files.get(index)?);
    let end = diff
        .files
        .get(index + 1)
        .map_or(diff.rows.len(), |n| usize::from(*n));
    if (diff.clipped && end == diff.rows.len())
        || diff.rows[start..end]
            .iter()
            .any(|r| r.kind == Kind::Warning)
    {
        return None;
    }

    let file = state.rows.get(index)?;
    if file["_unsafe_binding"] == true {
        return None;
    }
    let old = file["old_path"].as_str()?;
    let new = file["new_path"].as_str()?;
    // Use the raw paths from the response, never the escaped title text.
    if [old, new]
        .iter()
        .any(|p| p.is_empty() || p.chars().any(char::is_control))
        || state
            .rows
            .iter()
            .enumerate()
            .any(|(i, f)| i != index && f["new_path"] == new)
        || (file["status"] == "renamed" && old == new)
        || (file["renamed_file"] == true && old == new)
        || ((file["new_file"] == true || file["status"] == "added") && row.old.is_some())
        || ((file["deleted_file"] == true || file["status"] == "removed") && row.new.is_some())
    {
        return None;
    }
    Some(json!({"old_path":old, "new_path":new, "old_line":row.old, "new_line":row.new}))
}

pub(crate) fn jump(state: &mut State, key: char) {
    let kind = if matches!(key, '{' | '}') {
        Kind::File
    } else {
        Kind::Hunk
    };
    let current = state.scroll as usize;
    let mut markers = state
        .diff
        .rows
        .iter()
        .enumerate()
        .filter(|(_, r)| r.kind == kind)
        .map(|(i, _)| i);
    let next = if matches!(key, '}' | 'J') {
        markers.find(|&i| i > current)
    } else {
        markers.rfind(|&i| i < current)
    };
    if let Some(index) = next {
        state.scroll = index as u16;
        state.scroll_x = 0;
        state.status = state
            .language
            .text(
                "Search this page with / · [ ] to change page",
                "Поиск по странице — / · [ ] сменить страницу",
            )
            .into();
    } else {
        state.status = state
            .language
            .text(
                "No more matches on this page",
                "На этой странице больше нет совпадений",
            )
            .into();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_replacement_runs_cover_each_source_line_once() {
        for removed in 0..=8 {
            for added in 0..=8 {
                let mut patch = format!("@@ -12,{removed} +27,{added} @@\n");
                patch.push_str(&"-gone\n".repeat(removed));
                patch.push_str(&"+new\n".repeat(added));
                let mut diff = Diff {
                    split: true,
                    terminal_width: 120,
                    ..Diff::default()
                };
                diff.patch(&mut String::new(), &patch, Language::En, false);
                assert!(!diff.partial);
                let mut position = 0;
                let mut seen = Vec::new();
                for _ in 0..removed.max(added) {
                    let next = diff.scroll(position, 1, Focus::Main);
                    assert_eq!(diff.scroll(next, -1, Focus::Main), position);
                    position = next;
                    seen.push(next);
                    if let Some(other) = diff.rows[next as usize].partner {
                        assert_eq!(diff.anchor(other as usize), next as usize);
                        seen.push(other);
                    }
                }
                seen.sort_unstable();
                assert_eq!(seen, (1..=(removed + added) as u16).collect::<Vec<_>>());
                assert_eq!(diff.scroll(position, 1, Focus::Main), position);
            }
        }
    }
}

#[cfg(test)]
mod position_tests {
    use super::*;

    fn fixture(files: Vec<Value>) -> State {
        let mut state = State::new("example.org".into(), true);
        state.context.view = View::MrDiff;
        state.text = state.diff.load(&files, state.language, state.provider);
        state.rows = files;
        state
    }

    #[test]
    fn anchor_keeps_the_logical_side_and_original_file_name() {
        let mut state = fixture(vec![
            json!({"old_path":"huge","new_path":"huge","too_large":true}),
            json!({"old_path":"old\\name.rs","new_path":"新.rs","renamed_file":true,
                "diff":"@@ -10,2 +30,2 @@ fn x()\n-old\n+new\n same"}),
        ]);
        state.diff.split = true;
        state.diff.terminal_width = 120;
        state.scroll = 3;
        assert_eq!(anchor(&state), None);
        state.scroll += 1;
        let old =
            json!({"old_path":"old\\name.rs","new_path":"新.rs","old_line":10,"new_line":null});
        assert_eq!(anchor(&state), Some(old.clone()));
        switch_side(&mut state);
        let new =
            json!({"old_path":"old\\name.rs","new_path":"新.rs","old_line":null,"new_line":30});
        assert_eq!(anchor(&state), Some(new.clone()));
        state.diff.terminal_width = 80;
        switch_side(&mut state);
        assert_eq!(anchor(&state), Some(new));
        state.diff.terminal_width = 120;
        switch_side(&mut state);
        assert_eq!(anchor(&state), Some(old));
        state.scroll = state.diff.scroll(state.scroll, 1, Focus::Main);
        assert_eq!(
            anchor(&state),
            Some(json!({"old_path":"old\\name.rs","new_path":"新.rs","old_line":11,"new_line":31}))
        );
        state.loading = true;
        assert!(anchor(&state).is_none());
        state.loading = false;
        state.focus = Focus::Sidebar;
        assert!(anchor(&state).is_none());
    }

    #[test]
    fn never_comment_on_ambiguous_positions() {
        for patch in [
            "@@ -10,2 +10,2 @@\n only",
            "@@ -1 +1 @@\n one\n@@ -1 +1 @@\n two",
            "@@ -1 +1 @@\n one\n\\ not a newline marker",
            "@@ -+1 +2 @@\n test",
            "@@ -5 +5 @@\n line\n@@ -1,0 +6 @@\n+bad\n@@ -5 +7 @@\n line",
            "@@ -1 +1 @@@\n one",
        ] {
            let mut state = fixture(vec![json!({"old_path":"x","new_path":"x","diff":patch})]);
            state.scroll = 2;
            assert_eq!(anchor(&state), None, "{patch}");
        }
        let file = json!({"old_path":"x","new_path":"x","diff":"@@ -1 +1 @@\n y"});
        for files in [
            vec![file.clone(), file.clone()],
            vec![json!({"old_path":"x","new_path":"x","diff":file["diff"],"collapsed":true})],
            vec![json!({"new_path":"x","diff":file["diff"]})],
            vec![json!({"new_path":"x","old_path":"a\nb","diff":file["diff"]})],
        ] {
            let mut state = fixture(files);
            state.scroll = 2;
            assert_eq!(anchor(&state), None);
        }
    }
}
