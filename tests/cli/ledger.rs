use std::{collections::BTreeSet, fs, os::unix::fs::PermissionsExt, path::PathBuf, thread};

use serde_json::{Value, json as value};
use uuid::Uuid;

use crate::home::{Home, json, succeed, text};

struct Ledger {
    home: Home,
}

impl Ledger {
    fn new() -> Self {
        Self { home: Home::new() }
    }

    fn file(&self) -> PathBuf {
        self.home.path.join(".local/state/boss/requests.jsonl")
    }

    fn bytes(&self) -> Vec<u8> {
        fs::read(self.file()).unwrap()
    }

    fn ask(&self, args: &[&str]) -> std::process::Output {
        self.home.omt().arg("request").args(args).output().unwrap()
    }

    fn ok(&self, args: &[&str]) -> String {
        succeed(&self.ask(args))
    }

    fn refused(&self, args: &[&str]) {
        let before = self.bytes();
        assert!(!self.ask(args).status.success(), "{args:?}");
        assert_eq!(self.bytes(), before, "{args:?}");
    }

    fn show(&self, id: &str) -> Value {
        json(&self.ask(&["show", id, "--json"]))
    }

    fn ask_in_pane(&self, session: &str, pane: &str, args: &[&str]) -> std::process::Output {
        let mut command = self.home.omt();
        command.env("TUIOS_SESSION", session).env("TUIOS_PANE_ID", pane).arg("request").args(args).output().unwrap()
    }

    fn actions(&self, id: &str) -> Vec<String> {
        let request = self.show(id);
        let events = request["recent_events"].as_array().unwrap();
        events.iter().map(|event| event["action"].as_str().unwrap().to_owned()).collect()
    }
}

fn pane() -> String {
    Uuid::new_v4().to_string()
}

#[test]
fn ids_continue_after_the_highest_number_and_old_ids_still_work() {
    let ledger = Ledger::new();
    assert_eq!(ledger.ok(&["add", "First"]), "R-001");
    let first: Value = serde_json::from_slice(&ledger.bytes()).unwrap();
    let legacy = pane();
    let lines: Vec<String> = [legacy.as_str(), "R-208"]
        .into_iter()
        .map(|id| {
            let mut event = first.clone();
            event["id"] = value!(id);
            format!("{event}\n")
        })
        .collect();
    fs::write(ledger.file(), [ledger.bytes(), lines.concat().into_bytes()].concat()).unwrap();
    assert_eq!(ledger.ok(&["add", "Next"]), "R-209");
    assert_eq!(ledger.show(&legacy)["id"], value!(legacy));
}

#[test]
fn reading_an_empty_ledger_does_not_create_it() {
    let ledger = Ledger::new();
    assert_eq!(json(&ledger.ask(&["list", "--json"])), value!([]));
    assert!(!ledger.file().exists());
}

#[test]
fn a_result_is_reported_then_delivered_then_seen() {
    let ledger = Ledger::new();
    let id = ledger.ok(&["add", "Review intake", "--requester", "Alex", "--due", "2026-11-30"]);
    ledger.refused(&["update", &id, "--status", "done"]);
    let first = ledger.ok(&["report", &id, "--summary", "Found a mismatch", "--evidence", "run 1"]);
    ledger.refused(&["seen", &id]);
    ledger.ok(&["deliver", &id]);
    let delivered = ledger.show(&id);
    assert_eq!(delivered["status"], "done");
    assert_ne!(delivered["delivered_at"], "");
    assert_eq!(delivered["seen_at"], "");

    let second = ledger.ok(&["report", &id, "--summary", "Verified fix", "--evidence", "run 2"]);
    assert_eq!(ledger.show(&id)["status"], "open", "a new result opens the request again");
    ledger.ok(&["seen", &id, "--result", &first]);
    ledger.refused(&["seen", &id]);
    ledger.ok(&["deliver", &id, "--result", &second]);
    assert!(ledger.ok(&["list"]).contains("1 unreviewed"));
    ledger.ok(&["seen", &id]);
    let settled = ledger.bytes();
    ledger.ok(&["seen", &id]);
    ledger.ok(&["deliver", &id]);
    assert_eq!(ledger.bytes(), settled, "repeating a receipt writes nothing");
    assert_eq!(ledger.show(&id)["summary"], "Verified fix");
}

