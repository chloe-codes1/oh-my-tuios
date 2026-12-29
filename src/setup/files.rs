use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Write,
    iter,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result};
use jiff::{Timestamp, tz::TimeZone};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use toml::de::DeTable;

use super::guards::Guarded;
use crate::config;

#[derive(Debug, Clone, Copy)]
pub(super) enum Marks {
    Shell,
    Markdown,
    /// One marked line. Codex rewrites its settings and moves comments, so a block could swallow what it adds.
    Toml,
}

const TOML_MARK: &str = " # oh-my-tuios";

impl Marks {
    fn of(path: &Path) -> Self {
        match path.extension().and_then(|extension| extension.to_str()) {
            Some("md") => Self::Markdown,
            Some("toml") => Self::Toml,
            _ => Self::Shell,
        }
    }

    fn pair(self) -> (&'static str, &'static str) {
        match self {
            Self::Shell | Self::Toml => ("# >>> oh-my-tuios >>>", "# <<< oh-my-tuios <<<"),
            Self::Markdown => ("<!-- >>> oh-my-tuios >>> -->", "<!-- <<< oh-my-tuios <<< -->"),
        }
    }

    fn wrap(self, body: &str) -> String {
        let (start, end) = self.pair();
        match self {
            Self::Toml => format!("{body}{TOML_MARK}\n"),
            Self::Shell | Self::Markdown => format!("{start}\n{}\n{end}\n", body.trim()),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Place {
    Top,
    Bottom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Existing {
    Replace,
    Keep,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Manifest {
    files: BTreeMap<PathBuf, String>,
    backups: BTreeMap<PathBuf, PathBuf>,
    /// Files with a marked block, and whether oh-my-tuios created them.
    blocks: BTreeMap<PathBuf, bool>,
    pub(super) jobs: BTreeSet<String>,
    pub(super) guarded: Option<Guarded>,
}

/// Changes files so that every change can be undone. The manifest is saved before each change, so an
/// interrupted run leaves nothing behind that uninstall does not know.
pub(super) struct Files {
    pub(super) dry_run: bool,
    /// Keeps what is installed as it is, and only removes what is no longer wanted.
    pub(super) only_remove: bool,
    pub(super) manifest: Manifest,
    touched: BTreeSet<PathBuf>,
}

impl Files {
    pub(super) fn load(dry_run: bool) -> Result<Self> {
        let path = Self::manifest_path();
        let manifest = if path.is_file() {
            serde_json::from_slice(&fs::read(&path)?).with_context(|| format!("reading {}", path.display()))?
        } else {
            Manifest::default()
        };
        Ok(Self { dry_run, only_remove: false, manifest, touched: BTreeSet::new() })
    }

    pub(super) fn manifest_path() -> PathBuf {
        config::folder().join("manifest.json")
    }

    pub(super) fn say(&self, action: &str, detail: impl std::fmt::Display) {
        println!("  {}{action} {detail}", if self.dry_run { "would " } else { "" });
    }

    pub(super) fn save(&self) -> Result<()> {
        if self.dry_run {
            return Ok(());
        }
        let mut text = serde_json::to_vec_pretty(&self.manifest)?;
        text.push(b'\n');
        replace(&Self::manifest_path(), &text)
    }

    pub(super) fn installed(&self, path: &Path) -> bool {
        self.manifest.files.contains_key(path)
    }

    fn is_untouched(&self, path: &Path) -> bool {
        let Some(recorded) = self.manifest.files.get(path) else { return false };
        !path.is_symlink() && fs::read(path).is_ok_and(|data| hash(&data) == *recorded)
    }

    pub(super) fn delete(&self, path: &Path) -> Result<()> {
        if self.dry_run || !path.is_file() {
            return Ok(());
        }
        fs::remove_file(path).with_context(|| format!("removing {}", path.display()))
    }

    pub(super) fn keep(&mut self, path: &Path) {
        self.touched.insert(path.to_owned());
    }

    pub(super) fn write(&mut self, path: &Path, data: &[u8], existing: Existing) -> Result<bool> {
        self.keep(path);
        if self.only_remove || !path.is_symlink() && fs::read(path).is_ok_and(|current| current == data) {
            return Ok(false);
        }
        let present = path.symlink_metadata().is_ok();
        if present && existing == Existing::Keep && !self.manifest.files.contains_key(path) {
            println!("  keep your own {}, so ours is not installed", path.display());
            return Ok(false);
        }
        let backup = (present && !self.is_untouched(path)).then(|| self.back_up(path)).transpose()?;
        self.say("write", path.display());
        self.manifest.files.insert(path.to_owned(), hash(data));
        self.save()?;
        if !self.dry_run {
            if let Some(backup) = backup {
                fs::rename(path, backup)?;
            }
            replace(path, data)?;
        }
        Ok(true)
    }

    /// Creates a file for the user to edit, and leaves it alone from then on.
    pub(super) fn seed(&mut self, path: &Path, data: &[u8]) -> Result<()> {
        if path.symlink_metadata().is_ok() {
            self.touched.insert(path.to_owned());
            return Ok(());
        }
        self.write(path, data, Existing::Keep).map(drop)
    }

    fn back_up(&mut self, path: &Path) -> Result<PathBuf> {
        let name = path.file_name().and_then(|name| name.to_str()).context("the file name must be UTF-8")?;
        let stamp = Timestamp::now().to_zoned_datetime(TimeZone::system()).strftime("%Y%m%d%H%M%S%6f").to_string();
        let backup = path.with_file_name(format!("{name}.bak-{stamp}"));
        self.say("back up", format!("{} as {}", path.display(), backup.display()));
        let interrupted = self.manifest.backups.get(path).is_some_and(|backup| !backup.exists());
        if interrupted || !self.manifest.files.contains_key(path) {
            self.manifest.backups.insert(path.to_owned(), backup.clone());
        }
        Ok(backup)
    }

    pub(super) fn block(&mut self, path: &Path, body: &str, place: Place) -> Result<()> {
        self.keep(path);
        let marks = Marks::of(path);
        // Several modules share the block for agents, so removing one changes it.
        if self.only_remove && matches!(marks, Marks::Shell) {
            return Ok(());
        }
        let current = if path.is_file() { fs::read_to_string(path)? } else { String::new() };
        let block = marks.wrap(body);
        if current.contains(&block) {
            return Ok(());
        }
        let rest = without_block(path, &current).unwrap_or(current);
        let text = match place {
            Place::Top => format!("{block}{rest}"),
            Place::Bottom if rest.is_empty() => block,
            Place::Bottom => format!("{rest}\n{block}"),
        };
        self.say("add a marked block to", path.display());
        self.manifest.blocks.entry(path.to_owned()).or_insert_with(|| !path.exists());
        self.save()?;
        self.edit(path, &text)
    }

    pub(super) fn folder(&self, path: &Path) -> Result<()> {
        if self.dry_run { Ok(()) } else { Ok(fs::create_dir_all(path)?) }
    }

    /// Replaces the text of a file the user owns, through a symlink and with the same permissions.
    pub(super) fn edit(&self, path: &Path, text: &str) -> Result<()> {
        if self.dry_run {
            return Ok(());
        }
        replace(&path.canonicalize().unwrap_or_else(|_| path.to_owned()), text.as_bytes())
    }

    /// Removes what an earlier version installed and this one did not.
    pub(super) fn remove_stale(&mut self) -> Result<()> {
        self.undo(|files, path| !files.touched.contains(path))
    }

    pub(super) fn remove_all(&mut self) -> Result<()> {
        self.undo(|_, _| true)
    }

    fn undo(&mut self, chosen: impl Fn(&Self, &Path) -> bool) -> Result<()> {
        for (path, created) in self.manifest.blocks.clone() {
            if chosen(self, &path) {
                self.remove_block(&path, created)?;
                self.manifest.blocks.remove(&path);
                self.save()?;
            }
        }
        for path in self.manifest.files.keys().cloned().collect::<Vec<_>>() {
            if chosen(self, &path) {
                self.remove(&path)?;
                self.manifest.files.remove(&path);
                self.manifest.backups.remove(&path);
                self.save()?;
            }
        }
        Ok(())
    }

    fn remove_block(&self, path: &Path, created: bool) -> Result<()> {
        if !path.is_file() {
            return Ok(());
        }
        let Some(rest) = without_block(path, &fs::read_to_string(path)?) else { return Ok(()) };
        self.say("remove the marked block from", path.display());
        if created && rest.trim().is_empty() {
            return self.delete(path);
        }
        self.edit(path, &rest)
    }

    fn remove(&self, path: &Path) -> Result<()> {
        if path.symlink_metadata().is_ok() {
            if !self.is_untouched(path) {
                println!("  keep {} (changed since it was installed)", path.display());
                return Ok(());
            }
            self.say("remove", path.display());
            if !self.dry_run {
                fs::remove_file(path)?;
                if path.ends_with("SKILL.md")
                    && let Some(folder) = path.parent()
                {
                    // Fails, as it should, when the user keeps something else in it.
                    fs::remove_dir(folder).ok();
                }
            }
        }
        if let Some(backup) = self.manifest.backups.get(path).filter(|backup| backup.symlink_metadata().is_ok()) {
            self.say("restore", path.display());
            if !self.dry_run {
                fs::rename(backup, path)?;
            }
        }
        Ok(())
    }
}

fn hash(data: &[u8]) -> String {
    Sha256::digest(data).iter().map(|byte| format!("{byte:02x}")).collect()
}

pub(super) fn without_block(path: &Path, text: &str) -> Option<String> {
    let marks = Marks::of(path);
    let (start, end) = marks.pair();
    if matches!(marks, Marks::Toml) {
        // Up to 0.1.1 this was a block, which can hold settings of the user by now.
        let block = text.contains(start);
        // TOML allows a key only once, so the one outside every table is ours.
        let ours = root_lines(text).position(|line| block && line.trim_end() == "check_for_update_on_startup = false");
        let is_ours = |index: usize, line: &str| {
            let line = line.trim_end();
            line.ends_with(TOML_MARK) || block && [start, end].contains(&line) || ours == Some(index)
        };
        let lines = text.split_inclusive('\n').enumerate();
        let rest: String = lines.filter(|(index, line)| !is_ours(*index, line)).map(|(_, line)| line).collect();
        return (rest != text).then_some(rest);
    }
    let (before, rest) = text.split_once(start)?;
    let (_, after) = rest.split_once(end)?;
    let before = before.strip_suffix('\n').unwrap_or(before);
    let after = after.strip_prefix('\n').unwrap_or(after);
    let gap = if before.is_empty() || before.ends_with('\n') || after.is_empty() { "" } else { "\n" };
    Some(format!("{before}{gap}{after}"))
}

/// The lines of a TOML file before its first table. A key after them belongs to a table.
pub(super) fn root_lines(text: &str) -> impl Iterator<Item = &str> {
    // A line inside an array or a long text can look like a table. What comes before it is not complete TOML then.
    let is_table = |start: &usize| {
        text[*start..].trim_start_matches([' ', '\t']).starts_with('[') && DeTable::parse(&text[..*start]).is_ok()
    };
    let end = iter::once(0).chain(text.match_indices('\n').map(|(index, _)| index + 1)).find(is_table);
    text[..end.unwrap_or(text.len())].lines()
}

/// Writes a file in one step, so that a reader never sees half of it.
pub(super) fn replace(path: &Path, data: &[u8]) -> Result<()> {
    let folder = path.parent().context("a file needs a folder")?;
    fs::create_dir_all(folder).with_context(|| format!("creating {}", folder.display()))?;
    let mode = fs::metadata(path).map_or(0o644, |current| current.permissions().mode());
    let mut file = tempfile::NamedTempFile::new_in(folder)?;
    file.write_all(data)?;
    file.as_file().set_permissions(fs::Permissions::from_mode(mode))?;
    file.as_file().sync_all()?;
    file.persist(path).with_context(|| format!("writing {}", path.display()))?;
    Ok(())
}
