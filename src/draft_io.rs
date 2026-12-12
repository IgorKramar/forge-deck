//! Private local drafts and an opt-in, foreground Markdown editor.
//! The caller owns identity selection, terminal suspension and submission.
use serde_json::{Value, json};
use std::{
    cell::RefCell,
    collections::HashMap,
    env,
    ffi::OsStr,
    fs::{self, DirBuilder, File, Metadata, OpenOptions},
    io::{self, ErrorKind, Read, Write},
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt},
    path::{Component, Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicU64, Ordering},
};

const MAX_RECORD: usize = 128 * 1024;
const MAX_BODY: usize = 32 * 1024;

fn state_dir() -> io::Result<PathBuf> {
    env::var_os("XDG_STATE_HOME")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            env::var_os("HOME")
                .filter(|s| !s.is_empty())
                .map(|h| PathBuf::from(h).join(".local/state"))
        })
        .map(|base| base.join("forge-deck/drafts"))
        .ok_or_else(|| ErrorKind::NotFound.into())
}

fn denied() -> io::Error {
    ErrorKind::PermissionDenied.into()
}

fn owned(m: &Metadata) -> bool {
    // SAFETY: geteuid takes no arguments and returns the effective user ID.
    m.uid() == unsafe { libc::geteuid() }
}

// Check each parent before descending. Root-owned sticky temporary roots
// can contain private test homes without making their children replaceable.
fn private_dir(dir: &Path) -> io::Result<()> {
    if !dir.is_absolute() {
        return Err(denied());
    }
    let mut at = PathBuf::new();
    for component in dir.components() {
        if component == Component::ParentDir {
            return Err(denied());
        }
        at.push(component);
        let meta = match fs::symlink_metadata(&at) {
            Err(e) if e.kind() == ErrorKind::NotFound => {
                match DirBuilder::new().mode(0o700).create(&at) {
                    Ok(()) => File::open(at.parent().ok_or_else(denied)?)?.sync_all()?,
                    Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
                    Err(e) => return Err(e),
                }
                fs::symlink_metadata(&at)?
            }
            result => result?,
        };
        if !meta.is_dir()
            || !(owned(&meta) || meta.uid() == 0)
            || (meta.mode() & 0o022 != 0 && meta.mode() & 0o1000 == 0)
            || (at == dir && (!owned(&meta) || meta.mode() & 0o077 != 0))
        {
            return Err(denied());
        }
    }
    Ok(())
}

fn checked_file(path: &Path, lock: bool) -> io::Result<File> {
    let file = OpenOptions::new()
        .read(true)
        .write(lock)
        .create(lock)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_NOCTTY)
        .open(path)?;
    let meta = file.metadata()?;
    if !meta.is_file() || meta.nlink() != 1 || !owned(&meta) || meta.mode() & 0o077 != 0 {
        return Err(denied());
    }
    Ok(file)
}

fn read_private(path: &Path, limit: usize) -> io::Result<Vec<u8>> {
    let mut bytes = vec![];
    checked_file(path, false)?
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > limit {
        return Err(ErrorKind::InvalidData.into());
    }
    Ok(bytes)
}

fn write_new(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

// A stable FNV-1a index keeps arbitrary identifiers out of paths. It is
// neither encryption nor an identity check. Always compare the full key.
fn index(key: &str) -> String {
    let hash = key.bytes().fold(0xcbf29ce484222325_u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
    });
    format!("{hash:016x}")
}

pub struct Store {
    dir: PathBuf,
    // Use stable lock inodes separate from atomically replaced records.
    locks: RefCell<HashMap<String, File>>,
}

impl Store {
    pub fn open() -> io::Result<Self> {
        Self::at(state_dir()?)
    }

    fn at(dir: PathBuf) -> io::Result<Self> {
        private_dir(&dir)?;
        Ok(Self {
            dir,
            locks: RefCell::new(HashMap::new()),
        })
    }

