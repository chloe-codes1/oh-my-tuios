use std::{
    cell::RefCell,
    collections::{BTreeMap, HashSet},
    fs,
    time::Duration,
};

use clap::Parser;
use serde_json::json;

use super::*;
use crate::config::{Choices, Module};

const WAITS: &str = "The agent is waiting on a prompt of its own, and the person has to answer it first.";

#[derive(Default)]
struct Session {
    tabs: BTreeMap<u32, String>,
    windows: Vec<(String, u32)>,
    layout: &'static str,
}

#[derive(Default)]
struct FakeTuios {
    sessions: RefCell<BTreeMap<String, Session>>,
    calls: RefCell<Vec<Vec<String>>>,
    broken: HashSet<&'static str>,
    loses_prompt: bool,
    never_begins: bool,
}

impl FakeTuios {
    fn with(self, name: &str, tabs: &[(u32, &str, usize)], layout: &'static str) -> Self {
        let mut session = Session { layout, ..Session::default() };
        session.tabs = (1..10).map(|number| (number, String::new())).collect();
        for (number, title, count) in tabs {
            session.tabs.insert(*number, (*title).to_owned());
            session.windows.extend((0..*count).map(|index| (format!("{name}-{number}-{index}"), *number)));
        }
        self.sessions.borrow_mut().insert(name.to_owned(), session);
        self
    }

    fn called(&self, words: &[&str]) -> Option<usize> {
        self.calls
            .borrow()
            .iter()
            .position(|call| call.starts_with(&words.iter().map(|w| (*w).to_owned()).collect::<Vec<_>>()))
    }

    fn started(&self) -> Vec<(String, String)> {
        let after = |call: &[String], flag| call[call.iter().position(|word| word == flag).unwrap() + 1].clone();
        let calls = self.calls.borrow();
        let starts = calls.iter().filter(|call| call[0] == "start-agent");
        starts.map(|call| (after(call, "-s"), after(call, "--workspace"))).collect()
    }
}

impl Tuios for FakeTuios {
    fn run(&self, args: &[&str]) -> Result<String> {
        self.calls.borrow_mut().push(args.iter().map(|arg| (*arg).to_owned()).collect());
        if self.broken.contains(args[0]) {
            bail!("{} failed", args[0]);
        }
        let mut sessions = self.sessions.borrow_mut();
        let named = args.iter().position(|arg| *arg == "-s").map(|index| args[index + 1]);
        let answer = match args[0] {
            "list-sessions" => json!(sessions.keys().map(|name| json!({"name": name})).collect::<Vec<_>>()),
            "new" => {
                let mut session = Session { layout: "master-stack", ..Session::default() };
                session.tabs = (1..10).map(|number| (number, String::new())).collect();
                session.windows.push(("shell".to_owned(), 1));
                sessions.insert(args[1].to_owned(), session);
                json!(null)
            }
            command => {
                let Some(session) = named.and_then(|name| sessions.get_mut(name)) else { return Ok(String::new()) };
                match command {
                    "list-workspaces" => {
                        let count = |number| session.windows.iter().filter(|window| window.1 == number).count();
                        let tabs = session.tabs.iter().map(
                            |(number, name)| json!({"workspace": number, "name": name, "window_count": count(*number)}),
                        );
                        json!({"workspaces": tabs.collect::<Vec<_>>()})
                    }
                    "list-windows" => {
                        let windows =
                            session.windows.iter().map(|(id, tab)| json!({"window_id": id, "workspace": tab}));
                        json!({"windows": windows.collect::<Vec<_>>()})
                    }
                    "start-agent" => {
                        let pane = uuid::Uuid::new_v4().to_string();
                        let tab = args[args.iter().position(|arg| *arg == "--workspace").unwrap() + 1];
                        session.windows.push((pane.clone(), tab.parse().unwrap()));
                        if self.loses_prompt {
                            bail!("{}", json!({"window_id": pane, "prompt_status": "not_sent", "reason": WAITS}));
                        }
                        json!({"window_id": pane, "prompt_status": "sent"})
                    }
                    // tuios guesses "working" from a screen that is still being drawn.
                    "get-agent-state" if self.never_begins => json!({"state": "working", "source": "detect"}),
                    "get-agent-state" => json!({"state": "working", "source": "report"}),
                    "close-window" => {
                        session.windows.retain(|window| window.0 != args[1]);
                        json!(null)
                    }
                    "session-info" => json!({"layout_mode": session.layout}),
                    _ => json!(null),
                }
            }
        };
        Ok(answer.to_string())
    }
}

#[derive(Parser)]
struct Line {
    #[command(flatten)]
    options: Options,
}

