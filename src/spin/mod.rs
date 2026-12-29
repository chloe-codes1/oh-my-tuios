mod tabs;
#[cfg(test)]
mod tests;

use std::{
    env,
    fs::File,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, bail};
use clap::Args;
use serde::Deserialize;
use sha2::{Digest, Sha256};

use self::tabs::Tab;
use crate::{
    config::{self, Agent, Module, Settings},
    ledger::{Ledger, PaneId, Request, RequestId, Status, Store},
    lock,
    request::{self, Action, OptionalPane, nonempty, pane_id},
    time,
    tuios::{self, Tuios},
};

/// The dock shows 22 cells for a tab, and `R-001 ` takes 6.
const TAB_TITLE: usize = 16;

#[derive(Debug, Args)]
pub(crate) struct Options {
    #[arg(required_unless_present = "ask")]
    id: Option<RequestId>,
    /// Register this as a new request first, in the words of the person who asked
    #[arg(long, value_name = "TEXT", value_parser = nonempty, conflicts_with_all = ["id", "worker"])]
    ask: Option<String>,
    /// A short title for the new request
    #[arg(long, requires = "ask")]
    title: Option<String>,
    /// The title of the new request in your language
    #[arg(long, requires = "ask")]
    title_local: Option<String>,
    /// Who asked for the new request
    #[arg(long, requires = "ask")]
    requester: Option<String>,
    /// The next concrete step of the new request
    #[arg(long, requires = "ask")]
    next_action: Option<String>,
    /// Use this existing session
    #[arg(long)]
    session: Option<String>,
    /// The folder the agent starts in
    #[arg(long, default_value = ".")]
    cwd: PathBuf,
    /// A file with the assignment
    #[arg(long)]
    brief: Option<PathBuf>,
    /// Hand the request to an agent that already runs in this pane
    #[arg(long, value_parser = pane_id, requires = "session")]
    reuse_pane: Option<PaneId>,
    /// Start a worker next to the task boss
    #[arg(long, value_name = "NAME", requires = "brief")]
    worker: Option<String>,
    /// Start this agent instead of the usual one
    #[arg(long, conflicts_with = "reuse_pane")]
    agent: Option<Agent>,
    /// Give a large request its own session
    #[arg(long, value_name = "NAME", value_parser = own_session, conflicts_with_all = ["session", "worker", "reuse_pane"])]
    big: Option<String>,
}

fn own_session(name: &str) -> Result<String, String> {
    let spelled = (1..=40).contains(&name.len())
        && name.starts_with(|c: char| c.is_ascii_alphanumeric())
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == ' ' || c == '-');
    if !spelled {
        return Err("use 1-40 letters, digits, spaces or hyphens, and start with a letter or digit".to_owned());
    }
    if name == "boss" || tabs::is_shared(name) {
        return Err("choose a name other than the shared sessions boss, requests and requests-N".to_owned());
    }
    Ok(name.to_owned())
}

#[derive(Deserialize)]
struct Started {
    window_id: PaneId,
    prompt_status: Option<String>,
    reason: Option<String>,
}

struct Spin<'run> {
    id: RequestId,
    options: &'run Options,
    settings: &'run Settings,
    store: &'run Store,
    tuios: &'run dyn Tuios,
    /// How long an agent may take to begin
    patience: Duration,
}

pub(crate) fn run(options: &Options, settings: &Settings, store: &Store, tuios: &dyn Tuios) -> Result<()> {
    let template = config::folder().join("task-brief.md");
    Spin::new(options, settings, store, tuios, &template)?.run()
}

/// Returns the request to start, and registers it when it is new.
fn request_for(options: &Options, settings: &Settings, store: &Store) -> Result<RequestId> {
    let Some(ask) = &options.ask else { return options.id.clone().context("a request ID is required") };
    let mut action = Action::add(ask.clone());
    if let Action::Add { title, title_local, requester, next_action, .. } = &mut action {
        title.clone_from(&options.title);
        title_local.clone_from(&options.title_local);
        *requester = options.requester.clone().unwrap_or_default();
        *next_action = options.next_action.clone().unwrap_or_default();
    }
    let id = request::register(action, store, &settings.zone)?;
    println!("{id}");
    Ok(id)
}