    /// Retain the lease between recovery and the next edit, even if no record exists.
    pub fn load(&self, key: &str) -> io::Result<Option<Value>> {
        if key.is_empty() || key.len() > MAX_RECORD {
            return Err(ErrorKind::InvalidInput.into());
        }
        private_dir(&self.dir)?;
        let name = index(key);
        if !self.locks.borrow().contains_key(key) {
            let lock = checked_file(&self.dir.join(format!("{name}.lock")), true)?;
            lock.try_lock().map_err(io::Error::from)?;
            self.locks.borrow_mut().insert(key.to_owned(), lock);
        }
        let bytes = match read_private(&self.dir.join(format!("{name}.json")), MAX_RECORD) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        let mut record: Value =
            serde_json::from_slice(&bytes).map_err(|_| ErrorKind::InvalidData)?;
        if record["version"] != 1 || record["key"] != key || record.get("value").is_none() {
            return Err(ErrorKind::InvalidData.into());
        }
        Ok(Some(record["value"].take()))
    }

    pub fn save(&self, key: &str, value: &Value) -> io::Result<()> {
        self.load(key)?;
        let record = json!({"version":1,"key":key,"value":value}).to_string();
        if record.len() > MAX_RECORD {
            return Err(ErrorKind::InvalidInput.into());
        }
        let path = self.dir.join(format!("{}.json", index(key)));
        // A crash before rename leaves only an incomplete staging file.
        let tmp = path.with_extension("part");
        unlink(&tmp)?;
        if let Err(e) = write_new(&tmp, record.as_bytes()).and_then(|_| fs::rename(&tmp, path)) {
            let _ = unlink(&tmp);
            return Err(e);
        }
        File::open(&self.dir)?.sync_all()
    }

    pub fn remove(&self, key: &str) -> io::Result<()> {
        self.load(key)?;
        let path = self.dir.join(format!("{}.json", index(key)));
        unlink(&path.with_extension("part"))?;
        unlink(&path)?;
        File::open(&self.dir)?.sync_all()?;
        self.locks.borrow_mut().remove(key);
        Ok(())
    }
}