struct Desk {
    folder: tempfile::TempDir,
    store: Store,
    settings: Settings,
}

impl Desk {
    fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join("brief.md"), "Assignment").unwrap();
        let store = Store::new(folder.path().join("requests.jsonl"));
        let choices = Choices { workspace: Some("/work".to_owned()), ..Choices::default() };
        let desk = Self { folder, store, settings: Settings::resolve(choices).unwrap() };
        let mut add = Action::add("Review a PR with a very long name".to_owned());
        if let Action::Add { title, .. } = &mut add {
            *title = Some("Review a PR".to_owned());
        }
        desk.record(add);
        desk
    }

    fn record(&self, action: Action) {
        request::execute(action, &self.store, &self.settings.zone).unwrap();
    }

    fn with_owner(self, pane: &str) -> Self {
        let id = RequestId::new("R-001");
        self.record(Action::Assign { id, session: "requests".to_owned(), pane: PaneId::new(pane), parent: None });
        self
    }

    fn spin(&self, tuios: &FakeTuios, args: &[&str]) -> Result<()> {
        let brief = self.folder.path().join("brief.md").display().to_string();
        let id = if args.contains(&"--ask") { &["spin"][..] } else { &["spin", "R-001"] };
        let args = id.iter().chain(args).map(|arg| if *arg == "BRIEF" { &brief } else { *arg });
        let options = Line::try_parse_from(args)?.options;
        let template = self.folder.path().join("brief.md");
        let mut spin = Spin::new(&options, &self.settings, &self.store, tuios, &template)?;
        spin.patience = Duration::ZERO;
        spin.run()
    }

    fn request(&self) -> Request {
        self.store.read().unwrap().get(&RequestId::new("R-001")).unwrap().clone()
    }
}

fn full(name: &str) -> FakeTuios {
    let tabs: Vec<(u32, &str, usize)> = (1..10).map(|number| (number, "R-010 task", 1)).collect();
    FakeTuios::default().with(name, &tabs, "master-stack")
}

fn one(session: &str, tab: &str) -> Vec<(String, String)> {
    vec![(session.to_owned(), tab.to_owned())]
}

#[test]
fn a_new_request_opens_the_shared_session_and_registers_its_owner() {
    let (desk, tuios) = (Desk::new(), FakeTuios::default());
    desk.spin(&tuios, &[]).unwrap();
    assert!(tuios.called(&["new", "requests", "--detach", "--cwd", "/work"]).is_some());
    assert_eq!(tuios.started(), one("requests", "1"));
    let closed = tuios.called(&["close-window", "shell", "-s", "requests"]).unwrap();
    assert!(tuios.called(&["start-agent"]).unwrap() < closed, "closing the only pane would end the session");
    let request = desk.request();
    assert_eq!(request.session, "requests");
    assert_eq!(request.pane.unwrap().as_str(), tuios.sessions.borrow()["requests"].windows[0].0);
}

#[test]
fn a_tab_the_user_named_is_never_used() {
    let mut tabs = vec![(1, "notes", 0), (2, "R-010 busy", 1), (3, "", 1), (4, "Personal", 0), (5, "R-011 old", 0)];
    tabs.extend((6..10).map(|number| (number, "mine", 1)));
    let tuios = FakeTuios::default().with("requests", &tabs, "master-stack");
    Desk::new().spin(&tuios, &[]).unwrap();
    assert_eq!(tuios.started(), one("requests", "5"));
    assert!(tuios.called(&["set-workspace-name", "-s", "requests", "5", "R-001 Review a PR"]).is_some());
}

#[test]
fn an_unnamed_tab_is_better_than_a_used_one() {
    let mut tabs = vec![(1, "R-011 old", 0)];
    tabs.extend((2..7).map(|number| (number, "", 1)));
    let tuios = FakeTuios::default().with("requests", &tabs, "master-stack");
    Desk::new().spin(&tuios, &[]).unwrap();
    assert_eq!(tuios.started(), one("requests", "7"));
}

#[test]
fn only_the_shared_session_spills_into_another_one() {
    let tuios = full("requests");
    Desk::new().spin(&tuios, &[]).unwrap();
    assert_eq!(tuios.started(), one("requests-2", "1"));

    for args in [["--session", "atlas"], ["--big", "atlas"]] {
        let tuios = full("atlas");
        let error = Desk::new().spin(&tuios, &args).unwrap_err().to_string();
        assert!(error.contains("atlas"), "{error}");
        assert_eq!(tuios.started(), []);
        assert!(tuios.called(&["new"]).is_none());
    }
}

