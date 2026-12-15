import contextlib
import io
import json
import os
import runpy
import sys
import tempfile
import unittest
import uuid
from pathlib import Path
from unittest.mock import patch

from support import BIN

SCRIPT = BIN / "boss-spin"
WORKSPACE = str(Path.home() / "workspace")


class FakeTuios:
    def __init__(self):
        self.sessions = {}
        self.calls = []
        self.rows = []
        self.fail = set()

    def session(self, name, tabs=(), layout="master-stack"):
        workspaces = {n: "" for n in range(1, 10)}
        windows = []
        for number, title, count in tabs:
            workspaces[number] = title
            windows += [{"window_id": f"{name}-{number}-{i}", "workspace": number} for i in range(count)]
        self.sessions[name] = {"workspaces": workspaces, "windows": windows, "layout": layout}

    def __call__(self, *args):
        if args[0] != "tuios":
            return self.ledger(*args[1:])
        self.calls.append(args[1:])
        command, rest = args[1], list(args[2:])
        if command in self.fail:
            raise ValueError(f"{command} failed")
        state = self.sessions.get(rest[rest.index("-s") + 1]) if "-s" in rest else None
        if command == "list-sessions":
            return json.dumps([{"name": name} for name in self.sessions])
        if command == "new":
            self.session(rest[0])
            self.sessions[rest[0]]["windows"].append({"window_id": "shell", "workspace": 1})
            return ""
        if command == "list-workspaces":
            return json.dumps({"workspaces": [
                {"workspace": n, "name": title,
                 "window_count": sum(w["workspace"] == n for w in state["windows"])}
                for n, title in state["workspaces"].items()]})
        if command == "list-windows":
            return json.dumps({"windows": state["windows"]})
        if command == "start-agent":
            pane = str(uuid.uuid4())
            state["windows"].append({"window_id": pane, "workspace": int(rest[rest.index("--workspace") + 1])})
            return json.dumps({"window_id": pane, "prompt_status": "sent"})
        if command == "close-window":
            state["windows"] = [w for w in state["windows"] if w["window_id"] != rest[0]]
        if command == "session-info":
            return json.dumps({"layout_mode": state["layout"]})
        if command == "set-workspace-name":
            state["workspaces"][int(rest[2])] = rest[3]
        return ""

    def ledger(self, command, *rest):
        if command == "list":
            return json.dumps(self.rows)
        self.calls.append(("ledger", command, *rest))
        return ""


