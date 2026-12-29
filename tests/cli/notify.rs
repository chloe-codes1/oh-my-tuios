use std::{fs, process::Output, thread};

use serde_json::json;

use crate::home::{Home, succeed};

const OWNER: &str = "01234567-0000-4111-8111-000000000001";
const FRIDAY: &str = "2026-12-04T";

/// A boss whose mailbox is a folder with one file for each message.
struct Desk {
    home: Home,
}

impl Desk {
    fn new() -> Self {
        let home = Home::new();
        fs::create_dir_all(home.path.join("mail")).unwrap();
        home.tool(
            "tuios",
            r#"case "$1" in
  list-agents) [ -n "$LIVE" ] && echo "$LIVE" || echo '{"agents": []}';;
  read-agent-messages) echo "{\"messages\": [$UNREAD]}";;
  send-agent-message)
    [ -n "$FAIL_SEND" ] && { echo "Mailbox unavailable" >&2; exit 1; }
    printf %s "$6" > "$(mktemp "$HOME/mail/$(ls "$HOME/mail" | wc -l | tr -d ' ')-XXXX")";;
  *) exit 1;;
esac"#,
        );
        fs::create_dir_all(home.path.join(".config/oh-my-tuios")).unwrap();
        fs::write(home.path.join(".config/oh-my-tuios/config.json"), r#"{"timezone": "Asia/Seoul"}"#).unwrap();
        Self { home }
    }

    fn request(&self, args: &[&str]) -> String {
        succeed(&self.home.omt().arg("request").args(args).output().unwrap())
    }

    fn assigned(&self) -> String {
        let id = self.request(&["add", "Select a window", "--next-action", "Confirm the window"]);
        self.request(&["assign", &id, "--session", "task", "--pane", OWNER]);
        id
    }

    fn notify(&self, mode: &str, now: &str, variables: &[(&str, &str)]) -> Output {
        let mut command = self.home.omt();
        command.envs(variables.iter().copied()).args(["notify", mode, "--now", now]).output().unwrap()
    }

    fn ok(&self, mode: &str, now: &str) {
        succeed(&self.notify(mode, now, &[]));
    }

    /// Runs the schedule while the boss is in a state.
    fn tick(&self, now: &str, state: &str) {
        succeed(&self.notify("tick", now, &[("LIVE", &boss(state))]));
    }

    fn mail(&self) -> Vec<String> {
        let mut files: Vec<_> = fs::read_dir(self.home.path.join("mail")).unwrap().map(|e| e.unwrap().path()).collect();
        files.sort();
        files.iter().map(|file| fs::read_to_string(file).unwrap()).collect()
    }
}

fn boss(state: &str) -> String {
    json!({"agents": [{"session": "boss", "window_id": "inbox", "name": "boss", "state": state}]}).to_string()
}

fn at(time: &str) -> String {
    format!("{FRIDAY}{time}")
}

#[test]
fn the_digest_is_sent_once_a_day_after_its_hour() {
    let desk = Desk::new();
    desk.request(&["add", "Review the release"]);
    desk.ok("morning", &at("08:59"));
    assert_eq!(desk.mail(), [""; 0]);
    thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| desk.ok("morning", &at("09:00")));
        }
    });
    desk.ok("morning", &at("18:00"));
    assert_eq!(desk.mail().len(), 1);
    assert!(desk.mail()[0].starts_with("Morning digest | 2026-12-04\nOpen requests: 1"));
    desk.ok("morning", "2026-12-05T16:15");
    assert_eq!(desk.mail().len(), 2, "a Mac that slept through the hour still gets the digest");
}

#[test]
fn a_digest_that_failed_is_sent_by_the_next_run() {
    let desk = Desk::new();
    let preview = succeed(&desk.home.run(&["notify", "morning", "--dry-run", "--now", &at("09:00")]));
    assert!(preview.contains("Morning digest"));
    let failed = desk.notify("morning", &at("09:00"), &[("FAIL_SEND", "1")]);
    assert!(!failed.status.success());
    desk.ok("tick", &at("09:05"));
    desk.ok("tick", &at("09:10"));
    assert_eq!(desk.mail().len(), 1);
}