#[test]
fn reporting_the_same_result_again_returns_the_same_id() {
    let ledger = Ledger::new();
    let id = ledger.ok(&["add", "Review evidence"]);
    let report = ["report", &id, "--summary", "First", "--evidence", "run 1"];
    let ids: BTreeSet<String> = thread::scope(|scope| {
        let runs: Vec<_> = (0..8).map(|_| scope.spawn(|| ledger.ok(&report))).collect();
        runs.into_iter().map(|run| run.join().unwrap()).collect()
    });
    assert_eq!(ids.len(), 1);
    ledger.ok(&["deliver", &id]);
    ledger.ok(&["seen", &id]);
    let before = ledger.show(&id);

    assert_eq!(ledger.ok(&[&report[..], &["--summary-local", "확인"]].concat()), *ids.first().unwrap());
    let mut expected = before;
    expected["results"][0]["summary_ko"] = value!("확인");
    assert_eq!(ledger.show(&id), expected, "a translation is not a new result");
}

#[test]
fn titles_stay_out_of_the_history() {
    let ledger = Ledger::new();
    let id = ledger.ok(&["add", "Track release", "--next-action", "Run checks"]);
    ledger.ok(&["update", &id, "--title", "Release check", "--title-ko", "배포 확인"]);
    let request = ledger.show(&id);
    assert_eq!((&request["title"], &request["title_ko"]), (&value!("Release check"), &value!("배포 확인")));
    assert_eq!((&request["ask"], &request["next_action"]), (&value!("Track release"), &value!("Run checks")));
    ledger.ok(&["update", &id, "--title", "Done check", "--next-action", "Check receipt"]);
    assert_eq!(ledger.actions(&id), ["add", "update"]);
}

#[test]
fn a_snooze_ends_when_the_follow_up_changes_or_the_request_reopens() {
    let ledger = Ledger::new();
    let id = ledger.ok(&["add", "Schedule"]);
    let snoozed = || ledger.show(&id)["snoozed_until"].as_str().unwrap().to_owned();
    ledger.ok(&["update", &id, "--follow-up", "2026-12-01"]);
    assert_eq!(snoozed(), "");
    for end in [vec!["update", &id, "--follow-up", "2026-12-01"], vec!["reopen", &id]] {
        ledger.ok(&["snooze", &id, "--follow-up", "2026-12-02"]);
        ledger.ok(&["update", &id, "--next-action", "Review"]);
        assert_eq!(snoozed(), "2026-12-02");
        ledger.ok(&end);
        assert_eq!(snoozed(), "");
    }
}

#[test]
fn a_pane_is_asked_to_save_its_findings_once_per_seen_result() {
    let ledger = Ledger::new();
    let (id, owner) = (ledger.ok(&["add", "Review result"]), pane());
    ledger.ok(&["assign", &id, "--session", "work", "--pane", &owner]);
    let claim = || json(&ledger.ask(&["capture-prompt", "--session", "work", "--pane", &owner]));
    let finish = |summary| {
        let result = ledger.ok(&["report", &id, "--summary", summary, "--evidence", "log"]);
        assert_eq!(claim(), value!({}));
        ledger.ok(&["deliver", &id]);
        ledger.ok(&["seen", &id]);
        result
    };
    let first = finish("First");
    assert_eq!(claim(), value!({id.as_str(): first}));
    assert_eq!(claim(), value!({}));
    let outcome = ["capture", &id, "--result", &first, "--skipped", "No new findings"];
    assert!(!ledger.ask_in_pane("work", &pane(), &outcome).status.success(), "only the assigned pane can answer");
    succeed(&ledger.ask_in_pane("work", &owner, &outcome));
    assert_eq!(ledger.show(&id)["results"][0]["captures"][&owner]["status"], "skipped");
    let second = finish("Second");
    assert_eq!(claim(), value!({id.as_str(): second}));
}

