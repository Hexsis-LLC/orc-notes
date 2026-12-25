//! The person's PATH on Windows (ADR 0032): the installer adds its folder to
//! it and the uninstaller takes that out, through the app's own program, and
//! Settings reads it as Windows holds it now. NSIS cuts a long value short,
//! so it never sees one (`nsis/hooks.nsh`).
//!
//! An edit changes the one entry and nothing else: the rest of the value, its
//! order, its unexpanded variables, and its type stay as they are.

use std::ffi::OsString;
use std::path::Path;

/// A PATH as the registry holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stored {
    pub text: String,
    /// Whether Windows expands `%NAME%` in it: `REG_EXPAND_SZ`, not `REG_SZ`.
    pub expands: bool,
}

impl Stored {
    /// The value whose UTF-16 text is `wide`, with the NULs that end it, or
    /// `None` when it couldn't be written back as it was.
    pub fn from_wide(wide: &[u16], expands: bool) -> Option<Stored> {
        let end = wide
            .iter()
            .rposition(|unit| *unit != 0)
            .map_or(0, |i| i + 1);
        let text = String::from_utf16(&wide[..end]).ok()?;
        (!text.contains('\0')).then_some(Stored { text, expands })
    }
}

/// What the installer asks of the program it installs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Add,
    Remove,
}

impl Step {
    /// The step a program started with `args`, its own name first, is to
    /// take. Only a flag on its own counts, so nothing an `orcnotes://` link
    /// adds to a command line is one.
    pub fn from_args(args: impl IntoIterator<Item = OsString>) -> Option<Step> {
        let args: Vec<OsString> = args.into_iter().skip(1).collect();
        match args.as_slice() {
            [flag] if flag == "--add-to-path" => Some(Step::Add),
            [flag] if flag == "--remove-from-path" => Some(Step::Remove),
            _ => None,
        }
    }
}

/// What `stored` becomes when `step` is taken for `folder`, or `None` when it
/// stays as it is. It fails for a folder that PATH can't hold. `stored` is
/// `None` where the person has no PATH of their own, and `variable` gives an
/// environment variable's value.
pub fn edited(
    stored: Option<&Stored>,
    step: Step,
    folder: &str,
    variable: impl Fn(&str) -> Option<String>,
) -> Result<Option<Stored>, &'static str> {
    let text = stored.map_or("", |it| it.text.as_str());
    let expands = stored.is_none_or(|it| it.expands);
    // Windows finds nothing through a variable it doesn't expand, so such an
    // entry doesn't stand in for the folder, though it goes with it.
    let known = |name: &str| variable(name).filter(|_| expands || step == Step::Remove);
    let wanted = comparable(folder, known);
    let is_folder = |entry: &&str| comparable(entry, known) == wanted;
    let text = match step {
        // Windows would read these as two entries, or as a variable.
        Step::Add if folder.contains([';', '%']) => return Err("PATH can't hold this folder"),
        Step::Add if entries(text).iter().any(is_folder) => return Ok(None),
        Step::Add if text.is_empty() => folder.to_owned(),
        // One that ends in `;` still does, so removing the entry gives back
        // exactly what was there.
        Step::Add if text.ends_with(';') => format!("{text}{folder};"),
        Step::Add => format!("{text};{folder}"),
        Step::Remove if !entries(text).iter().any(is_folder) => return Ok(None),
        Step::Remove => entries(text)
            .into_iter()
            .filter(|entry| !is_folder(entry))
            .collect::<Vec<_>>()
            .join(";"),
    };
    Ok(Some(Stored { text, expands }))
}