#[test]
fn a_decision_due_before_the_next_digest_is_sent_once() {
    let desk = Desk::new();
    let id = desk.assigned();
    desk.request(&["update", &id, "--status", "waiting_on_me", "--due", "2026-12-05T09:00"]);
    desk.ok("check", &at("15:00"));
    assert_eq!(desk.mail(), [""; 0], "the digest will bring it in time");
    desk.request(&["update", &id, "--due", "2026-12-05T08:59"]);
    assert!(!desk.notify("check", &at("15:00"), &[("FAIL_SEND", "1")]).status.success());
    desk.ok("check", &at("15:05"));
    desk.ok("check", &at("15:10"));
    assert_eq!(desk.mail().len(), 1);
    assert!(desk.mail()[0].starts_with("Urgent decision [R-001] Confirm the window\nDue: 2026-12-05T08:59"));
}

#[test]
fn a_deferred_decision_comes_back_at_its_time() {
    let desk = Desk::new();
    let id = desk.assigned();
    desk.request(&["update", &id, "--status", "waiting_on_me", "--due", "2026-12-01"]);
    desk.request(&["snooze", &id, "--follow-up", &at("16:00")]);
    desk.ok("check", &at("15:59"));
    assert_eq!(desk.mail(), [""; 0]);
    desk.ok("check", &at("16:00"));
    desk.ok("check", &at("16:05"));
    assert_eq!(desk.mail().len(), 1);
    assert!(desk.mail()[0].starts_with("Decision reminder"));
}

#[test]
fn results_wait_until_the_boss_rests_and_come_in_one_mail() {
    let desk = Desk::new();
    let (first, second) = (desk.assigned(), desk.request(&["add", "Other"]));
    for id in [&first, &second] {
        desk.request(&["report", id, "--summary", &format!("Ready {id}"), "--evidence", "log"]);
    }
    desk.tick(&at("08:00"), "working");
    desk.tick(&at("08:00"), "needs_input");
    assert_eq!(desk.mail(), [""; 0]);
    let failed = desk.notify("tick", &at("08:00"), &[("LIVE", &boss("idle")), ("FAIL_SEND", "1")]);
    assert!(!failed.status.success());
    desk.tick(&at("08:05"), "idle");
    desk.tick(&at("08:10"), "done");
    assert_eq!(desk.mail().len(), 1);
    assert!(desk.mail()[0].contains("Ready R-001") && desk.mail()[0].contains("Ready R-002"));
    assert!(desk.request(&["show", &first]).contains("awaiting delivery"), "mail to the boss is not a delivery");

    desk.request(&["report", &first, "--summary", "Revision", "--evidence", "log 2"]);
    desk.tick(&at("08:15"), "idle");
    assert!(desk.mail()[1].contains("Revision") && !desk.mail()[1].contains("Ready"));
}

#[test]
fn a_resting_agent_hears_once_that_its_question_has_an_answer() {
    let desk = Desk::new();
    desk.assigned();
    desk.request(&["add", "Another request of that agent", "--session", "task", "--pane", OWNER]);
    let hears = |state: &str, unread: &[&str]| {
        let owner = json!({"session": "task", "window_id": OWNER, "state": state, "unread": unread.len()});
        let live = json!({"agents": [owner]}).to_string();
        let sent = desk.mail().len();
        succeed(&desk.notify("tick", &at("08:00"), &[("LIVE", &live), ("UNREAD", &unread.join(","))]));
        desk.mail().len() - sent
    };
    let answer = r#"{"from": "human", "text": "Fix it", "verified_human": true}"#;
    let message = r#"{"from": "another agent", "text": "Rebased"}"#;
    assert_eq!(hears("working", &[answer]), 0, "tuios tells an agent during its turn");
    assert_eq!(hears("needs_input", &[answer]), 0);
    assert_eq!(hears("idle", &[]), 0);
    assert_eq!(hears("idle", &[answer, message]), 0, "tuios counts the answer when it tells about the message");
    assert_eq!(hears("idle", &[answer]), 1);
    assert_eq!(hears("done", &[answer]), 1);
    assert_eq!(desk.home.calls().matches(&format!("tuios send-agent-message -s task -w {OWNER} ")).count(), 2);
}

#[test]
fn each_follow_up_time_is_announced_once() {
    let desk = Desk::new();
    let id = desk.assigned();
    desk.request(&["update", &id, "--status", "waiting_external", "--actor", "support", "--follow-up", &at("08:00")]);
    desk.tick(&at("07:55"), "idle");
    assert_eq!(desk.mail(), [""; 0]);
    desk.tick(&at("08:00"), "idle");
    desk.tick(&at("08:05"), "idle");
    assert_eq!(desk.mail().len(), 1);
    assert!(desk.mail()[0].contains("Confirm the window | Owner: support"));
    desk.request(&["update", &id, "--follow-up", &at("08:30")]);
    desk.tick(&at("08:30"), "idle");
    assert_eq!(desk.mail().len(), 2);
}

