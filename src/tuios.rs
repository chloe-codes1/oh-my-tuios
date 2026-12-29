use std::{
    collections::HashMap,
    env,
    io::Read,
    os::unix::process::CommandExt,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Deserializer, de::DeserializeOwned};

use crate::{
    config,
    ledger::{PaneId, Place},
};

/// tuios refuses a message of 8 KiB or more.
pub(crate) const MAIL_LIMIT: usize = 7800;

/// tuios refuses a longer question.
const QUESTION_LIMIT: usize = 160;

pub(crate) trait Tuios {
    fn run(&self, args: &[&str]) -> Result<String>;
}

pub(crate) struct Cli {
    timeout: Option<Duration>,
}

impl Cli {
    pub(crate) fn new() -> Self {
        Self { timeout: None }
    }

    pub(crate) fn with_timeout(timeout: Duration) -> Self {
        Self { timeout: Some(timeout) }
    }
}

impl Tuios for Cli {
    fn run(&self, args: &[&str]) -> Result<String> {
        let mut command = command();
        command.args(args);
        output(command, self.timeout)
    }
}

/// tuios passes its variables on to every pane, where those of Warp make agents send Warp notifications.
fn command() -> Command {
    let mut command = Command::new("tuios");
    for (name, _) in env::vars_os() {
        if name.to_str().is_some_and(|name| name.starts_with("WARP_") || name.starts_with("TERM_PROGRAM")) {
            command.env_remove(name);
        }
    }
    command
}

/// Shows a session in this terminal. Returns only when that fails.
pub(crate) fn attach(session: &str) -> Result<()> {
    Err(command().args(["attach", session]).exec()).context("could not run tuios")
}

/// Runs a program and returns what it printed. The timeout covers programs that hang while
/// the caller holds a lock.
pub(crate) fn output(mut command: Command, timeout: Option<Duration>) -> Result<String> {
    let name = command.get_program().to_string_lossy().into_owned();
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .with_context(|| format!("could not run {name}"))?;
    let stdout = drain(child.stdout.take());
    let stderr = drain(child.stderr.take());
    let started = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if timeout.is_some_and(|timeout| started.elapsed() > timeout) {
            child.kill()?;
            child.wait()?;
            bail!("{name} did not answer in time");
        }
        thread::sleep(Duration::from_millis(2));
    };
    let stdout = stdout.join().unwrap_or_default();
    let stderr = stderr.join().unwrap_or_default();
    if !status.success() {
        let reason = [stderr.trim(), stdout.trim()].into_iter().find(|text| !text.is_empty());
        bail!("{}", reason.map_or_else(|| format!("{name} failed: {status}"), ToOwned::to_owned));
    }
    Ok(stdout)
}

fn drain(stream: Option<impl Read + Send + 'static>) -> thread::JoinHandle<String> {
    thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut stream) = stream {
            stream.read_to_end(&mut bytes).ok();
        }
        String::from_utf8_lossy(&bytes).into_owned()
    })
}

fn or_default<'de, T: Default + Deserialize<'de>, D: Deserializer<'de>>(input: D) -> Result<T, D::Error> {
    Ok(Option::deserialize(input)?.unwrap_or_default())
}

