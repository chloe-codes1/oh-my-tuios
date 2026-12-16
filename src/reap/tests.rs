use std::{cell::RefCell, process};

use anyhow::bail;
use serde_json::{Value, json};

use super::*;
use crate::{
    config::Choices,
    ledger::Change,
    request::{self, Action},
};

const HOUR: i64 = 3600;

struct FakeTuios {
    agents: Vec<Value>,
    windows: Vec<Value>,
    changes: RefCell<Vec<String>>,
}

impl Tuios for FakeTuios {
    fn run(&self, args: &[&str]) -> Result<String> {
        let answer = match args[0] {
            "list-agents" => json!({"agents": self.agents}),
            "list-windows" => json!({"windows": self.windows}),
            "list-sessions" => json!([{"name": "work"}]),
            "close-window" => {
                self.changes.borrow_mut().push(format!("close {}", args[3]));
                json!(null)
            }
            "new-window" => {
                self.changes.borrow_mut().push(format!("ask {}", args[5]));
                json!(null)
            }
            other => bail!("unexpected {other}"),
        };
        Ok(answer.to_string())
    }
}

struct Floor {
    folder: tempfile::TempDir,
    store: Store,
    settings: Settings,
    now: ZonedDateTime,
    tuios: FakeTuios,
}

#[derive(Clone, Copy, PartialEq)]
enum Progress {
    Open,
    Delivered,
    Seen,
    Asked,
    Saved,
}

impl Floor {
    fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let store = Store::new(folder.path().join("requests.jsonl"));
        let settings = Settings::resolve(Choices::default()).unwrap();
        let now = time::now(&settings.zone).unwrap();
        let tuios = FakeTuios { agents: Vec::new(), windows: Vec::new(), changes: RefCell::default() };
        Self { folder, store, settings, now, tuios }
    }

    fn record(&self, action: Action) -> Option<Change> {
        request::execute(action, &self.store, &self.settings.zone).unwrap().1
    }

    fn pane(&mut self, name: &str, hours: i64, extra: &Value) -> PaneId {
        let pane = PaneId::new(name);
        let at = (self.now.timestamp().as_second() - hours * HOUR) * 1_000_000_000;
        let mut window =
            json!({"window_id": name, "agent_state": "done", "pid": process::id(), "foreground_cmd": "codex"});
        window.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        self.tuios.windows.push(window);
        self.tuios.agents.push(json!({"session": "work", "window_id": name, "name": name, "state": "done",
                                      "harness_id": "codex", "agent_state_at": at}));
        pane
    }

    fn request(&self, pane: &PaneId, progress: Progress) {
        let add = Action::Add {
            ask: "Ask".to_owned(),
            title: None,
            title_local: None,
            requester: String::new(),
            due: String::new(),
            next_action: String::new(),
        };
        let Some(Change::Add { id, .. }) = self.record(add) else { panic!("no request") };
        let session = "work".to_owned();
        self.record(Action::Assign { id: id.clone(), session: session.clone(), pane: pane.clone(), parent: None });
        if progress == Progress::Open {
            return;
        }
        let (summary, evidence) = ("Done".to_owned(), "log".to_owned());
        self.record(Action::Report { id: id.clone(), summary, summary_local: None, evidence });
        self.record(Action::Deliver { id: id.clone(), result: None });
        if progress == Progress::Delivered {
            return;
        }
        self.record(Action::Seen { id: id.clone(), result: None });
        if progress == Progress::Seen {
            return;
        }
        let claim = self.record(Action::CapturePrompt { session, pane: pane.clone() });
        let Some(Change::CapturePrompt { targets, .. }) = claim else { panic!("no prompt") };
        if progress == Progress::Saved {
            let change = Change::Capture {
                id: id.clone(),
                pane: pane.clone(),
                result_id: targets[&id].clone(),
                status: CaptureStatus::Captured,
                note: "notes.md".to_owned(),
            };
            self.store.transact(&self.now, |_| Ok(Some(change))).unwrap();
        }
    }

    fn reap(&self, close: bool, keep: &[&str]) -> BTreeMap<String, Status> {
        self.reap_with(&Options { hours: MINIMUM_HOURS, close, request: None }, keep)
    }

    fn reap_with(&self, options: &Options, keep: &[&str]) -> BTreeMap<String, Status> {
        let reaper = Reaper {
            options,
            store: &self.store,
            tuios: &self.tuios,
            now: self.now.clone(),
            keep: Keep(keep.iter().map(|entry| (*entry).to_owned()).collect()),
            state: self.folder.path().to_owned(),
        };
        reaper.run().unwrap().into_iter().map(|record| (record.window.to_string(), record.status)).collect()
    }
}

fn crowded() -> Floor {
    let mut floor = Floor::new();
    for (name, hours, progress, extra) in [
        ("eligible", 13, Progress::Saved, json!({})),
        ("pending", 13, Progress::Asked, json!({})),
        ("uncaptured", 13, Progress::Seen, json!({})),
        ("exited", 13, Progress::Saved, json!({"foreground_cmd": "zsh"})),
        ("unseen", 13, Progress::Delivered, json!({})),
        ("recent", 11, Progress::Saved, json!({})),
        ("exactly", 12, Progress::Saved, json!({})),
        ("focused", 13, Progress::Saved, json!({"focused": true})),
    ] {
        let pane = floor.pane(name, hours, &extra);
        floor.request(&pane, progress);
    }
    let shared = floor.pane("shared", 13, &json!({}));
    floor.request(&shared, Progress::Seen);
    floor.request(&shared, Progress::Open);
    floor.pane("unlinked", 13, &json!({}));
    floor
}