#[test]
fn pane_states_are_kept_only_for_current_assignments() {
    let ledger = Ledger::new();
    let (first, peer) = (ledger.ok(&["add", "One"]), ledger.ok(&["add", "Two"]));
    let (shared, other) = (pane(), pane());
    let helper = |pane| ["worker", &peer, "--name", "helper", "--session", "trial", "--pane", pane, "--progress", "x"];
    ledger.ok(&["assign", &first, "--session", "trial", "--pane", &shared]);
    ledger.ok(&helper(&shared));
    let observe = |session| ledger.ok(&["observe", "--session", session, "--pane", &shared, "--state", "done"]);
    observe("trial");
    let before = ledger.bytes();
    observe("trial");
    observe("elsewhere");
    assert_eq!(ledger.bytes(), before);
    let found = json(&ledger.ask(&["lookup", "--session", "trial", "--pane", &shared, "--json"]));
    assert_eq!(found.as_array().unwrap().len(), 2);
    assert!(
        found.as_array().unwrap().iter().all(|r| r["telemetry"][&shared]["state"] == "done" && r["status"] == "open")
    );

    ledger.ok(&helper(&other));
    let peer = ledger.show(&peer);
    assert_eq!((peer["telemetry"].clone(), peer["workers"].as_array().unwrap().len()), (value!({}), 1));
    assert!(ledger.ask_in_pane("trial", &other, &["lookup"]).stdout.starts_with(b"R-002"));
}

