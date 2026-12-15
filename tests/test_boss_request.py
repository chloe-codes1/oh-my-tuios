import json
import os
import subprocess
import tempfile
import unittest
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from uuid import uuid4

from support import BIN


CLI = BIN / "boss-request"


class LedgerTest(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.log = Path(self.temp.name) / "nested/requests.jsonl"
        self.env = dict(os.environ, BOSS_LEDGER=str(self.log))

    def invoke(self, *args, success=True, env=None):
        result = subprocess.run([CLI, *args], env=self.env if env is None else env,
                                text=True, capture_output=True)
        if success:
            self.assertEqual(result.returncode, 0, result.stderr)
        else:
            self.assertNotEqual(result.returncode, 0)
        return result.stdout.strip()

    def row(self, rid):
        return json.loads(self.invoke("show", rid, "--json"))

    def test_default_ledger_path_and_existing_ids(self):
        env = dict(self.env, HOME=self.temp.name)
        env.pop("BOSS_LEDGER")
        self.assertEqual(self.invoke("add", "First request", env=env), "R-001")
        path = Path(self.temp.name) / ".local/state/boss/requests.jsonl"
        original = json.loads(path.read_bytes())
        legacy = str(uuid4())
        with path.open("a") as stream:
            for rid in (legacy, "R-208"):
                stream.write(json.dumps(dict(original, id=rid)) + "\n")
        self.assertEqual(self.invoke("add", "New request", env=env), "R-209")
        self.assertEqual(json.loads(self.invoke("show", legacy, "--json", env=env))["id"], legacy)

    def test_titles_preserve_business_fields_and_filter_history(self):
        rid = self.invoke("add", "Track release", "--next-action", "Run checks")
        self.assertNotIn("title_ko", json.loads(self.log.read_bytes())["fields"])
        initial = self.row(rid)
        self.assertEqual(initial["title_ko"], "")
        self.invoke("update", rid, "--title", "Release check", "--title-ko", "배포 확인")
        row = self.row(rid)
        self.assertEqual((row["title_ko"], row["ask"], row["next_action"]),
                         ("배포 확인", "Track release", "Run checks"))
        self.assertEqual(row["title"], "Release check")
        self.assertEqual(row["recent_events"], initial["recent_events"])
        pane = str(uuid4())
        self.invoke("assign", rid, "--session", "build", "--pane", pane)
        self.invoke("observe", "--session", "build", "--pane", pane, "--state", "running")
        self.invoke("update", rid, "--title-ko", "배포 완료", "--next-action", "Check receipt")
        self.assertEqual([e["action"] for e in self.row(rid)["recent_events"]], ["add", "assign", "update"])
        other = self.invoke("add", "Verify delivery", "--title-ko", "전달 확인")
        self.assertEqual(self.row(other)["title_ko"], "전달 확인")

    def test_reports_are_idempotent_across_retries_and_deliveries(self):
        rid = self.invoke("add", "Review evidence")
        self.invoke("update", rid, "--status", "done", success=False)
        first = ("report", rid, "--summary", "First", "--evidence", "run 1")
        with ThreadPoolExecutor(max_workers=4) as pool:
            result_ids = list(pool.map(lambda _: self.invoke(*first), range(8)))
        self.assertEqual(len(set(result_ids)), 1)
        self.invoke("deliver", rid)
        self.invoke("seen", rid)
        second = self.invoke("report", rid, "--summary", "First", "--evidence", "run 2")
        snapshot = self.log.read_bytes()
        self.assertEqual(self.invoke(*first), result_ids[0])
        self.assertEqual(self.log.read_bytes(), snapshot)
        row = self.row(rid)
        self.assertEqual(row["status"], "open")
        self.assertEqual(row["delivered_at"], "")
        self.assertEqual([r["id"] for r in row["results"]], [result_ids[0], second])
        self.assertTrue(row["results"][0]["seen_at"])
        self.invoke("update", rid, "--status", "done", success=False)

    def test_korean_summary_can_be_added_without_creating_a_new_result(self):
        rid = self.invoke("add", "Verify schedule")
        args = ("report", rid, "--summary", "Seven verified", "--evidence", "schedule")
        result = self.invoke(*args)
        self.invoke("deliver", rid)
        self.invoke("seen", rid)
        before = self.row(rid)
        self.assertEqual(self.invoke(*args, "--summary-ko", "교대 7건 확인"), result)
        expected = before["results"][0] | {"summary_ko": "교대 7건 확인"}
        self.assertEqual(self.row(rid), before | {"results": [expected]})
        saved = self.log.read_bytes()
        self.invoke(*args, "--summary-ko", "교대 7건 확인")
        self.assertEqual(self.log.read_bytes(), saved)

    def test_capture_claim_is_once_per_pane_and_latest_acknowledged_result(self):
        rid = self.invoke("add", "Review result")
        pane = str(uuid4())
        self.invoke("assign", rid, "--session", "work", "--pane", pane)
        result = self.invoke("report", rid, "--summary", "First", "--evidence", "evidence")
        claim = ("capture-prompt", "--session", "work", "--pane", pane)
        outcome = ("capture", rid, "--result", result, "--skipped", "No new findings")
        self.assertEqual(json.loads(self.invoke(*claim)), {})
        self.invoke("deliver", rid)
        self.invoke("seen", rid)
        self.assertEqual(json.loads(self.invoke(*claim)), {rid: result})
        self.assertEqual(json.loads(self.invoke(*claim)), {})
        self.invoke(*outcome, env=dict(self.env, TUIOS_PANE_ID=str(uuid4()), TUIOS_SESSION="work"),
                    success=False)
        self.invoke(*outcome, env=dict(self.env, TUIOS_PANE_ID=pane, TUIOS_SESSION="work"))
        self.assertEqual(self.row(rid)["results"][0]["captures"][pane]["status"], "skipped")
        next_result = self.invoke("report", rid, "--summary", "Second", "--evidence", "evidence")
        self.invoke("deliver", rid)
        self.invoke("seen", rid)
        self.assertEqual(json.loads(self.invoke(*claim)), {rid: next_result})

    def test_snoozed_until_is_distinct_from_regular_followup(self):
        rid = self.invoke("add", "Schedule")
        self.invoke("update", rid, "--follow-up", "2026-12-01")
        self.assertEqual(self.row(rid)["snoozed_until"], "")
        self.invoke("snooze", rid, "--follow-up", "2026-12-02")
        self.assertEqual(self.row(rid)["snoozed_until"], "2026-12-02")
        self.invoke("update", rid, "--next-action", "Review")
        self.assertEqual(self.row(rid)["snoozed_until"], "2026-12-02")
        self.invoke("update", rid, "--follow-up", "2026-12-01")
        self.assertEqual(self.row(rid)["snoozed_until"], "")
        self.invoke("snooze", rid, "--follow-up", "2026-12-02")
        self.invoke("reopen", rid)
        self.assertEqual(self.row(rid)["snoozed_until"], "")

    def test_request_lifecycle_and_result_receipts(self):
        self.assertEqual(json.loads(self.invoke("list", "--json")), [])
        self.assertFalse(self.log.exists())
        rid = self.invoke("add", "Review intake", "--requester", "Alex",
                          "--due", "2026-11-30", "--next-action", "Inspect the job")
        self.invoke("update", rid, "--status", "waiting_on_me", "--actor", "Alex")
        self.invoke("snooze", rid, "--follow-up", "2026-12-01T09:00:00-08:00")
        pane = str(uuid4())
        self.invoke("assign", rid, "--session", "review", "--pane", pane, "--parent", "boss")
        self.invoke("worker", rid, "--name", "internal", "--session", "", "--pane", "", "--progress", "running")
        first = self.invoke("report", rid, "--summary", "Found a mismatch", "--evidence", "run 1")
        self.invoke("seen", rid, success=False)
        self.invoke("deliver", rid)
        delivered = self.row(rid)
        self.assertTrue(delivered["delivered_at"])
        self.assertEqual(delivered["status"], "done")
        self.assertEqual(delivered["seen_at"], "")
        self.invoke("reopen", rid)
        self.invoke("deliver", rid, "--result", first)
        self.assertEqual(self.row(rid)["status"], "open")
        second = self.invoke("report", rid, "--summary", "Verified fix", "--evidence", "run 2")
        self.invoke("seen", rid, "--result", first)
        self.invoke("seen", rid, success=False)
        row = self.row(rid)
        self.assertEqual(row["follow_up"], "")
        self.assertEqual(row["summary"], "Verified fix")
        self.assertEqual(row["delivered_at"], "")
        self.assertTrue(row["results"][0]["seen_at"])
        self.assertEqual(row["results"][1]["seen_at"], "")
        self.assertEqual(row["workers"][0]["progress"], "running")
        self.invoke("deliver", rid, "--result", second)
        snapshot = self.log.read_bytes()
        self.assertIn("1 unreviewed", self.invoke("list"))
        self.assertIn("Found a mismatch", self.invoke("show", rid))
        self.assertEqual(json.loads(self.invoke("list", "--json"))[0]["seen_at"], "")
        self.assertEqual(self.log.read_bytes(), snapshot)
        self.invoke("seen", rid)
        self.assertTrue(self.row(rid)["seen_at"])
        snapshot = self.log.read_bytes()
        self.invoke("seen", rid)
        self.invoke("deliver", rid)
        self.assertEqual(self.log.read_bytes(), snapshot)

    def test_observe_and_lookup_are_scoped_to_current_assignments(self):
        rid = self.invoke("add", "Test owner tracking")
        peer = self.invoke("add", "Test another owner")
        pane = str(uuid4())
        other = str(uuid4())
        self.invoke("assign", rid, "--session", "trial", "--pane", pane)
        self.invoke("worker", peer, "--name", "helper", "--session", "trial", "--pane", pane, "--progress", "working")
        env = dict(self.env, TUIOS_SESSION="trial", TUIOS_WINDOW_ID=pane, TUIOS_PANE_ID=other, TUIOS_AGENT_STATE="done",
                   TUIOS_SESSION_ID="trial")
        self.invoke("observe", env=env)
        snapshot = self.log.read_bytes()
        self.invoke("observe", env=env)
        self.invoke("observe", env=dict(env, TUIOS_SESSION_ID="other", TUIOS_AGENT_STATE="working"))
        self.invoke("observe", env=dict(env, TUIOS_SESSION="inherited"))
        self.assertEqual(json.loads(self.invoke("lookup", "--session", "other", "--json", env=env)), [])
        matched = json.loads(self.invoke("lookup", "--pane", pane, "--json", env=env))
        self.assertEqual({row["id"] for row in matched}, {rid, peer})
        for row in matched:
            self.assertEqual(row["status"], "open")
            self.assertEqual(row["summary"], "")
            self.assertEqual(row["telemetry"][pane]["state"], "done")
        self.assertEqual(self.log.read_bytes(), snapshot)
        self.invoke("worker", peer, "--name", "helper", "--session", "trial", "--pane", other, "--progress", "testing")
        self.assertEqual(self.row(peer)["telemetry"], {})
        self.assertEqual(len(self.row(peer)["workers"]), 1)
        self.assertEqual([r["id"] for r in json.loads(self.invoke("lookup", "--pane", pane, "--json", env=env))], [rid])

    def test_partial_tail_recovery_and_corrupt_committed_record(self):
        rid = self.invoke("add", "Keep this request")
        committed = self.log.read_bytes()
        with self.log.open("ab") as log:
            log.write(b'{"action":"report","result":"')
        self.assertEqual(len(json.loads(self.invoke("list", "--json"))), 1)
        self.invoke("update", rid, "--due", "2027-02-29", success=False)
        self.invoke("update", rid, "--due", "2028-02-29")
        self.assertTrue(self.log.read_bytes().startswith(committed))
        self.assertEqual(self.row(rid)["due"], "2028-02-29")
        with self.log.open("ab") as log:
            log.write(b'broken\n')
        damaged = self.log.read_bytes()
        self.invoke("add", "Refuse to overwrite corruption", success=False)
        self.assertEqual(self.log.read_bytes(), damaged)

    def test_parallel_requests_reports_and_worker_updates(self):
        with ThreadPoolExecutor(max_workers=10) as pool:
            ids = list(pool.map(lambda i: self.invoke("add", f"Ask {i}"), range(24)))
            self.assertEqual(len(set(ids)), 24)
            self.assertEqual(set(ids), {f"R-{i:03d}" for i in range(1, 25)})
            rid = ids[0]
            futures = []
            for i in range(24):
                futures.append(pool.submit(self.invoke, "report", rid, "--summary", f"Report {i}", "--evidence", str(i)))
                futures.append(pool.submit(self.invoke, "worker", rid, "--name", str(i), "--progress", "ready",
                                           "--session", "test", "--pane", ""))
                futures.append(pool.submit(self.invoke, "list", "--json"))
            for future in futures:
                future.result()
        row = self.row(rid)
        self.assertEqual({r["summary"] for r in row["results"]}, {f"Report {i}" for i in range(24)})
        events = [json.loads(line) for line in self.log.read_bytes().splitlines()]
        expected = [{"at": e["at"], "action": e["action"]} for e in events if e["id"] == rid]
        self.assertEqual(row["recent_events"], expected[-10:])
        self.assertEqual(len(row["workers"]), 24)
        self.assertEqual(len(self.log.read_bytes().splitlines()), 72)
        self.assertEqual(set(ids), {r["id"] for r in json.loads(self.invoke("list", "--json"))})


    def test_steps_add_set_done_rm_and_never_reuse_keys(self):
        rid = self.invoke("add", "Ship three tickets")
        self.assertEqual(self.invoke("step", rid, "add", "WOR-1 review", "--owner", "reviewer"), "s1")
        self.assertEqual(self.invoke("step", rid, "add", "WOR-2 merge", "--state", "waiting",
                                     "--note", "Alex: approve"), "s2")
        self.assertEqual(self.invoke("step", rid, "add", "WOR-3 deploy"), "s3")
        self.invoke("step", rid, "set", "s1", "--state", "doing", "--text", "WOR-1 re-review")
        self.invoke("step", rid, "done", "s3")
        self.invoke("step", rid, "rm", "s2")
        self.assertEqual(self.invoke("step", rid, "add", "WOR-4 release"), "s4")
        steps = self.row(rid)["steps"]
        self.assertEqual([(s["key"], s["text"], s["state"], s["owner"]) for s in steps],
                         [("s1", "WOR-1 re-review", "doing", "reviewer"), ("s3", "WOR-3 deploy", "done", ""),
                          ("s4", "WOR-4 release", "todo", "")])
        self.assertTrue(all(s["updated_at"] for s in steps))
        self.assertEqual([e["action"] for e in self.row(rid)["recent_events"]], ["add"])
        shown = self.invoke("show", rid)
        self.assertIn("step s1 [doing] WOR-1 re-review · reviewer", shown)
        self.assertNotIn("WOR-2", shown)

    def test_step_errors_leave_the_ledger_unchanged(self):
        rid = self.invoke("add", "Track stages")
        self.invoke("step", rid, "add", "First")
        snapshot = self.log.read_bytes()
        self.invoke("step", rid, "add", "Bad", "--state", "blocked", success=False)
        self.invoke("step", rid, "set", "s1", "--state", "later", success=False)
        self.invoke("step", rid, "done", "s9", success=False)
        self.invoke("step", rid, "rm", "s9", success=False)
        self.invoke("step", rid, "set", "s1", success=False)
        self.invoke("step", "R-999", "add", "Nowhere", success=False)
        self.assertEqual(self.log.read_bytes(), snapshot)


if __name__ == "__main__":
    unittest.main()