#[test]
fn only_a_pane_with_every_result_seen_and_saved_is_closed() {
    let floor = crowded();
    let statuses = floor.reap(true, &[]);
    let expected = [
        ("eligible", Status::Closed),
        ("exited", Status::AgentExited),
        ("pending", Status::CapturePending),
        ("uncaptured", Status::CaptureRequested),
    ];
    assert_eq!(statuses, expected.into_iter().map(|(name, status)| (name.to_owned(), status)).collect());
    let mut changes = floor.tuios.changes.borrow().clone();
    changes.sort();
    assert_eq!(changes, ["ask capture-uncaptured", "close eligible"]);

    let log = fs::read_to_string(floor.folder.path().join("reap.log")).unwrap();
    let entries: Vec<Value> = log.lines().map(|line| serde_json::from_str(line).unwrap()).collect();
    let of_eligible: Vec<&Value> = entries.iter().filter(|entry| entry["window"] == "eligible").collect();
    assert_eq!(of_eligible[0]["status"], "closing", "the log must name the pane before it is closed");
    assert_eq!(of_eligible[0]["request_ids"], json!(["R-001"]));
    assert_eq!(of_eligible[1]["status"], "closed");
}

#[test]
fn a_report_changes_nothing() {
    let floor = crowded();
    assert_eq!(floor.reap(false, &[])["eligible"], Status::WouldClose);
    assert!(floor.tuios.changes.borrow().is_empty());
}

#[test]
fn kept_panes_are_left_alone() {
    assert!(!crowded().reap(true, &["elig"]).contains_key("eligible"));
}

#[test]
fn naming_a_request_skips_the_wait_and_explains_a_busy_pane() {
    let mut floor = Floor::new();
    let recent = floor.pane("recent", 1, &json!({}));
    let focused = floor.pane("focused", 1, &json!({"focused": true}));
    floor.request(&recent, Progress::Saved);
    floor.request(&focused, Progress::Saved);
    let options = |id: &str| Options { hours: MINIMUM_HOURS, close: true, request: Some(RequestId::new(id)) };
    assert_eq!(floor.reap_with(&options("R-001"), &[]), BTreeMap::from([("recent".to_owned(), Status::Closed)]));
    assert_eq!(floor.reap_with(&options("R-002"), &[]), BTreeMap::from([("focused".to_owned(), Status::PaneNotReady)]));
}

#[test]
fn an_exited_pane_waits_from_the_first_time_it_is_seen() {
    let keep = Keep(Vec::new());
    let window = |pid: u32| -> Window { serde_json::from_value(json!({"window_id": "a", "pid": pid})).unwrap() };
    let mut seen = FirstSeen::new();
    let rule = |now| Rule { now, hours: 12, keep: &keep };
    assert_eq!(rule(0).exited(&window(0), &mut seen), None);
    assert!(rule(13 * HOUR).exited(&window(0), &mut seen).is_some());
    assert_eq!(rule(13 * HOUR).exited(&window(process::id()), &mut seen), None);
    assert!(seen.is_empty());
}

#[test]
fn a_busy_agent_is_not_at_rest() {
    let keep = Keep(Vec::new());
    let rule = Rule { now: 100 * HOUR, hours: 12, keep: &keep };
    let agent = |field: &str, value: Value| -> Agent {
        let mut agent = json!({"window_id": "a", "state": "idle", "agent_state_at": 1});
        agent[field] = value;
        serde_json::from_value(agent).unwrap()
    };
    assert!(rule.at_rest(&agent("cwd", json!("/"))).is_some());
    for (field, value) in [
        ("state", json!("working")),
        ("finished_unread", json!(true)),
        ("needs_you", json!(true)),
        ("draft_held", json!(true)),
        ("queued", json!(1)),
        ("subagents", json!(2)),
        ("agent_state_at", json!(0)),
    ] {
        assert_eq!(rule.at_rest(&agent(field, value)), None, "{field}");
    }
}

/// Some agents are scripts, so tuios names the program that runs them.
#[test]
fn every_supported_agent_can_be_closed_but_not_a_shell_it_left_behind() {
    for (harness, program, status) in [
        ("claude-code", "claude", Status::Closed),
        ("opencode", "opencode", Status::Closed),
        ("copilot", "copilot", Status::Closed),
        ("pi", "node", Status::Closed),
        ("cursor-agent", "node", Status::Closed),
        ("cursor-agent", "zsh", Status::AgentExited),
        ("codex", "node", Status::AgentExited),
        ("unknown", "unknown", Status::AgentExited),
    ] {
        let mut floor = Floor::new();
        let pane = floor.pane("pane", 48, &json!({"foreground_cmd": program}));
        floor.tuios.agents[0]["harness_id"] = json!(harness);
        floor.request(&pane, Progress::Saved);
        assert_eq!(floor.reap(true, &[])["pane"], status, "{harness} as {program}");
    }
}