/// The PATH Windows gives a program it starts now: the machine's, then the
/// person's, each expanded when its type says so.
pub fn joined(
    machine: Option<&Stored>,
    user: Option<&Stored>,
    variable: impl Fn(&str) -> Option<String>,
) -> String {
    [machine, user]
        .into_iter()
        .flatten()
        .map(|stored| {
            if stored.expands {
                expanded(&stored.text, &variable)
            } else {
                stored.text.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(";")
}

/// The entries of a PATH. A `;` inside a pair of quotes is part of an entry,
/// and a quote that never closes is a character like any other.
fn entries(text: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let (mut start, mut quoted) = (0, false);
    for (at, character) in text.char_indices() {
        match character {
            '"' => quoted = !quoted && text[at + 1..].contains('"'),
            ';' if !quoted => {
                found.push(&text[start..at]);
                start = at + 1;
            }
            _ => {}
        }
    }
    found.push(&text[start..]);
    found
}

/// A PATH entry in the one form every way of writing its folder shares.
fn comparable(entry: &str, variable: impl Fn(&str) -> Option<String>) -> String {
    let entry = entry.trim();
    let bare = entry
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'));
    expanded(bare.unwrap_or(entry), variable)
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_lowercase()
}

/// `text` with each `%NAME%` that `variable` knows replaced by its value.
fn expanded(text: &str, variable: impl Fn(&str) -> Option<String>) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('%') {
        out.push_str(before);
        match after
            .split_once('%')
            .and_then(|(name, tail)| Some((variable(name)?, tail)))
        {
            Some((value, tail)) => {
                out.push_str(&value);
                rest = tail;
            }
            None => {
                out.push('%');
                rest = after;
            }
        }
    }
    out + rest
}

/// Whether `folder` is one the installer made: a build folder has no
/// uninstaller, so a build never edits anyone's PATH.
pub fn is_installed(folder: &Path) -> bool {
    folder.join("uninstall.exe").is_file()
}

#[cfg(not(windows))]
pub fn now() -> Option<String> {
    None
}

#[cfg(windows)]
pub use registry::{now, take};

#[cfg(windows)]
mod registry {
    use super::{Step, Stored, edited, is_installed, joined};
    use windows_registry::{CURRENT_USER, Key, LOCAL_MACHINE, Type};

    const USER: &str = "Environment";
    const MACHINE: &str = r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment";
    const PATH: &str = "Path";
    /// `HRESULT_FROM_WIN32(ERROR_FILE_NOT_FOUND)`: there is no such value.
    const NOT_FOUND: i32 = 0x8007_0002_u32 as i32;

    type Failure = Box<dyn std::error::Error>;

    /// The PATH a program started now would get, or `None` when it can't be
    /// read.
    pub fn now() -> Option<String> {
        let machine = read(&LOCAL_MACHINE.open(MACHINE).ok()?).ok()?;
        let user = read(&CURRENT_USER.open(USER).ok()?).ok()?;
        Some(joined(machine.as_ref(), user.as_ref(), variable))
    }

    /// Takes `step` for this program's own folder, and returns the exit code
    /// the installer reads: 0 when PATH changed, 1 when there was nothing to
    /// change, 2 when it couldn't be, which leaves it as it was.
    pub fn take(step: Step) -> i32 {
        match change(step) {
            Ok(true) => 0,
            Ok(false) => 1,
            Err(_) => 2,
        }
    }

    fn change(step: Step) -> Result<bool, Failure> {
        let program = std::env::current_exe()?;
        let folder = program
            .parent()
            .filter(|folder| is_installed(folder))
            .and_then(|folder| folder.to_str())
            .ok_or("this isn't the installed app")?;
        let key = CURRENT_USER.options().read().write().open(USER)?;
        let Some(new) = edited(read(&key)?.as_ref(), step, folder, variable)? else {
            return Ok(false);
        };
        if new.expands {
            key.set_expand_string(PATH, &new.text)?;
        } else {
            key.set_string(PATH, &new.text)?;
        }
        Ok(true)
    }

    /// The PATH in `key`, or `None` when it has none.
    fn read(key: &Key) -> Result<Option<Stored>, Failure> {
        let value = match key.get_value(PATH) {
            Ok(value) => value,
            Err(error) if error.code().0 == NOT_FOUND => return Ok(None),
            Err(error) => return Err(error.into()),
        };
        let expands = match value.ty() {
            Type::ExpandString => true,
            Type::String => false,
            _ => return Err("PATH isn't text".into()),
        };
        Stored::from_wide(value.as_wide(), expands)
            .map(Some)
            .ok_or_else(|| "PATH isn't text".into())
    }

    fn variable(name: &str) -> Option<String> {
        std::env::var(name).ok()
    }
}