class SpinTests(unittest.TestCase):
    def setUp(self):
        self.module = runpy.run_path(str(SCRIPT))
        self.scope = self.module["main"].__globals__
        self.fake = FakeTuios()
        self.fake.rows = [{"id": "R-050", "status": "open", "pane": "", "session": "", "workers": [],
                           "ask": "Review a PR", "title_ko": ""}]
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.dir = Path(tmp.name)
        (self.dir / "requests.jsonl").write_text("")
        (self.dir / "brief.md").write_text("Assignment")
        env = patch.dict(os.environ, {"BOSS_LEDGER": str(self.dir / "requests.jsonl")})
        env.start()
        self.addCleanup(env.stop)
        os.environ.pop("TUIOS_PANE_ID", None)

    def spin(self, *argv):
        out, err = io.StringIO(), io.StringIO()
        with patch.dict(self.scope, {"run": self.fake, "CONFIG_DIR": BIN.parent / "flow"}), patch.object(sys, "argv", ["boss-spin", *argv]), \
                contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            self.module["main"]()
        return out.getvalue(), err.getvalue()

    def started(self):
        starts = [c for c in self.fake.calls if c[0] == "start-agent"]
        return [(c[c.index("-s") + 1], c[c.index("--workspace") + 1]) for c in starts]

    def with_worker_tab(self, windows):
        self.fake.session("requests")
        self.fake.sessions["requests"]["windows"] = [{"window_id": w, "workspace": 3} for w in windows]
        self.fake.rows[0].update(pane="boss", session="requests")

    def test_default_creates_requests_in_workspace_folder(self):
        out, err = self.spin("R-050")
        self.assertIn(("new", "requests", "--detach", "--cwd", WORKSPACE), self.fake.calls)
        self.assertEqual(self.started(), [("requests", "1")])
        self.assertIn("task boss: requests/", out)
        self.assertEqual(err, "")

    def test_initial_shell_closed_after_boss_exists(self):
        self.spin("R-050")
        names = [c[0] for c in self.fake.calls]
        self.assertLess(names.index("start-agent"), names.index("close-window"))
        self.assertIn(("close-window", "shell", "-s", "requests"), self.fake.calls)
        windows = self.fake.sessions["requests"]["windows"]
        self.assertEqual([w["window_id"] for w in windows if w["window_id"] == "shell"], [])
        self.assertEqual(len(windows), 1)

    def test_existing_requests_uses_only_empty_unnamed_or_request_tab(self):
        tabs = [(1, "notes", 0), (2, "R-010 busy", 1), (3, "", 1), (4, "Personal", 0), (5, "R-011 old", 0)]
        tabs += [(n, "mine", 1) for n in range(6, 10)]
        self.fake.session("requests", tabs)
        self.spin("R-050")
        self.assertEqual(self.started(), [("requests", "5")])
        self.assertNotIn("new", [c[0] for c in self.fake.calls])
        self.assertIn(("set-workspace-name", "-s", "requests", "5", "R-050 Review a PR"), self.fake.calls)

    def test_unnamed_empty_tab_preferred_over_request_tab(self):
        self.fake.session("requests", [(1, "R-011 old", 0)] + [(n, "", 1) for n in range(2, 7)])
        self.spin("R-050")
        self.assertEqual(self.started(), [("requests", "7")])

    def test_full_requests_spills_to_requests_2(self):
        self.fake.session("requests", [(n, f"R-0{n}0 task", 1) for n in range(1, 10)])
        self.spin("R-050")
        self.assertIn(("new", "requests-2", "--detach", "--cwd", WORKSPACE), self.fake.calls)
        self.assertEqual(self.started(), [("requests-2", "1")])

    def test_big_creates_and_uses_its_own_session(self):
        self.fake.session("requests")
        out, _ = self.spin("R-050", "--big", "Atlas rollout")
        self.assertIn(("new", "Atlas rollout", "--detach", "--cwd", WORKSPACE), self.fake.calls)
        self.assertEqual(self.started(), [("Atlas rollout", "1")])
        self.assertIn("task boss: Atlas rollout/", out)
        self.assertIn(("ledger", "assign", "R-050", "--session", "Atlas rollout"),
                      [c[:5] for c in self.fake.calls])

    def test_big_full_session_errors_without_spilling(self):
        self.fake.session("Atlas rollout", [(n, f"R-0{n}0 task", 1) for n in range(1, 10)])
        with self.assertRaisesRegex(ValueError, "Atlas rollout"):
            self.spin("R-050", "--big", "Atlas rollout")
        self.assertEqual(self.started(), [])
        self.assertNotIn("new", [c[0] for c in self.fake.calls])

    def test_big_name_is_validated(self):
        for name in ("bad/name", "x" * 41, ""):
            with self.assertRaises(SystemExit), contextlib.redirect_stderr(io.StringIO()):
                self.spin("R-050", "--big", name)
        self.assertEqual(self.fake.calls, [])

    def test_explicit_full_session_errors(self):
        self.fake.session("atlas", [(n, "", 1) for n in range(1, 10)])
        with self.assertRaisesRegex(ValueError, "atlas"):
            self.spin("R-050", "--session", "atlas")
        self.assertEqual(self.started(), [])

    def test_explicit_overflow_session_is_used_as_named(self):
        self.fake.session("requests")
        self.fake.session("requests-3")
        self.spin("R-050", "--session", "requests-3")
        self.assertEqual(self.started(), [("requests-3", "1")])

    def test_explicit_missing_session_errors_without_creating(self):
        with self.assertRaisesRegex(ValueError, "'quary' does not exist"):
            self.spin("R-050", "--session", "quary")
        self.assertNotIn("new", [c[0] for c in self.fake.calls])

    def test_big_rejects_shared_and_flag_like_names(self):
        for name in ("requests", "requests-3", "boss", "-h", "   ", "--help"):
            with self.assertRaises(SystemExit), contextlib.redirect_stderr(io.StringIO()):
                self.spin("R-050", "--big=" + name)
        self.assertEqual(self.fake.calls, [])

    def test_default_exhausted_error_names_last_session(self):
        full = [(n, f"R-0{n}0 task", 1) for n in range(1, 10)]
        for name in ["requests"] + [f"requests-{n}" for n in range(2, 100)]:
            self.fake.session(name, full)
        with self.assertRaisesRegex(ValueError, "requests-99"):
            self.spin("R-050")

    def test_initial_shell_closed_when_start_fails(self):
        self.fake.fail.add("start-agent")
        with self.assertRaises(ValueError):
            self.spin("R-050")
        self.assertIn(("close-window", "shell", "-s", "requests"), self.fake.calls)

    def test_worker_layout_read_failure_warns_and_registers(self):
        self.with_worker_tab(["other", "boss"])
        fake = self.fake

        def flaky(*args):
            if args[1:2] == ("list-windows",) and any(c[0] == "start-agent" for c in fake.calls):
                raise ValueError("daemon restarting")
            return fake(*args)
        self.fake = flaky
        out, err = self.spin("R-050", "--worker", "checks", "--brief", str(self.dir / "brief.md"))
        self.fake = fake
        self.assertIn("worker: requests/", out)
        self.assertEqual(err.count("warning:"), 1)
        self.assertIn("worker", [c[1] for c in fake.calls if c[0] == "ledger"])

    def test_layout_warning_when_not_master_stack(self):
        self.fake.session("requests", layout="bsp")
        _, err = self.spin("R-050")
        self.assertIn("ctrl+a space", err)
        self.assertEqual(err.count("\n"), 1)

    def test_worker_swaps_boss_to_master_when_not_first(self):
        self.with_worker_tab(["other", "boss"])
        _, err = self.spin("R-050", "--worker", "checks", "--brief", str(self.dir / "brief.md"))
        self.assertEqual(self.started(), [("requests", "3")])
        calls = self.fake.calls
        self.assertLess(calls.index(("focus-window", "-s", "requests", "boss")),
                        calls.index(("run-command", "-s", "requests", "SwapWithMaster")))
        self.assertEqual(err, "")

    def test_worker_swap_failure_warns_and_continues(self):
        self.with_worker_tab(["other", "boss"])
        self.fake.fail.add("run-command")
        out, err = self.spin("R-050", "--worker", "checks", "--brief", str(self.dir / "brief.md"))
        self.assertIn("worker: requests/", out)
        self.assertEqual(err.count("warning:"), 1)
        self.assertIn("worker", [c[1] for c in self.fake.calls if c[0] == "ledger"])

    def test_worker_no_swap_when_boss_is_first(self):
        self.with_worker_tab(["boss"])
        self.spin("R-050", "--worker", "checks", "--brief", str(self.dir / "brief.md"))
        self.assertNotIn("run-command", [c[0] for c in self.fake.calls])


if __name__ == "__main__":
    unittest.main()
