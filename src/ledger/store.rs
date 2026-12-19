use std::{
    env,
    fs::{File, OpenOptions, Permissions},
    io::{ErrorKind, Read, Write},
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, bail};
use jiff::ZonedDateTime;

use super::model::{Change, Event, Ledger};
use crate::{config, lock, time};

#[derive(Debug, Clone)]
pub(crate) struct Store {
    path: PathBuf,
    custom: bool,
}

impl Store {
    pub(crate) fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into(), custom: true }
    }

    pub(crate) fn from_env() -> Self {
        match env::var("BOSS_LEDGER") {
            Ok(path) if !path.is_empty() => Self::new(config::expand_home(&path)),
            _ => Self { path: config::home().join(".local/state/boss/requests.jsonl"), custom: false },
        }
    }

    /// The path, when another program would not find the ledger by default.
    pub(crate) fn custom_path(&self) -> Option<&Path> {
        self.custom.then_some(self.path.as_path())
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    pub(crate) fn read(&self) -> Result<Ledger> {
        let mut file = match File::open(&self.path) {
            Ok(file) => file,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Ledger::default()),
            Err(error) => return Err(error).with_context(|| format!("opening {}", self.path.display())),
        };
        file.lock_shared()?;
        Ok(replay(&mut file)?.0)
    }

    pub(crate) fn transact(
        &self,
        now: &ZonedDateTime,
        decide: impl FnOnce(&Ledger) -> Result<Option<Change>>,
    ) -> Result<(Ledger, Option<Change>)> {
        if let Some(folder) = self.path.parent() {
            lock::private_folder(folder)?;
        }
        let mut file = OpenOptions::new()
            .read(true)
            .append(true)
            .create(true)
            .mode(0o600)
            .open(&self.path)
            .with_context(|| format!("opening {}", self.path.display()))?;
        file.lock()?;
        let (mut ledger, complete) = replay(&mut file)?;
        let Some(change) = decide(&ledger)? else { return Ok((ledger, None)) };
        let event = Event { change: change.clone(), at: time::stamp(now) };
        let mut line = serde_json::to_vec(&event)?;
        line.push(b'\n');
        ledger.apply(event)?;
        if file.metadata()?.permissions().mode() & 0o077 != 0 {
            file.set_permissions(Permissions::from_mode(0o600))?;
        }
        file.set_len(complete)?;
        file.write_all(&line)?;
        file.sync_all()?;
        Ok((ledger, Some(change)))
    }
}

/// Every record starts with this, so a last line without a newline that matches it is an
/// interrupted write. Anything else is not ours.
const START: &[u8] = br#"{"action":""#;

/// Returns the state and the length of the complete lines. An interrupted write does not count.
/// Any other damage is an error.
fn replay(file: &mut File) -> Result<(Ledger, u64)> {
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    let mut ledger = Ledger::default();
    let mut complete = 0;
    for (index, line) in bytes.split_inclusive(|byte| *byte == b'\n').enumerate() {
        let context = || format!("invalid ledger record at line {}", index + 1);
        if !line.ends_with(b"\n") {
            let whole = serde_json::from_slice::<serde::de::IgnoredAny>(line).is_ok();
            if !(line.starts_with(START) || START.starts_with(line))
                || whole && serde_json::from_slice::<Event>(line).is_err()
            {
                bail!(context());
            }
            break;
        }
        let event: Event = serde_json::from_slice(line).with_context(context)?;
        ledger.apply(event).with_context(context)?;
        complete += line.len();
    }
    Ok((ledger, u64::try_from(complete)?))
}