impl<'run> Spin<'run> {
    fn new(
        options: &'run Options,
        settings: &'run Settings,
        store: &'run Store,
        tuios: &'run dyn Tuios,
        template: &Path,
    ) -> Result<Self> {
        for file in std::iter::once(template).chain(options.brief.as_deref()) {
            if !file.is_file() {
                bail!("{} is missing", file.display());
            }
        }
        let id = request_for(options, settings, store)?;
        Ok(Self { id, options, settings, store, tuios, patience: Duration::from_secs(60) })
    }

    fn run(&self) -> Result<()> {
        let started = self.start_and_register();
        let is_waiting =
            || self.store.read().is_ok_and(|ledger| ledger.get(&self.id).is_some_and(|it| it.pane.is_none()));
        if self.options.ask.is_some() && started.is_err() && is_waiting() {
            return started.with_context(|| format!("{0} is registered. Start it with: omt spin {0}", self.id));
        }
        started
    }

    fn start_and_register(&self) -> Result<()> {
        let id = &self.id;
        let ledger = self.store.read()?;
        self.assignable(&ledger)?;
        // Read again under the lock, so that two bosses cannot both start the request.
        let _request_lock = self.lock(&format!(".{id}.spin.lock"))?;
        let ledger = self.store.read()?;
        let request = self.assignable(&ledger)?;

        let (session, pane, started) = match &self.options.reuse_pane {
            Some(pane) => (self.reused(request, pane)?, pane.clone(), None),
            None => {
                let (session, started) = self.start(request)?;
                (session, started.window_id.clone(), Some(started))
            }
        };
        println!("{}: {session}/{pane}", self.role());
        self.register(session.clone(), pane.clone())?;
        match started {
            None => self.hand_over(&session, &pane),
            Some(started)
                if started.prompt_status.as_deref().is_some_and(|status| status != "sent")
                    || !self.has_begun(&session, &pane) =>
            {
                let reason = started.reason.map(|reason| format!("{reason} ")).unwrap_or_default();
                bail!(
                    "The pane is registered, but the brief may not have arrived. {reason}\
                     Look at the pane before you retry."
                )
            }
            Some(_) => Ok(()),
        }
    }

    fn command(&self) -> &str {
        self.options.agent.map_or(self.settings.agent_command.as_str(), |agent| self.settings.command_for(agent))
    }

    /// Only an agent with the tuios integration reports what it does.
    fn has_begun(&self, session: &str, pane: &PaneId) -> bool {
        if Agent::of(self.command()).is_none() || !self.settings.modules.contains(&Module::Agents) {
            return true;
        }
        let started = Instant::now();
        loop {
            if tuios::reports_work(self.tuios, session, pane) {
                return true;
            }
            if started.elapsed() >= self.patience {
                return false;
            }
            thread::sleep(Duration::from_secs(1));
        }
    }

