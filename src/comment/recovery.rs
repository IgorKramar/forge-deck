use super::*;
use crate::draft_io::Store;
use std::io::{self, ErrorKind};

impl Draft {
    // One slot per account, object and operation. An edit on a different
    // revision or line must never silently acquire the new coordinates.
    fn key(&self) -> String {
        let t = &self.target;
        let kind = match t.action {
            None => "general",
            Some(Action::Inline(_)) => "inline",
            Some(Action::Reply(_)) => "reply",
            Some(Action::Approve) => "approve",
            Some(Action::Changes) => "changes",
            Some(Action::Comment) => "review",
            Some(Action::Merge) => "merge",
        };
        json!([
            t.provider.code(),
            t.host.to_ascii_lowercase(),
            self.actor,
            t.issue,
            t.id,
            kind
        ])
        .to_string()
    }
    fn binding(&self) -> Value {
        let t = &self.target;
        let pos = match &t.action {
            Some(Action::Inline(a) | Action::Reply(a)) => a.clone(),
            _ => Value::Null,
        };
        json!([t.revision, t.branches, pos, t.detail.to_ascii_lowercase()])
    }
    pub(super) fn restore(&mut self, actor: u64, l: Language) -> io::Result<()> {
        self.actor = actor;
        let store = Store::open()?;
        if let Some(record) = store.load(&self.key())? {
            let text = record["body"].as_str().ok_or(ErrorKind::InvalidData)?;
            if text.chars().any(unsafe_char)
                || json!({"body":text}).to_string().len() > LIMIT
                || !record["binding"].is_array()
            {
                return Err(ErrorKind::InvalidData.into());
            }
            self.uncertain = record["pending"].as_bool().ok_or(ErrorKind::InvalidData)?;
            self.text = text.to_owned();
            self.cursor = text.len();
            self.saved = true;
            self.stale = record["binding"] != self.binding();
            if self.stale {
                self.original = Some(record["binding"].clone());
                self.message = l
                    .text(
                        "Different line or HEAD · sending locked",
                        "Другая строка или версия · отправка закрыта",
                    )
                    .into();
            }
        }
        self.store = Some(Rc::new(store));
        self.mode = if self.uncertain {
            Mode::Unknown
        } else {
            Mode::Edit
        };
        Ok(())
    }
    pub(super) fn persist(&mut self, pending: bool, l: Language) -> bool {
        if self.target.demo {
            return true;
        }
        if self.stale {
            return false;
        }
        let record = json!({"body":self.text,"pending":pending,"binding":self.binding()});
        self.saved = self
            .store
            .as_ref()
            .is_some_and(|s| s.save(&self.key(), &record).is_ok());
        if !self.saved {
            self.message = l
                .text(
                    "Save failed · draft in memory · sending locked",
                    "Ошибка записи · текст в памяти · отправка закрыта",
                )
                .into();
        }
        self.saved
    }
    pub(super) fn remove(&self) -> bool {
        self.target.demo
            || self
                .store
                .as_ref()
                .is_some_and(|s| s.remove(&self.key()).is_ok())
    }
    pub(crate) fn external(&mut self, l: Language) {
        if self.mode != Mode::Edit || self.stale || !self.takes_text() {
            return;
        }
        match crate::draft_io::edit(&self.text) {
            Ok(body) if !body.chars().any(unsafe_char) => {
                self.text = body;
                self.cursor = self.text.len();
                self.message.clear();
                self.persist(false, l);
            }
            _ => {
                self.message = l
                    .text(
                        "Editor failed · original kept · check $EDITOR",
                        "Сбой редактора · текст сохранён · проверьте $EDITOR",
                    )
                    .into()
            }
        }
    }
}