#[test]
fn a_large_request_gets_its_own_session() {
    let (desk, tuios) = (Desk::new(), FakeTuios::default());
    desk.spin(&tuios, &["--big", "Atlas rollout"]).unwrap();
    assert_eq!(tuios.started(), one("Atlas rollout", "1"));
    assert_eq!(desk.request().session, "Atlas rollout");
}

#[test]
fn a_missing_session_is_an_error() {
    let tuios = FakeTuios::default();
    let error = Desk::new().spin(&tuios, &["--session", "quary"]).unwrap_err().to_string();
    assert!(error.contains("'quary' does not exist"), "{error}");
    assert!(tuios.called(&["new"]).is_none());
}

#[test]
fn names_for_a_large_request_are_checked() {
    let long = "x".repeat(41);
    for name in ["bad/name", &long, "", "requests", "requests-3", "boss", "-h", "   "] {
        let tuios = FakeTuios::default();
        assert!(Desk::new().spin(&tuios, &[&format!("--big={name}")]).is_err(), "{name}");
        assert!(tuios.calls.borrow().is_empty());
    }
}

#[test]
fn the_first_shell_is_closed_even_when_the_agent_does_not_start() {
    let (desk, tuios) = (Desk::new(), FakeTuios { broken: HashSet::from(["start-agent"]), ..FakeTuios::default() });
    assert!(desk.spin(&tuios, &[]).is_err());
    assert!(tuios.called(&["close-window", "shell", "-s", "requests"]).is_some());
    assert_eq!(desk.request().pane, None);
}

#[test]
fn a_worker_starts_beside_its_task_boss() {
    let tuios = FakeTuios::default().with("requests", &[(3, "", 2)], "master-stack");
    let desk = Desk::new().with_owner("requests-3-1");
    desk.spin(&tuios, &["--worker", "checks", "--brief", "BRIEF"]).unwrap();
    assert_eq!(tuios.started(), one("requests", "3"));
    let focused = tuios.called(&["focus-window", "-s", "requests", "requests-3-1"]).unwrap();
    assert!(focused < tuios.called(&["run-command", "-s", "requests", "SwapWithMaster"]).unwrap());
    assert_eq!(desk.request().workers[0].name, "checks");
    let again = desk.spin(&tuios, &["--worker", "checks", "--brief", "BRIEF"]).unwrap_err().to_string();
    assert!(again.contains("already works"), "{again}");
}

#[test]
fn a_task_boss_on_the_left_stays_there() {
    let tuios = FakeTuios::default().with("requests", &[(3, "", 1)], "master-stack");
    Desk::new().with_owner("requests-3-0").spin(&tuios, &["--worker", "checks", "--brief", "BRIEF"]).unwrap();
    assert!(tuios.called(&["run-command"]).is_none());
}

#[test]
fn a_worker_is_registered_even_when_the_layout_cannot_be_fixed() {
    let tuios = FakeTuios { broken: HashSet::from(["run-command"]), ..FakeTuios::default() };
    let tuios = tuios.with("requests", &[(3, "", 2)], "master-stack");
    let desk = Desk::new().with_owner("requests-3-1");
    desk.spin(&tuios, &["--worker", "checks", "--brief", "BRIEF"]).unwrap();
    assert_eq!(desk.request().workers.len(), 1);
}

#[test]
fn a_request_with_an_owner_is_not_started_twice() {
    let (desk, tuios) = (Desk::new(), FakeTuios::default());
    desk.spin(&tuios, &[]).unwrap();
    assert!(desk.spin(&tuios, &[]).unwrap_err().to_string().contains("already has an owner"));
    assert_eq!(tuios.started().len(), 1);
}

#[test]
fn a_pane_that_missed_its_brief_still_gets_an_owner() {
    let tuios = FakeTuios { loses_prompt: true, ..FakeTuios::default() };
    let desk = Desk::new();
    let error = desk.spin(&tuios, &[]).unwrap_err().to_string();
    assert!(error.contains(&format!("may not have arrived. {WAITS} Look at the pane")), "{error}");
    assert!(desk.request().pane.is_some());
    assert!(desk.spin(&tuios, &[]).unwrap_err().to_string().contains("already has an owner"));
    assert_eq!(tuios.started().len(), 1);
}

#[test]
fn a_brief_counts_as_delivered_only_when_the_agent_reports_work() {
    for (never_begins, modules, delivered) in
        [(false, vec![Module::Agents], true), (true, vec![Module::Agents], false), (true, vec![Module::Boss], true)]
    {
        let (mut desk, tuios) = (Desk::new(), FakeTuios { never_begins, ..FakeTuios::default() });
        desk.settings.modules = modules;
        let result = desk.spin(&tuios, &[]);
        assert_eq!(result.is_ok(), delivered, "{never_begins}: {result:?}");
        assert!(desk.request().pane.is_some());
    }
}