    fn role(&self) -> &'static str {
        if self.options.worker.is_some() { "worker" } else { "task boss" }
    }

    fn lock(&self, name: &str) -> Result<File> {
        lock::exclusive(&self.store.path().with_file_name(name))
    }

    fn lock_session(&self, session: &str) -> Result<File> {
        let key: String =
            Sha256::digest(session.as_bytes()).iter().take(12).map(|byte| format!("{byte:02x}")).collect();
        self.lock(&format!(".session-{key}.spin.lock"))
    }

    fn assignable<'ledger>(&self, ledger: &'ledger Ledger) -> Result<&'ledger Request> {
        let request = ledger
            .get(&self.id)
            .filter(|request| request.status != Status::Done)
            .context("Choose an open request from omt request list.")?;
        let reuses = self.options.reuse_pane.is_some();
        match &self.options.worker {
            Some(_) if request.pane.is_none() => bail!("Assign the task boss first."),
            Some(name) if !reuses && request.workers.iter().any(|worker| worker.name == *name) => {
                bail!("{name} already works on this request. Look at that worker first.")
            }
            Some(_) if self.options.session.as_ref().is_some_and(|session| *session != request.session) => {
                bail!("A worker must use its task boss's session.")
            }
            None if !reuses && request.pane.is_some() => {
                bail!("This request already has an owner. Send follow-ups there, or reassign it.")
            }
            _ => Ok(request),
        }
    }

    fn reused(&self, request: &Request, pane: &PaneId) -> Result<String> {
        let session = self.options.session.clone().unwrap_or_else(|| request.session.clone());
        if !tuios::agents(self.tuios, &session)?.iter().any(|agent| agent.window_id == *pane) {
            bail!("No agent runs in that pane of {session}.");
        }
        Ok(session)
    }

    fn start(&self, request: &Request) -> Result<(String, Started)> {
        if self.options.worker.is_some() {
            return self.start_worker(request);
        }
        // Placement can move on to another session, so new task bosses share one lock.
        let _placement_lock = self.lock_session("placement/")?;
        let wanted = self.options.big.as_ref().or(self.options.session.as_ref());
        let wanted =
            wanted.map(String::as_str).or(Some(request.session.as_str()).filter(|session| !session.is_empty()));
        let may_create = self.options.big.is_some() || wanted.is_none();
        let tab = tabs::find(self.tuios, wanted, may_create, &self.settings.workspace)?;
        let started = {
            let _session_lock = self.lock_session(&tab.session)?;
            let started = self.start_agent(&tab);
            tab.close_first_shells(self.tuios);
            started?
        };
        if let Some(warning) = tabs::layout_warning(self.tuios, &tab.session) {
            eprintln!("warning: {warning}");
        }
        let title = format!("{} {}", request.id, short_title(request.heading()));
        self.tuios.run(&["set-workspace-name", "-s", &tab.session, &tab.workspace.to_string(), &title])?;
        Ok((tab.session, started))
    }

    fn start_worker(&self, request: &Request) -> Result<(String, Started)> {
        let place = request.place().context("Assign the task boss first.")?;
        let _session_lock = self.lock_session(&place.session)?;
        let windows = tuios::windows(self.tuios, &place.session)?;
        let boss = windows
            .iter()
            .find(|window| window.window_id == place.pane)
            .context("The task boss's pane is gone. Reassign the request before you start workers.")?;
        let tab = Tab { session: place.session.clone(), workspace: boss.workspace, first_shells: Vec::new() };
        let started = self.start_agent(&tab)?;
        tabs::keep_master(self.tuios, &tab, &place.pane);
        Ok((place.session, started))
    }

    fn start_agent(&self, tab: &Tab) -> Result<Started> {
        let Options { cwd, worker, .. } = self.options;
        let id = &self.id;
        let command = self.command();
        let cwd = cwd.canonicalize().with_context(|| format!("opening {}", cwd.display()))?;
        let cwd = cwd.to_str().context("the folder name must be UTF-8")?;
        let name = worker.clone().unwrap_or_else(|| id.as_str().to_lowercase());
        let workspace = tab.workspace.to_string();
        let request_variable = format!("BOSS_REQUEST_ID={id}");
        let ledger_variable = self.store.custom_path().map(|path| format!("BOSS_LEDGER={}", path.display()));
        let mut prompt = self.assignment()?;
        if let Some(path) = self.store.custom_path() {
            prompt.push_str(&format!(" Use the ledger at {} for every omt request command.", path.display()));
        }
        let mut args = vec!["start-agent", "-s", &tab.session, command, "--name", &name];
        args.extend(["--cwd", cwd, "--env", &request_variable]);
        if let Some(variable) = &ledger_variable {
            args.extend(["--env", variable]);
        }
        args.extend(["--workspace", &workspace, "--json"]);
        let brief = self.options.brief.as_ref().map(|brief| brief.canonicalize()).transpose()?;
        let rule = config::read_rule(command, brief.as_deref());
        args.extend(tuios::first_prompt(command, &prompt, rule.as_deref()));
        match self.tuios.run(&args) {
            Ok(answer) => serde_json::from_str(&answer).context("unexpected answer from tuios start-agent"),
            // tuios also fails when only the prompt got lost. The pane is open then, and needs an owner.
            Err(error) => serde_json::from_str(&error.to_string()).map_err(|_| error),
        }
    }

    fn assignment(&self) -> Result<String> {
        let id = &self.id;
        let mut text = format!(
            "You are the {} for request {id}. First run omt prime {id}: it prints your rules and the original ask.",
            self.role()
        );
        if let Some(brief) = &self.options.brief {
            text.push_str(&format!(" Read your assignment in {}.", brief.canonicalize()?.display()));
        }
        Ok(text)
    }

    fn register(&self, session: String, pane: PaneId) -> Result<()> {
        let id = self.id.clone();
        let action = match &self.options.worker {
            Some(name) => Action::Worker {
                id,
                name: name.clone(),
                session,
                pane: OptionalPane(Some(pane)),
                progress: "Assigned".to_owned(),
            },
            None => {
                let parent = env::var("TUIOS_PANE_ID").ok().filter(|pane| !pane.is_empty());
                Action::Assign { id, session, pane, parent: Some(parent.unwrap_or_else(|| "boss".to_owned())) }
            }
        };
        request::execute(action, self.store, &self.settings.zone).map(drop)
    }

    /// Waiting for a busy agent takes time, so a temporary pane sends the prompt.
    fn hand_over(&self, session: &str, pane: &PaneId) -> Result<()> {
        let id = &self.id;
        let omt = env::current_exe()?;
        let ledger = self.store.path().canonicalize()?;
        let prompt = self.assignment()?;
        let relay = self.tuios.run(&[
            "new-window",
            "-s",
            session,
            "--no-focus",
            "--print-id",
            &relay_name(id),
            "--",
            omt.to_str().context("the path of omt must be UTF-8")?,
            "relay",
            "handoff",
            ledger.to_str().context("the path of the ledger must be UTF-8")?,
            session,
            pane.as_str(),
            id.as_str(),
            &prompt,
        ])?;
        println!("Handoff started: {session}/{}", relay.trim());
        Ok(())
    }
}

