from concurrent.futures import ThreadPoolExecutor
from datetime import datetime, timezone
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from zoneinfo import ZoneInfo

from support import BIN, CONFIG



OWNER = "01234567-0000-4111-8111-000000000001"
WORKER = "01234567-0000-4111-8111-000000000002"
MON = "2026-11-30T15:00"
FAKE_TUIOS = """#!/usr/bin/env python3
import json, os, sys
from pathlib import Path
args = sys.argv[1:]
if args == ["list-agents", "--all", "--all-sessions", "--json"]:
    if os.getenv("FAIL_LIST"):
        sys.exit("Listing unavailable")
    print(json.dumps({"agents": json.loads(os.getenv("LIVE", "[]"))}))
    sys.exit(0)
if args[:5] != ["send-agent-message", "-s", "fixture", "-w", "inbox"] or len(args) != 6:
    sys.exit("Unexpected tuios invocation")
if os.getenv("FAIL_SEND"):
    sys.exit("Mailbox unavailable")
with Path(os.environ["MAIL"]).open("a") as output:
    print(json.dumps(args[5]), file=output)
"""


class NotifyTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.base = Path(tmp.name)
        tool = self.base / "tuios"
        tool.write_text(FAKE_TUIOS)
        tool.chmod(0o700)
        self.env = {
            "HOME": str(self.base),
            "PATH": f"{self.base}:{os.environ['PATH']}",
            "MAIL": str(self.base / "mail"),
            "BOSS_LEDGER": str(self.base / "requests.jsonl"),
            "BOSS_NOTIFY_STATE": str(self.base / "notify.json"),
            "BOSS_CONFIG": str(CONFIG),
            "BOSS_SESSION": "fixture",
            "BOSS_PANE": "inbox",
        }

    def invoke(self, command, *args, env=None, success=True):
        result = subprocess.run([BIN / command, *args], env={**self.env, **(env or {})},
                                capture_output=True, text=True, timeout=20)
        if success:
            self.assertEqual(result.returncode, 0, result.stderr)
        else:
            self.assertNotEqual(result.returncode, 0)
        return result

    def notify(self, mode, now=MON, *args, **kwargs):
        return self.invoke("boss-notify", mode, "--now", now, *args, **kwargs)

    def request(self, *args):
        return self.invoke("boss-request", *args).stdout.strip()

    def assigned(self):
        rid = self.request("add", "Select a release window", "--next-action", "Confirm the release window")
        self.request("assign", rid, "--session", "task", "--pane", OWNER)
        return rid

    def rows(self):
        return json.loads(self.request("list", "--json"))

    def mail(self):
        path = Path(self.env["MAIL"])
        return [json.loads(line) for line in path.read_text().splitlines()] if path.exists() else []

    def event(self, state, message, pane=OWNER, session="task", **kwargs):
        env = {"TUIOS_SESSION_ID": session, "TUIOS_WINDOW_ID": pane, "TUIOS_AGENT_STATE": state,
               "TUIOS_AGENT_MESSAGE": message, **kwargs.pop("env", {})}
        return self.notify("observe", env=env, **kwargs)

    def test_long_decisions_fit_one_mail_and_stay_in_the_ledger(self):
        for index in range(2):
            rid = self.request("add", f"Review {index}")
            self.request("update", rid, "--status", "waiting_on_me", "--due", MON,
                         "--next-action", "Approval " + "\u2713" * 1800)
        self.notify("check")
        self.notify("check")
        self.assertEqual(len(self.mail()), 1)
        self.assertLess(len(self.mail()[0].encode("utf-8")), 8192)
        self.assertIn("boss-view digest", self.mail()[0])
        self.assertTrue(all(row["status"] == "waiting_on_me" for row in self.rows()))

    def test_every_day_catchup_concurrency_and_weekend(self):
        self.request("add", "Review the release")
        zone = ZoneInfo("America/Vancouver")
        before = datetime(2026, 11, 30, 8, 59, tzinfo=zone).astimezone(timezone.utc)
        at_nine = datetime(2026, 11, 30, 9, tzinfo=zone).astimezone(timezone.utc)
        self.notify("morning", before.isoformat())
        self.assertEqual(self.mail(), [])
        with ThreadPoolExecutor(max_workers=4) as pool:
            list(pool.map(lambda _: self.notify("morning", at_nine.isoformat()), range(4)))
        self.notify("morning", "2026-12-01T16:15")
        self.notify("morning", "2026-12-05T12:00")
        self.notify("morning", "2026-12-05T18:00")
        self.notify("morning", "2026-12-06T09:00")
        self.assertEqual(len(self.mail()), 4)
        self.assertIn("2026-12-05", self.mail()[2])
        self.assertIn("2026-12-06", self.mail()[3])
        self.assertIn("Open requests: 1", self.mail()[0])
        self.assertIn("2026-12-01", self.mail()[1])

    def test_failed_digest_is_retried_and_dry_run_has_no_receipt(self):
        preview = self.notify("morning", MON, "--dry-run")
        self.assertIn("Morning digest", preview.stdout)
        self.assertFalse(Path(self.env["BOSS_NOTIFY_STATE"]).exists())
        self.notify("morning", env={"FAIL_SEND": "1"}, success=False)
        self.assertEqual(self.mail(), [])
        self.notify("tick")
        self.notify("tick")
        self.assertEqual(len(self.mail()), 1)

    def test_only_owner_hook_state_persists_and_messages_never_trigger_alerts(self):
        rid = self.assigned()
        self.request("worker", rid, "--name", "builder", "--session", "task", "--pane", WORKER,
                     "--progress", "Building")
        self.event("needs_input", "URGENT DECISION: wrong source", WORKER)
        self.event("needs_input", "URGENT: wrong session", session="other")
        self.assertFalse(self.rows()[0]["telemetry"])
        self.event("needs_input", "URGENT DECISION: forward this text")
        self.event("done", "URGENT: state alone")
        self.notify("check")
        self.assertEqual(self.mail(), [])
        self.assertEqual(self.rows()[0]["telemetry"][OWNER]["state"], "done")
        self.assertNotIn("forward this text", Path(self.env["BOSS_NOTIFY_STATE"]).read_text())

    def test_tick_updates_only_registered_open_owners_without_duplicate_events(self):
        rid = self.assigned()
        other = self.request("add", "Closed request")
        self.request("assign", other, "--session", "other", "--pane", WORKER)
        self.request("report", other, "--summary", "Finished", "--evidence", "proof")
        self.request("deliver", other)
        live = [{"session": "task", "window_id": OWNER, "state": "needs_input", "message": "untrusted"},
                {"session": "other", "window_id": WORKER, "state": "done"}]
        env = {"LIVE": json.dumps(live)}
        self.notify("tick", "2026-11-30T08:00", env=env)
        snapshot = Path(self.env["BOSS_LEDGER"]).read_text()
        self.notify("tick", "2026-11-30T08:05", env=env)
        self.assertEqual(Path(self.env["BOSS_LEDGER"]).read_text(), snapshot)
        self.assertNotIn("untrusted", snapshot)
        rows = {row["id"]: row for row in self.rows()}
        self.assertEqual(rows[rid]["telemetry"][OWNER]["state"], "needs_input")
        self.assertFalse(rows[other]["telemetry"])
        self.assertEqual(self.mail(), [])

    def test_new_results_wait_for_boss_rest_batch_once_and_leave_receipts_open(self):
        first = self.assigned()
        second = self.request("add", "Other request")
        for rid in (first, second):
            self.request("report", rid, "--summary", f"Ready {rid}", "--evidence", f"proof-{rid}")
        def tick(state, **kwargs):
            env = {"LIVE": json.dumps([{"session": "fixture", "window_id": "inbox", "state": state}]),
                   **kwargs.pop("env", {})}
            return self.notify("tick", "2026-11-30T08:00", env=env, **kwargs)
        self.notify("tick", "2026-11-30T08:00")
        tick("working")
        tick("needs_input")
        self.assertFalse(self.mail())
        tick("idle", env={"FAIL_SEND": "1"}, success=False)
        tick("idle")
        tick("done")
        self.assertEqual(len(self.mail()), 1)
        self.assertTrue(all(f"Ready {rid}" in self.mail()[0] for rid in (first, second)))
        self.assertTrue(all(not row["delivered_at"] and not row["seen_at"] for row in self.rows()))
        self.request("deliver", second)
        self.request("report", first, "--summary", "Revision", "--evidence", "new-proof")
        tick("done")
        self.assertEqual(len(self.mail()), 2)
        self.assertIn("Revision", self.mail()[1])
        self.assertNotIn("Ready ", self.mail()[1])
        self.notify("morning")
        self.assertIn("Revision", self.mail()[2])

    def test_boss_owned_and_future_follow_up_after_deadline(self):
        rid = self.request("add", "Decision with no pane", "--next-action", "Confirm Friday window")
        self.request("update", rid, "--status", "waiting_on_me", "--due", "2026-11-28", "--follow-up", "2026-12-01T11:00")
        self.notify("check")
        self.assertFalse(self.mail())
        self.notify("check", "2026-12-01T11:00")
        self.notify("check", "2026-12-01T11:05")
        self.assertEqual(len(self.mail()), 1)
        self.assertIn("Confirm Friday window", self.mail()[0])

    def test_snooze_and_next_day_boundary(self):
        rid = self.assigned()
        self.request("update", rid, "--status", "waiting_on_me", "--due", "2026-12-05T09:00")
        self.notify("check", "2026-12-04T15:00")
        self.assertEqual(self.mail(), [])
        self.request("update", rid, "--due", "2026-12-07T08:55", "--follow-up", "2026-12-04T16:00")
        self.notify("check", "2026-12-04T15:59")
        self.assertEqual(self.mail(), [])
        self.notify("check", "2026-12-04T16:00")
        self.notify("check", "2026-12-04T16:05")
        self.assertEqual(len(self.mail()), 1)
        self.assertIn("Confirm the release window", self.mail()[0])

    def test_decision_due_before_digest_retries_once_and_respects_close(self):
        rid = self.assigned()
        self.request("update", rid, "--status", "waiting_on_me", "--due", "2026-12-01T08:59")
        self.notify("check", env={"FAIL_SEND": "1"}, success=False)
        self.notify("check")
        self.notify("check")
        self.assertEqual(len(self.mail()), 1)
        self.assertIn("Urgent decision", self.mail()[0])
        self.request("report", rid, "--summary", "Decision made", "--evidence", "receipt")
        self.request("deliver", rid)
        self.event("needs_input", "URGENT DECISION: Old request")
        self.notify("check")
        self.assertEqual(len(self.mail()), 1)

    def test_informational_follow_up_and_result_stay_in_digest(self):
        rid = self.assigned()
        self.request("update", rid, "--status", "waiting_external", "--follow-up", "2026-11-30")
        self.request("report", rid, "--summary", "Release ready", "--evidence", "local evidence")
        before = self.rows()
        self.notify("check")
        self.assertEqual(self.mail(), [])
        self.notify("morning")
        self.assertIn("Release ready", self.mail()[0])
        self.assertEqual(self.rows(), before)

    def test_timed_followup_waits_for_boss_retries_and_deduplicates_each_scheduled_time(self):
        rid = self.assigned()
        self.request("update", rid, "--status", "waiting_external", "--follow-up", "2026-11-30T15:00",
                     "--actor", "support", "--next-action", "Check for a reply")
        self.notify("morning", "2026-11-30T09:00")

        def tick(at, state, **kwargs):
            env = {"LIVE": json.dumps([{"session": "fixture", "window_id": "inbox", "state": state}]),
                   **kwargs.pop("env", {})}
            return self.notify("tick", at, env=env, **kwargs)

        tick("2026-11-30T14:55", "idle")
        tick("2026-11-30T15:00", "working")
        tick("2026-11-30T15:05", "needs_input")
        self.assertEqual(len(self.mail()), 1)
        tick("2026-11-30T15:10", "idle", env={"FAIL_SEND": "1"}, success=False)
        tick("2026-11-30T15:15", "done")
        tick("2026-11-30T15:20", "idle")
        self.assertEqual(len(self.mail()), 2)
        self.assertIn("Scheduled follow-ups for the boss", self.mail()[1])
        self.assertIn("Check for a reply | Owner: support", self.mail()[1])
        self.assertNotIn("decision", self.mail()[1].lower())
        self.request("update", rid, "--follow-up", "2026-11-30T16:00")
        tick("2026-11-30T15:55", "idle")
        tick("2026-11-30T16:00", "idle")
        self.assertEqual(len(self.mail()), 3)
        self.request("update", rid, "--follow-up", "2026-11-30T15:00")
        tick("2026-11-30T16:10", "idle")
        self.assertEqual(len(self.mail()), 3)
        self.assertEqual(self.rows()[0]["status"], "waiting_external")


if __name__ == "__main__":
    unittest.main()