fn unlink(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

struct Scratch(PathBuf);

impl Scratch {
    fn new(parent: &Path) -> io::Result<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        for _ in 0..128 {
            let name = format!(
                ".edit-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            );
            let dir = parent.join(name);
            match DirBuilder::new().mode(0o700).create(&dir) {
                Ok(()) => return Ok(Self(dir)),
                Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
        Err(ErrorKind::AlreadyExists.into())
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub fn edit(text: &str) -> io::Result<String> {
    let editor = env::var_os("EDITOR").ok_or(ErrorKind::NotFound)?;
    edit_with(&state_dir()?, &editor, text)
}

fn validate(text: &str) -> io::Result<()> {
    if text.len() > MAX_BODY
        || text.chars().any(|c| {
            (c.is_control() && !matches!(c, '\n' | '\t'))
                || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'|'\u{2028}'|'\u{2029}')
        })
        || json!({"body":text}).to_string().len() > MAX_BODY
    {
        return Err(ErrorKind::InvalidData.into());
    }
    Ok(())
}

fn edit_with(dir: &Path, editor: &OsStr, text: &str) -> io::Result<String> {
    let program = Path::new(editor);
    if !program.is_absolute()
        && (program.file_name() != Some(editor)
            || editor
                .as_encoded_bytes()
                .iter()
                .any(|b| !b.is_ascii_alphanumeric() && !b"-_+.".contains(b)))
    {
        return Err(ErrorKind::InvalidInput.into());
    }
    validate(text)?;
    private_dir(dir)?;
    let tmp = Scratch::new(dir)?;
    let file = tmp.0.join("comment.md");
    write_new(&file, text.as_bytes())?;
    // The executable is chosen by the user. Do not copy tokens or repository
    // environment into it. Only an absolute path or a single command is accepted.
    let mut cmd = Command::new(program);
    cmd.arg(&file).current_dir(&tmp.0).env_clear();
    for key in [
        "HOME",
        "TERM",
        "COLORTERM",
        "LANG",
        "LC_ALL",
        "LC_CTYPE",
        "XDG_CONFIG_HOME",
        "XDG_STATE_HOME",
    ] {
        if let Some(value) = env::var_os(key) {
            cmd.env(key, value);
        }
    }
    let path = env::var_os("PATH").ok_or(ErrorKind::NotFound)?;
    let paths = env::split_paths(&path).filter(|p| p.is_absolute());
    cmd.env(
        "PATH",
        env::join_paths(paths).map_err(|_| ErrorKind::InvalidInput)?,
    );
    for key in ["TMPDIR", "TMP", "TEMP"] {
        cmd.env(key, &tmp.0);
    }
    if !cmd.status()?.success() {
        return Err(io::Error::other("Editor did not complete"));
    }
    let updated = String::from_utf8(read_private(&file, MAX_BODY)?)
        .map_err(|_| ErrorKind::InvalidData)?
        .replace("\r\n", "\n");
    validate(&updated)?;
    Ok(updated)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{PermissionsExt, symlink};

    fn test_dir() -> Scratch {
        Scratch::new(&env::temp_dir()).unwrap()
    }

    fn set_mode(path: &Path, mode: u32) {
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    }

    #[test]
    fn exact_scope_is_durable_and_an_interrupted_save_keeps_the_old_record() {
        let home = test_dir();
        let dir = home.0.join("state/forge-deck/drafts");
        let key = "github/example.org/12/项目/../../test/#12";
        let record = json!({"body":"Для проверки 🧩\n\n**Inspect**","unknown":true});
        let file = dir.join(format!("{}.json", index(key)));
        let store = Store::at(dir.clone()).unwrap();
        assert_eq!(store.load(key).unwrap(), None);
        store.save(key, &record).unwrap();
        assert_eq!(file.metadata().unwrap().mode() & 0o777, 0o600);
        assert_eq!(dir.metadata().unwrap().mode() & 0o777, 0o700);
        assert!(!file.to_string_lossy().contains("example.org"));
        write_new(&file.with_extension("part"), b"{").unwrap();
        drop(store);
        let reopened = Store::at(dir).unwrap();
        for other in ["other host", "other account", "other line", "other object"] {
            assert_eq!(reopened.load(other).unwrap(), None);
        }
        assert_eq!(reopened.load(key).unwrap().as_ref(), Some(&record));
        let large = json!({"body":"x".repeat(MAX_RECORD)});
        assert!(reopened.save(key, &large).is_err());
        assert_eq!(reopened.load(key).unwrap(), Some(record));
        reopened.save(key, &json!("new")).unwrap();
        assert_eq!(reopened.load(key).unwrap(), Some(json!("new")));
        reopened.remove(key).unwrap();
        assert_eq!(reopened.load(key).unwrap(), None);
        assert!(!file.exists() && !file.with_extension("part").exists());
    }

    #[test]
    fn one_editor_per_key_until_removal_or_exit() {
        let home = test_dir();
        let first = Store::at(home.0.clone()).unwrap();
        let other = Store::at(home.0.clone()).unwrap();
        first.load("one").unwrap();
        assert_eq!(other.load("one").unwrap_err().kind(), ErrorKind::WouldBlock);
        other.save("two", &json!("独立")).unwrap();
        first.save("one", &json!("mine")).unwrap();
        assert!(other.save("one", &json!("conflict")).is_err());
        assert!(other.remove("one").is_err());
        first.remove("one").unwrap();
        other.save("one", &json!("replacement")).unwrap();
        drop(other);
        assert_eq!(first.load("one").unwrap(), Some(json!("replacement")));
    }

    #[test]
    fn unsafe_or_misaddressed_records_are_not_overwritten() {
        let home = test_dir();
        let dir = home.0.join("drafts");
        let key = "target";
        let file = dir.join(format!("{}.json", index(key)));
        let store = Store::at(dir.clone()).unwrap();
        for body in [
            "{".to_owned(),
            "x".repeat(MAX_RECORD + 1),
            json!({"version":1,"key":"wrong","value":"private"}).to_string(),
            json!({"version":2,"key":key,"value":"future"}).to_string(),
        ] {
            write_new(&file, body.as_bytes()).unwrap();
            assert!(store.load(key).is_err());
            assert!(store.save(key, &Value::Null).is_err());
            assert!(store.remove(key).is_err());
            assert_eq!(fs::read_to_string(&file).unwrap(), body);
            fs::remove_file(&file).unwrap();
        }
        let external = home.0.join("external");
        write_new(&external, b"sentinel").unwrap();
        symlink(&external, &file).unwrap();
        assert!(store.save(key, &json!(1)).is_err());
        fs::remove_file(&file).unwrap();
        fs::hard_link(&external, &file).unwrap();
        assert!(store.save(key, &json!(1)).is_err());
        assert_eq!(fs::read(&external).unwrap(), b"sentinel");
        fs::remove_file(&file).unwrap();
        store.save(key, &json!("hi")).unwrap();
        set_mode(&file, 0o644);
        assert!(store.load(key).is_err());
        set_mode(&dir, 0o755);
        assert!(store.save(key, &json!("no")).is_err());
        assert!(Store::at(dir.clone()).is_err());
        let link = home.0.join("symlink");
        symlink(&dir, &link).unwrap();
        assert!(Store::at(link.join("deeper")).is_err());
        assert!(!dir.join("deeper").exists());
        assert!(Store::at(home.0.join("../outside")).is_err());
        assert!(Store::at("relative".into()).is_err());
    }

    #[test]
    fn editor_gets_one_private_path_and_markdown_as_data() {
        let home = test_dir();
        let editor = home.0.join("test editor");
        let draft = "qG?: $HOME *\n## 世界\n";
        let script = r#"#!/bin/sh
set -eu
test "$#" -eq 1
test "$1" = "$PWD/comment.md"
test "$(stat -c %a "$1")" = 600
test "$(stat -c %a "$PWD")" = 700
printf 'Редакция\r\n' >> "$1"
"#;
        write_new(&editor, script.as_bytes()).unwrap();
        set_mode(&editor, 0o700);
        let updated = edit_with(&home.0, editor.as_os_str(), draft).unwrap();
        assert_eq!(updated, format!("{draft}Редакция\n"));
        assert_eq!(fs::read_dir(&home.0).unwrap().count(), 1);
    }

    #[test]
    fn invalid_editor_results_fail_and_private_workspace_is_cleaned() {
        let home = test_dir();
        let editor = home.0.join("test-helper");
        for bad in ["", "../editor", "nano -w", "vim;echo", "./relative"] {
            assert_eq!(
                edit_with(&home.0, OsStr::new(bad), "old")
                    .unwrap_err()
                    .kind(),
                ErrorKind::InvalidInput
            );
        }
        for script in [
            "exit 1",
            r#"rm "$1"; ln -s /dev/null "$1""#,
            r#"chmod 644 "$1""#,
            r#"printf '\033]52;c;bad\007' > "$1""#,
            r#"printf '\377' > "$1""#,
            r#"head -c 40000 /dev/zero > "$1""#,
            r#"rm "$1"; mkfifo "$1""#,
        ] {
            fs::write(&editor, format!("#!/bin/sh\n{script}\n")).unwrap();
            set_mode(&editor, 0o700);
            assert!(edit_with(&home.0, editor.as_os_str(), "old").is_err());
            assert_eq!(fs::read_dir(&home.0).unwrap().count(), 1);
        }
    }
}
