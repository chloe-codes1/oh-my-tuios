import json
import os
import runpy
import subprocess
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

from support import BIN


class ReaperTests(unittest.TestCase):
    def test_reaper_closes_only_acknowledged_panes_after_twelve_hours(self):
        module = runpy.run_path(str(BIN / "tuios-reap"))
        scope = module["reap"].__globals__
        now = 1_000_000
        acknowledged = {"id": "R-001", "status": "done", "results": [{"seen_at": "today"}]}
        requests = {
            "eligible": [dict(acknowledged, results=[{"seen_at": "today", "captures": {
                "eligible": {"status": "captured", "note": "/tmp/memory.md"}}}])],
            "pending": [dict(acknowledged, results=[{"seen_at": "today", "captures": {
                "pending": {"status": "pending"}}}])],
            "uncaptured": [acknowledged],
            "exited": [dict(acknowledged, results=[{"seen_at": "today", "captures": {
                "exited": {"status": "skipped", "note": "Nothing new"}}}])],
            "unseen": [dict(acknowledged, results=[{"seen_at": "today"}, {"seen_at": ""}])],
            "open": [acknowledged, dict(acknowledged, id="R-002", status="open")],
            "unlinked": [],
            "recent": [acknowledged],
            "exactly": [acknowledged],
            "focused": [acknowledged],
        }
        ages = {"recent": 11, "exactly": 12}
        agents = [
            {"session": "work", "window_id": pane, "name": pane, "state": "done", "harness_id": "codex",
             "agent_state_at": (now - ages.get(pane, 13) * 3600) * 10**9}
            for pane in requests
        ]
        windows = [{"window_id": pane, "agent_state": "done", "focused": pane == "focused",
                    "pid": os.getpid(), "foreground_cmd": "zsh" if pane == "exited" else "codex"}
                   for pane in requests]

        def tuios_data(command, *args):
            return {"list-sessions": [{"name": "work"}], "list-windows": windows,
                    "list-agents": agents}[command]

        with tempfile.TemporaryDirectory() as temp:
            log = Path(temp) / "reap.log"
            closed = []
            prompted = []

            def command(args, **kwargs):
                if args[1] == "lookup":
                    return subprocess.CompletedProcess(args, 0, json.dumps(requests[args[5]]), "")
                entries = [json.loads(line) for line in log.read_text().splitlines()]
                self.assertEqual(entries[-1]["status"], "closing")
                self.assertEqual(entries[-1]["request_ids"], ["R-001"])
                closed.append(args[-1])
                return subprocess.CompletedProcess(args, 0, "", "")

            with patch.dict(scope, {"tuios_json": tuios_data, "load_keep": lambda: set(),
                                   "LOG_PATH": log, "SEEN_PATH": Path(temp) / "seen.json",
                                   "launch_capture": lambda session, pane, hours: prompted.append(pane)}), \
                 patch("time.time", return_value=now), patch("subprocess.run", side_effect=command), \
                 patch("builtins.print"):
                module["reap"](SimpleNamespace(hours=12, close=True, request=None))
            self.assertEqual(closed, ["eligible"])
            self.assertEqual(prompted, ["uncaptured"])
            statuses = {entry["name"]: entry["status"]
                        for entry in map(json.loads, log.read_text().splitlines())}
            self.assertEqual(statuses, {"eligible": "closed", "pending": "capture-pending",
                                        "uncaptured": "capture-requested", "exited": "agent-exited"})

    def test_ledger_failure_propagates_before_any_close(self):
        module = runpy.run_path(str(BIN / "tuios-reap"))
        with patch("subprocess.run", side_effect=subprocess.CalledProcessError(1, "boss-request")) as run:
            with self.assertRaises(subprocess.CalledProcessError):
                module["acknowledged_requests"]("work", "pane")
        self.assertEqual(run.call_args.args[0][1:4], ["lookup", "--session", "work"])