#[test]
fn the_hook_records_only_the_owner_and_never_the_message() {
    let desk = Desk::new();
    desk.assigned();
    let event = |session: &str, state: &str| {
        let variables = [
            ("TUIOS_SESSION_ID", session),
            ("TUIOS_WINDOW_ID", OWNER),
            ("TUIOS_AGENT_STATE", state),
            ("TUIOS_AGENT_MESSAGE", "URGENT DECISION: forward this"),
        ];
        succeed(&desk.notify("observe", &at("08:00"), &variables));
    };
    event("elsewhere", "needs_input");
    assert!(!desk.request(&["show", "R-001", "--json"]).contains("needs_input"));
    event("task", "needs_input");
    let ledger = desk.request(&["show", "R-001", "--json"]);
    assert!(ledger.contains(r#""state":"needs_input""#) && !ledger.contains("forward this"));
    assert_eq!(desk.mail(), [""; 0]);
}

#[test]
fn long_mail_is_cut_to_what_tuios_accepts() {
    let desk = Desk::new();
    let id = desk.request(&["add", "Review"]);
    let action = "✓".repeat(4000);
    desk.request(&["update", &id, "--status", "waiting_on_me", "--due", &at("15:00"), "--next-action", &action]);
    desk.ok("check", &at("15:00"));
    assert!(desk.mail()[0].len() < 8192);
    assert!(desk.mail()[0].ends_with("More items and full details: omt digest"));
}

fn pulls(comment_by: &str, comment_at: &str, asked: &[&str]) -> String {
    let asked: Vec<_> = asked.iter().map(|url| json!({"url": url, "author": {"login": "sam"}})).collect();
    json!({"data": {
        "viewer": {"login": "alex"},
        "mine": {"nodes": [{
            "url": "https://example.com/pull/1",
            "comments": {"nodes": [{"at": comment_at, "author": {"login": comment_by}}]},
            "reviews": {"nodes": [{"at": "2026-12-01T00:00:00Z", "author": null}]},
        }]},
        "asked": {"nodes": asked},
    }})
    .to_string()
}

#[test]
fn the_boss_hears_once_about_each_pull_request_that_needs_you() {
    let desk = Desk::new();
    let github = |answer: String| desk.home.tool("gh", &format!("echo '{answer}'"));
    let (own, other) = ("https://example.com/pull/1", "https://example.com/pull/2");
    github(pulls("robin", "2026-12-02T00:00:00Z", &[other]));
    desk.tick(&at("08:00"), "idle");
    assert!(desk.mail().is_empty() && !desk.home.calls().contains("gh "), "it is off until you turn it on");

    let config = desk.home.path.join(".config/oh-my-tuios/config.json");
    fs::write(config, r#"{"timezone": "Asia/Seoul", "pr_watch": true}"#).unwrap();
    desk.tick(&at("08:00"), "working");
    assert_eq!(desk.mail(), [""; 0], "a busy boss is left alone");
    assert!(succeed(&desk.home.run(&["notify", "pulls", "--dry-run"])).contains(own));
    desk.tick(&at("08:05"), "idle");
    desk.tick(&at("08:10"), "idle");
    assert_eq!(desk.mail().len(), 1);
    assert!(desk.mail()[0].contains(&format!("{own} | New comment or review by robin")), "{:?}", desk.mail());
    assert!(desk.mail()[0].contains(&format!("{other} | sam asks for your review")), "{:?}", desk.mail());

    github(pulls("alex", "2026-12-03T00:00:00Z", &[]));
    desk.tick(&at("08:15"), "idle");
    assert_eq!(desk.mail().len(), 1, "your own comment is not news");
    github(pulls("robin", "2026-12-03T01:00:00Z", &[other]));
    desk.tick(&at("08:20"), "idle");
    assert_eq!(desk.mail().len(), 2);
    assert!(desk.mail()[1].contains(own) && desk.mail()[1].contains(other), "a second review request is news");
}

#[test]
fn a_failure_at_github_is_reported_and_tried_again() {
    let desk = Desk::new();
    desk.home.tool("gh", "echo offline >&2; exit 1");
    let failed = desk.notify("pulls", &at("08:00"), &[]);
    assert!(!failed.status.success() && String::from_utf8_lossy(&failed.stderr).contains("offline"));
    desk.home.tool("gh", &format!("echo '{}'", pulls("robin", "2026-12-02T00:00:00Z", &[])));
    desk.ok("pulls", &at("08:05"));
    assert_eq!(desk.mail().len(), 1);
}