fn relay_name(id: &RequestId) -> String {
    format!("handoff-{}", id.as_str().to_lowercase())
}

fn short_title(title: &str) -> String {
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    if title.chars().count() <= TAB_TITLE {
        return title;
    }
    let head: String = title.chars().take(TAB_TITLE - 1).collect();
    format!("{}…", head.trim_end())
}

#[derive(Debug, Args)]
pub(crate) struct Handoff {
    ledger: PathBuf,
    session: String,
    #[arg(value_parser = pane_id)]
    pane: PaneId,
    id: RequestId,
    prompt: String,
}

impl Handoff {
    pub(crate) fn run(&self, settings: &Settings, tuios: &dyn Tuios) -> Result<()> {
        let relay = tuios::own_relay(tuios, &self.session, &relay_name(&self.id), &self.pane)?;
        let args = ["ask-agent", "-s", &self.session, "-w", self.pane.as_str(), "--ready-timeout", "600000"];
        let sent = tuios.run(&[&args[..], &["--timeout", "7200000", "--lines", "1", "--", &self.prompt]].concat());
        let recorded = match &sent {
            Ok(_) => Ok(()),
            Err(error) => self.ask_for_a_check(settings, &error.to_string()),
        };
        tuios.run(&["close-window", "-s", &self.session, relay.as_str()]).ok();
        sent.context("could not confirm the handoff")?;
        recorded
    }

    fn ask_for_a_check(&self, settings: &Settings, error: &str) -> Result<()> {
        let store = Store::new(Path::new(&self.ledger));
        let ledger = store.read()?;
        let Some(request) = ledger.get(&self.id) else { return Ok(()) };
        let assigned = request.places().any(|place| place.pane == self.pane);
        if request.status != Status::Open || request.latest().is_some() || !assigned {
            return Ok(());
        }
        let reason = error.lines().next().unwrap_or_default().trim_end_matches('.');
        let next =
            format!("Check the handoff to {}/{}: {reason}. {}", self.session, self.pane.short(), request.next_action);
        let action = Action::follow_up(self.id.clone(), next, time::stamp(&time::now(&settings.zone)?));
        request::execute(action, &store, &settings.zone).map(drop)
    }
}