macro_rules! tuios_record {
    ($name:ident { $($field:ident: $kind:ty),* $(,)? }) => {
        #[derive(Debug, Clone, Deserialize)]
        pub(crate) struct $name {
            pub(crate) window_id: PaneId,
            $(#[serde(default, deserialize_with = "or_default")] pub(crate) $field: $kind,)*
        }
    };
}

#[derive(Debug, Clone, Default, Deserialize)]
pub(crate) struct Parent {
    #[serde(default, deserialize_with = "or_default")]
    pub(crate) window: String,
}

tuios_record!(Agent {
    parent: Parent,
    session: String,
    name: String,
    state: String,
    harness_id: String,
    agent_session_id: String,
    agent_state_at: i64,
    cwd: String,
    foreground: String,
    focused: bool,
    finished_unread: bool,
    needs_you: bool,
    draft_held: bool,
    queued: u32,
    subagents: u32,
    unread: u32,
});

impl Agent {
    pub(crate) fn rests(&self) -> bool {
        matches!(self.state.as_str(), "idle" | "done")
    }
}

tuios_record!(Window {
    workspace: u32,
    custom_name: String,
    display_name: String,
    agent_state: String,
    foreground_cmd: String,
    cwd: String,
    pid: i32,
    focused: bool,
});

impl Window {
    pub(crate) fn has_agent(&self) -> bool {
        !matches!(self.agent_state.as_str(), "" | "none")
    }
}

#[derive(Debug, Deserialize)]
pub(crate) struct Session {
    pub(crate) name: String,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Workspace {
    pub(crate) workspace: u32,
    #[serde(default, deserialize_with = "or_default")]
    pub(crate) name: String,
    pub(crate) window_count: u32,
}

/// The last arguments of `start-agent`. tuios types a prompt, and `OpenCode` can lose what is typed while it starts,
/// so it gets the prompt as an option of its own. tuios would then wait until that work is done.
pub(crate) fn first_prompt<'a>(command: &str, prompt: &'a str, option: Option<&'a str>) -> Vec<&'a str> {
    if config::Agent::of(command) == Some(config::Agent::Opencode) {
        return vec!["--no-wait", "--", "--prompt", prompt];
    }
    let mut args = vec!["--prompt", prompt];
    args.extend(option.into_iter().flat_map(|option| ["--", option]));
    args
}

/// A state that tuios only read from the screen can be wrong while an agent starts.
pub(crate) fn reports_work(tuios: &dyn Tuios, session: &str, pane: &PaneId) -> bool {
    #[derive(Deserialize)]
    struct Report {
        state: String,
        source: String,
    }
    read::<Report>(tuios, &["get-agent-state", "-s", session, "-w", pane.as_str(), "--json"]).is_ok_and(|report| {
        report.source == "report" && matches!(report.state.as_str(), "working" | "needs_input" | "done")
    })
}

fn read<T: DeserializeOwned>(tuios: &dyn Tuios, args: &[&str]) -> Result<T> {
    serde_json::from_str(&tuios.run(args)?).with_context(|| format!("unexpected answer from tuios {}", args[0]))
}

fn read_agents(tuios: &dyn Tuios, scope: &[&str]) -> Result<Vec<Agent>> {
    #[derive(Deserialize)]
    struct Answer {
        agents: Vec<Agent>,
    }
    Ok(read::<Answer>(tuios, &[&["list-agents"], scope, &["--json"]].concat())?.agents)
}

pub(crate) fn agents(tuios: &dyn Tuios, session: &str) -> Result<Vec<Agent>> {
    read_agents(tuios, &["-s", session])
}

pub(crate) fn running_agents(tuios: &dyn Tuios) -> Result<Vec<Agent>> {
    read_agents(tuios, &["--all-sessions"])
}

pub(crate) fn windows(tuios: &dyn Tuios, session: &str) -> Result<Vec<Window>> {
    #[derive(Deserialize)]
    struct Answer {
        windows: Vec<Window>,
    }
    Ok(read::<Answer>(tuios, &["list-windows", "-s", session, "--json"])?.windows)
}

pub(crate) fn sessions(tuios: &dyn Tuios) -> Result<Vec<Session>> {
    read(tuios, &["list-sessions", "--json"])
}

pub(crate) fn workspaces(tuios: &dyn Tuios, session: &str) -> Result<Vec<Workspace>> {
    #[derive(Deserialize)]
    struct Answer {
        workspaces: Vec<Workspace>,
    }
    Ok(read::<Answer>(tuios, &["list-workspaces", "-s", session, "--json"])?.workspaces)
}

pub(crate) fn layout(tuios: &dyn Tuios, session: &str) -> Result<String> {
    #[derive(Deserialize)]
    struct Answer {
        #[serde(default, deserialize_with = "or_default")]
        layout_mode: String,
    }
    Ok(read::<Answer>(tuios, &["session-info", "-s", session, "--json"])?.layout_mode)
}

pub(crate) type LivePanes = HashMap<Place, Agent>;

pub(crate) fn live_panes(tuios: &dyn Tuios) -> Result<LivePanes> {
    let place = |agent: &Agent| Place { session: agent.session.clone(), pane: agent.window_id.clone() };
    Ok(read_agents(tuios, &["--all", "--all-sessions"])?.into_iter().map(|agent| (place(&agent), agent)).collect())
}

pub(crate) fn mail(tuios: &dyn Tuios, session: &str, pane: &str, message: &str) -> Result<()> {
    tuios.run(&["send-agent-message", "-s", session, "-w", pane, message]).map(drop)
}

pub(crate) fn fit(text: &str, limit: usize, mark: &str) -> String {
    if text.len() <= limit {
        return text.to_owned();
    }
    let end = text.floor_char_boundary(limit - mark.len());
    format!("{}{mark}", text[..end].trim_end())
}

/// tuios sends the answer as mail to the pane that runs this.
pub(crate) fn ask_person(tuios: &dyn Tuios, asker: &Place, id: &str, question: &str, answers: &[&str]) -> Result<()> {
    #[derive(Deserialize)]
    struct Item {
        window: PaneId,
        summary: String,
    }
    #[derive(Deserialize)]
    struct Inbox {
        items: Vec<Item>,
    }
    let label = format!("{id}: ");
    let full = format!("{label}{question}");
    let line = full.split_whitespace().collect::<Vec<_>>().join(" ");
    let short = fit(&line, QUESTION_LIMIT, "…");
    // tuios keeps one question for each pane: a new one would end the open one, and nobody would answer it.
    let open = read::<Inbox>(tuios, &["list-attention", "-s", &asker.session, "--kind", "ask", "--json"])?.items;
    let another_waits = open.iter().any(|item| item.window == asker.pane && !item.summary.starts_with(&label));
    if !another_waits {
        // Without --json, tuios reports a question that has no answer yet as a failure.
        let mut args = vec!["ask-human", "--no-wait", "--json"];
        args.extend(answers.iter().flat_map(|answer| ["-o", answer]));
        args.push(&short);
        tuios.run(&args)?;
    }
    if another_waits || short != line {
        let message = format!("{full}\n\nAnswers: {}", answers.join(" | "));
        let more = format!("…\nThe whole question: omt request show {id}");
        mail(tuios, &asker.session, "human", &fit(&message, MAIL_LIMIT, &more))?;
    }
    Ok(())
}

pub(crate) fn has_only_answers(tuios: &dyn Tuios, place: &Place) -> Result<bool> {
    #[derive(Deserialize)]
    struct Message {
        #[serde(default)]
        verified_human: bool,
    }
    #[derive(Deserialize)]
    struct Mailbox {
        messages: Vec<Message>,
    }
    let args = ["read-agent-messages", "-s", &place.session, "-w", place.pane.as_str(), "--unread", "--peek", "--json"];
    Ok(read::<Mailbox>(tuios, &args)?.messages.iter().all(|message| message.verified_human))
}

/// The pane this program runs in, after checking that it is the temporary one that was opened for it.
pub(crate) fn own_relay(tuios: &dyn Tuios, session: &str, name: &str, target: &PaneId) -> Result<PaneId> {
    let own = PaneId::new(env::var("TUIOS_PANE_ID").unwrap_or_default());
    let known = windows(tuios, session)?.iter().any(|window| window.window_id == own && window.custom_name == name);
    ensure!(known && own != *target, "Run this from its temporary pane.");
    Ok(own)
}
