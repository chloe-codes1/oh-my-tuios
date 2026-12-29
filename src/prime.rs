use std::{
    fs, thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, bail};
use clap::Args;

use crate::{
    board,
    config::{self, Settings},
    ledger::{self, PaneId, Request, RequestId, Store},
    request,
    tuios::Tuios,
};

#[derive(Debug, Args)]
pub(crate) struct Options {
    /// `boss`, or the ID of the request you were given
    #[arg(value_name = "boss|ID")]
    role: String,
}

/// Prints everything an agent needs to begin, so that it takes one command instead of several.
pub(crate) fn run(options: &Options, settings: &Settings, store: &Store, tuios: &dyn Tuios) -> Result<()> {
    if options.role == "boss" {
        println!("{}\n\n# Now\n", guide("boss-flow.md")?.trim_end());
        return board::print_digest(&board::DigestOptions::default(), settings, store, tuios);
    }
    let id = RequestId::new(options.role.as_str());
    let pane = request::caller().map(|caller| caller.0.pane);
    let request = registered(store, &id, pane.as_ref(), Duration::from_secs(15))?;
    let is_worker = pane.is_some() && request.pane != pane;
    let role = if is_worker { "Worker" } else { "Task boss" };
    println!("{}\n\n# Your request\n", for_role(&guide("task-brief.md")?, role));
    request::print_request(&request);
    Ok(())
}

fn guide(name: &str) -> Result<String> {
    let path = config::folder().join(name);
    fs::read_to_string(&path)
        .with_context(|| format!("{} is missing. Install it with: omt install boss", path.display()))
}

/// `omt spin` records the pane only after the agent in it got its first prompt.
fn registered(store: &Store, id: &RequestId, pane: Option<&PaneId>, patience: Duration) -> Result<Request> {
    let started = Instant::now();
    loop {
        let ledger = store.read()?;
        let request = ledger.known(id)?;
        if pane.is_none_or(|pane| ledger::owned_by(request, "", pane)) {
            return Ok(request.clone());
        }
        if started.elapsed() >= patience {
            bail!("This pane is not registered for {id}. Do not start the work. Tell whoever gave it to you.");
        }
        thread::sleep(Duration::from_millis(500));
    }
}

fn for_role(text: &str, role: &str) -> String {
    let mut parts = text.trim_end().split("\n## ");
    let intro = parts.next().unwrap_or_default().trim_end();
    match parts.find(|part| part.lines().next() == Some(role)) {
        Some(part) => format!("{intro}\n\n## {}", part.trim_end()),
        None => text.trim_end().to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_role_gets_the_shared_part_and_its_own() {
        let text = "# Brief\n\nShared.\n\n## Task boss\n\nLead.\n\n## Worker\n\nHelp.\n";
        assert_eq!(for_role(text, "Task boss"), "# Brief\n\nShared.\n\n## Task boss\n\nLead.");
        assert_eq!(for_role(text, "Worker"), "# Brief\n\nShared.\n\n## Worker\n\nHelp.");
        assert_eq!(for_role("# Mine\n\nAll of it.\n", "Worker"), "# Mine\n\nAll of it.");
    }

    #[test]
    fn a_pane_without_the_request_does_not_start() {
        let folder = tempfile::tempdir().unwrap();
        let store = Store::new(folder.path().join("requests.jsonl"));
        let zone = jiff::tz::TimeZone::UTC;
        let add = request::Action::add("Fix it".to_owned());
        request::execute(add, &store, &zone).unwrap();
        let (id, own, other) = (RequestId::new("R-001"), PaneId::new("own"), PaneId::new("other"));
        let assign =
            request::Action::Assign { id: id.clone(), session: "work".to_owned(), pane: own.clone(), parent: None };
        request::execute(assign, &store, &zone).unwrap();
        assert!(registered(&store, &id, Some(&own), Duration::ZERO).is_ok());
        assert!(registered(&store, &id, None, Duration::ZERO).is_ok());
        let error = registered(&store, &id, Some(&other), Duration::ZERO).unwrap_err().to_string();
        assert!(error.contains("not registered for R-001"), "{error}");
    }
}