#[test]
fn a_command_that_omt_does_not_know_is_not_asked_for_a_report() {
    let (mut desk, tuios) = (Desk::new(), FakeTuios { never_begins: true, ..FakeTuios::default() });
    desk.settings.modules = vec![Module::Agents];
    desk.settings.agent_command = "my-agent".to_owned();
    desk.spin(&tuios, &[]).unwrap();
}

#[test]
fn opencode_gets_its_brief_as_an_option() {
    for (agent, is_option) in [("opencode", true), ("cursor", false)] {
        let (desk, tuios) = (Desk::new(), FakeTuios::default());
        desk.spin(&tuios, &["--agent", agent]).unwrap();
        let calls = tuios.calls.borrow();
        let start = calls.iter().find(|call| call[0] == "start-agent").unwrap();
        let place = |word| start.iter().position(|arg| arg == word);
        assert!(start[place("--prompt").unwrap() + 1].contains("task boss for request R-001"), "{start:?}");
        assert_eq!(place("--").is_some_and(|end| end < place("--prompt").unwrap()), is_option, "{start:?}");
        assert_eq!(place("--no-wait").is_some(), is_option, "waiting would last until the work is done");
        assert!(place("--").is_none_or(|end| place("--json").unwrap() < end), "{start:?}");
    }
}

#[test]
fn one_command_registers_and_starts_a_request() {
    let (desk, tuios) = (Desk::new(), FakeTuios::default());
    desk.spin(&tuios, &["--ask", "Fix the login", "--title", "Login", "--requester", "Alex"]).unwrap();
    let ledger = desk.store.read().unwrap();
    let request = ledger.get(&RequestId::new("R-002")).unwrap();
    assert_eq!(
        (request.ask.as_str(), request.title.as_str(), request.requester.as_str()),
        ("Fix the login", "Login", "Alex")
    );
    assert!(request.pane.is_some());
    assert!(tuios.called(&["set-workspace-name", "-s", "requests", "1", "R-002 Login"]).is_some());
}

#[test]
fn a_new_request_that_could_not_start_says_how_to_go_on() {
    let (desk, tuios) = (Desk::new(), FakeTuios::default());
    let error = desk.spin(&tuios, &["--ask", "Fix the login", "--session", "missing"]).unwrap_err().to_string();
    assert!(error.contains("omt spin R-002"), "{error}");
    let lost = FakeTuios { loses_prompt: true, ..FakeTuios::default() };
    let error = desk.spin(&lost, &["--ask", "Fix the logout"]).unwrap_err().to_string();
    assert!(error.contains("may not have arrived") && !error.contains("omt spin"), "it has an owner: {error}");
    let count = || desk.store.read().unwrap().requests().count();
    let before = count();
    assert!(desk.spin(&tuios, &["--ask", "x", "--brief", "/missing"]).is_err());
    assert_eq!(count(), before, "a wrong option registers nothing");
}

#[test]
fn one_request_can_use_another_agent() {
    for (args, command, has_read_rule) in [
        (&[][..], "claude --model opus", true),
        (&["--agent", "claude"], "claude --model opus", true),
        (&["--agent", "codex"], "codex --approve-for-me", false),
        (&["--agent", "cursor"], "cursor-agent", false),
    ] {
        let (mut desk, tuios) = (Desk::new(), FakeTuios::default());
        desk.settings.agent_command = "claude --model opus".to_owned();
        desk.spin(&tuios, &[args, &["--brief", "BRIEF"]].concat()).unwrap();
        assert!(tuios.called(&["start-agent", "-s", "requests", command, "--name"]).is_some(), "{args:?}");
        let calls = tuios.calls.borrow();
        let start = calls.iter().find(|call| call[0] == "start-agent").unwrap();
        assert_eq!(start.last().unwrap().starts_with("--allowedTools=Read("), has_read_rule, "{start:?}");
        assert_eq!(start.last().unwrap().ends_with("/brief.md)"), has_read_rule, "{start:?}");
    }
}

#[test]
fn only_a_layout_that_is_known_and_wrong_gives_a_warning() {
    for (layout, warns) in [("master-stack", false), ("unknown", false), ("", false), ("bsp", true)] {
        let tuios = FakeTuios::default().with("requests", &[], layout);
        assert_eq!(tabs::layout_warning(&tuios, "requests").is_some(), warns, "{layout}");
    }
}
