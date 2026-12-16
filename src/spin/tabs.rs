use std::path::Path;

use anyhow::{Context, Result, bail};

use crate::{
    ledger::PaneId,
    tuios::{self, Tuios},
};

const SHARED: &str = "requests";
const LAST_SHARED: usize = 99;

pub(super) struct Tab {
    pub(super) session: String,
    pub(super) workspace: u32,
    /// The shells a new session starts with. Closing the only pane would end the session.
    pub(super) first_shells: Vec<PaneId>,
}

impl Tab {
    pub(super) fn close_first_shells(&self, tuios: &dyn Tuios) {
        for shell in &self.first_shells {
            if let Err(error) = tuios.run(&["close-window", shell.as_str(), "-s", &self.session]) {
                eprintln!("warning: could not close the first shell in {}: {error:#}", self.session);
            }
        }
    }
}

pub(super) fn is_shared(name: &str) -> bool {
    name.strip_prefix(SHARED).is_some_and(|rest| {
        rest.is_empty() || rest.strip_prefix('-').is_some_and(|number| number.parse::<usize>().is_ok())
    })
}

pub(super) fn find(tuios: &dyn Tuios, wanted: Option<&str>, may_create: bool, folder: &Path) -> Result<Tab> {
    let known: Vec<String> = tuios::sessions(tuios)?.into_iter().map(|session| session.name).collect();
    let candidates = match wanted {
        Some(session) => vec![session.to_owned()],
        None => std::iter::once(SHARED.to_owned()).chain((2..=LAST_SHARED).map(|n| format!("{SHARED}-{n}"))).collect(),
    };
    for session in candidates {
        if !known.contains(&session) {
            if !may_create {
                bail!("The session '{session}' does not exist. Choose an existing one, or pass --big NAME.");
            }
            let folder = folder.to_str().context("the workspace folder must be UTF-8")?;
            tuios.run(&["new", &session, "--detach", "--cwd", folder])?;
            let first_shells = tuios::windows(tuios, &session)?.into_iter().map(|window| window.window_id).collect();
            return Ok(Tab { session, workspace: 1, first_shells });
        }
        if let Some(workspace) = free_workspace(tuios, &session)? {
            return Ok(Tab { session, workspace, first_shells: Vec::new() });
        }
    }
    match wanted {
        Some(session) => bail!("The session '{session}' has no empty request tab. Free a tab, or choose another."),
        None => bail!("The sessions {SHARED} to {SHARED}-{LAST_SHARED} have no empty request tab. Free a tab."),
    }
}

/// A tab with another name belongs to the user, even when it is empty.
fn free_workspace(tuios: &dyn Tuios, session: &str) -> Result<Option<u32>> {
    let empty = tuios::workspaces(tuios, session)?.into_iter().filter(|tab| tab.window_count == 0);
    let usable = empty.filter(|tab| tab.name.is_empty() || names_a_request(&tab.name));
    Ok(usable.min_by_key(|tab| (!tab.name.is_empty(), tab.workspace)).map(|tab| tab.workspace))
}

fn names_a_request(name: &str) -> bool {
    let number = name.strip_prefix("R-").and_then(|rest| rest.split_once(' ')).map(|(number, _)| number);
    number.is_some_and(|number| !number.is_empty() && number.chars().all(|c| c.is_ascii_digit()))
}

pub(super) fn keep_master(tuios: &dyn Tuios, tab: &Tab, boss: &PaneId) {
    let swap = || -> Result<()> {
        let windows = tuios::windows(tuios, &tab.session)?;
        let first = windows.iter().find(|window| window.workspace == tab.workspace);
        if first.is_some_and(|window| window.window_id != *boss) {
            tuios.run(&["focus-window", "-s", &tab.session, boss.as_str()])?;
            tuios.run(&["run-command", "-s", &tab.session, "SwapWithMaster"])?;
        }
        Ok(())
    };
    if let Err(error) = swap() {
        eprintln!("warning: could not move the task boss to the left in {}: {error:#}", tab.session);
    }
}

/// tuios knows the layout only after someone has opened the session.
pub(super) fn layout_warning(tuios: &dyn Tuios, session: &str) -> Option<String> {
    let layout = tuios::layout(tuios, session).unwrap_or_default();
    let fine = matches!(layout.as_str(), "master-stack" | "unknown" | "");
    (!fine)
        .then(|| format!("the session {session} uses the layout {layout}. Press your leader key, then space, in it."))
}