#[test]
fn an_interrupted_write_is_dropped_and_other_damage_is_an_error() {
    let ledger = Ledger::new();
    let id = ledger.ok(&["add", "Keep this"]);
    let complete = ledger.bytes();
    fs::write(ledger.file(), [&complete[..], br#"{"action":"report","result":""#].concat()).unwrap();
    assert_eq!(json(&ledger.ask(&["list", "--json"])).as_array().unwrap().len(), 1);
    ledger.refused(&["update", &id, "--due", "2027-02-29"]);
    ledger.ok(&["update", &id, "--due", "2028-02-29"]);
    assert!(ledger.bytes().starts_with(&complete));
    assert_eq!(ledger.show(&id)["due"], "2028-02-29");
    let complete = ledger.bytes();
    ledger.ok(&["add", "Lost its newline"]);
    let written = ledger.bytes();
    fs::write(ledger.file(), &written[..written.len() - 1]).unwrap();
    ledger.ok(&["add", "After it"]);
    assert!(ledger.bytes().starts_with(&complete));
    assert_eq!(json(&ledger.ask(&["list", "--json"])).as_array().unwrap().len(), 2);
    fs::write(ledger.file(), [&ledger.bytes()[..], b"broken\n"].concat()).unwrap();
    ledger.refused(&["add", "Refuse to write after damage"]);
    let error = String::from_utf8(ledger.ask(&["list"]).stderr).unwrap();
    assert!(error.contains("line 4"), "{error}");
}

#[test]
fn parallel_writers_lose_nothing() {
    let ledger = Ledger::new();
    let id = ledger.ok(&["add", "Shared"]);
    thread::scope(|scope| {
        for number in 0..24 {
            let (ledger, id) = (&ledger, &id);
            scope.spawn(move || {
                let name = number.to_string();
                ledger.ok(&["add", "Another"]);
                ledger.ok(&["report", id, "--summary", &name, "--evidence", "log"]);
                ledger.ok(&["worker", id, "--name", &name, "--session", "", "--pane", "", "--progress", "ready"]);
            });
        }
    });
    let request = ledger.show(&id);
    assert_eq!(request["results"].as_array().unwrap().len(), 24);
    assert_eq!(request["workers"].as_array().unwrap().len(), 24);
    assert_eq!(request["recent_events"].as_array().unwrap().len(), 10);
    let all = json(&ledger.ask(&["list", "--json"]));
    let ids: BTreeSet<&str> = all.as_array().unwrap().iter().map(|request| request["id"].as_str().unwrap()).collect();
    assert_eq!((ids.len(), *ids.last().unwrap()), (25, "R-025"));
}

#[test]
fn step_keys_are_never_used_twice() {
    let ledger = Ledger::new();
    let id = ledger.ok(&["add", "Ship three tickets"]);
    assert_eq!(ledger.ok(&["step", &id, "add", "Review", "--owner", "reviewer"]), "s1");
    assert_eq!(ledger.ok(&["step", &id, "add", "Merge", "--state", "waiting"]), "s2");
    ledger.ok(&["step", &id, "set", "s1", "--state", "doing", "--text", "Review again"]);
    ledger.ok(&["step", &id, "rm", "s2"]);
    assert_eq!(ledger.ok(&["step", &id, "add", "Release"]), "s3");
    ledger.ok(&["step", &id, "done", "s3"]);
    let shown = ledger.ok(&["show", &id]);
    assert!(shown.contains("step s1 [doing] Review again · reviewer"), "{shown}");
    assert!(shown.contains("step s3 [done] Release") && !shown.contains("Merge"), "{shown}");
    for wrong in [
        &["step", &id, "add", "Bad", "--state", "blocked"][..],
        &["step", &id, "done", "s9"],
        &["step", &id, "rm", "s2"],
        &["step", &id, "set", "s1"],
        &["step", "R-999", "add", "Nowhere"],
    ] {
        ledger.refused(wrong);
    }
}

#[test]
fn the_ledger_is_private() {
    use std::os::unix::fs::PermissionsExt;
    let ledger = Ledger::new();
    ledger.ok(&["add", "Secret plan"]);
    let mode = |path: PathBuf| fs::metadata(path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(ledger.file()), 0o600);
    assert_eq!(mode(ledger.file().parent().unwrap().to_owned()), 0o700);
}

#[test]
fn a_cancelled_request_needs_nobody_and_can_be_reopened() {
    let home = Home::new();
    succeed(&home.run(&["request", "add", "Try a thing"]));
    succeed(&home.run(&["request", "report", "R-001", "--summary", "Half done", "--evidence", "log"]));
    succeed(&home.run(&["request", "cancel", "R-001", "--reason", "Not needed"]));
    assert_eq!(succeed(&home.run(&["digest"])), "Open requests: 0");
    let shown = json(&home.run(&["request", "show", "R-001", "--json"]));
    assert_eq!((&shown["status"], &shown["summary"]), (&"done".into(), &"Cancelled: Not needed".into()));
    assert!(!home.run(&["request", "cancel", "R-001"]).status.success());
    succeed(&home.run(&["request", "reopen", "R-001"]));
    assert!(succeed(&home.run(&["request", "list"])).contains("R-001 [open]"));
}

#[test]
fn a_ledger_that_others_could_read_is_made_private() {
    let ledger = Ledger::new();
    fs::create_dir_all(ledger.file().parent().unwrap()).unwrap();
    fs::write(ledger.file(), "").unwrap();
    fs::set_permissions(ledger.file(), fs::Permissions::from_mode(0o644)).unwrap();
    succeed(&ledger.home.run(&["request", "add", "Ask"]));
    assert_eq!(fs::metadata(ledger.file()).unwrap().permissions().mode() & 0o777, 0o600);
}

#[test]
fn a_file_that_is_not_a_ledger_is_left_alone() {
    for text in ["text\n", "text", "{\"theme\":\"dark\"}", "{draft}", "{\"action\":\"resize\",\"width\":800}"] {
        let ledger = Ledger::new();
        let notes = ledger.home.path.join("notes");
        fs::write(&notes, text).unwrap();
        fs::set_permissions(&notes, fs::Permissions::from_mode(0o644)).unwrap();
        let output = ledger.home.omt().args(["request", "add", "Ask"]).env("BOSS_LEDGER", &notes).output().unwrap();
        assert!(!output.status.success());
        assert_eq!(fs::metadata(&notes).unwrap().permissions().mode() & 0o777, 0o644);
        assert_eq!(fs::read_to_string(&notes).unwrap(), text);
    }
}

#[test]
fn a_request_can_be_added_with_its_owner() {
    let ledger = Ledger::new();
    let own = pane();
    for _ in 0..2 {
        ledger.ok(&["add", "Watch the release", "--session", "boss", "--pane", &own]);
    }
    let request = ledger.show("R-002");
    assert_eq!((request["session"].as_str(), request["pane"].as_str()), (Some("boss"), Some(own.as_str())));
    ledger.refused(&["add", "Half an owner", "--session", "boss"]);
}

#[test]
fn an_error_names_what_would_work() {
    let ledger = Ledger::new();
    ledger.ok(&["add", "Fix the login"]);
    let says = |args: &[&str], hint: &str| {
        let output = ledger.ask(args);
        assert!(!output.status.success() && text(&output).contains(hint), "{args:?}: {}", text(&output));
    };
    says(&["show", "R-009"], "Open requests: R-001");
    says(&["deliver", "R-001"], "omt request report R-001");
    says(&["step", "R-001", "done", "s4"], "Its steps: none");
    ledger.ok(&["report", "R-001", "--summary", "Fixed", "--evidence", "log"]);
    says(&["seen", "R-001"], "omt request deliver R-001");
}

#[test]
fn every_request_option_is_explained() {
    let ledger = Ledger::new();
    for command in ["add", "assign", "update", "cancel", "snooze", "report", "worker"] {
        let help = ledger.ok(&[command, "--help"]);
        let bare: Vec<&str> =
            help.lines().filter(|line| line.trim().starts_with("--") && line.ends_with('>')).collect();
        assert!(bare.is_empty(), "{command}: {bare:?}");
    }
}

#[test]
fn prime_gives_each_role_its_rules_and_its_request() {
    let ledger = Ledger::new();
    let prime = |role: &str, pane: &str| {
        let mut command = ledger.home.omt();
        command.env("TUIOS_SESSION", "work").env("TUIOS_PANE_ID", pane).args(["prime", role]).output().unwrap()
    };
    assert!(text(&prime("boss", "")).contains("omt install boss"));
    succeed(&ledger.home.run(&["install", "boss", "--agents", "claude"]));
    ledger.ok(&["add", "Fix the login"]);
    let (owner, helper) = (pane(), pane());
    ledger.ok(&["assign", "R-001", "--session", "work", "--pane", &owner]);
    ledger.ok(&["worker", "R-001", "--name", "checks", "--session", "work", "--pane", &helper, "--progress", "x"]);
    let before = ledger.bytes();
    let boss = succeed(&prime("boss", &owner));
    assert!(boss.contains("# Boss request flow") && boss.contains("Open requests: 1"), "{boss}");
    let task = succeed(&prime("R-001", &owner));
    assert!(
        task.contains("## Task boss") && !task.contains("## Worker") && task.contains("ask: Fix the login"),
        "{task}"
    );
    let worker = succeed(&prime("R-001", &helper));
    assert!(worker.contains("## Worker") && !worker.contains("## Task boss"), "{worker}");
    assert!(text(&prime("R-009", &owner)).contains("Open requests: R-001"));
    assert_eq!(ledger.bytes(), before, "prime only reads");
}
