import curses
import json
import os
from pathlib import Path
import pty
import select
import runpy
import shutil
import subprocess
import tempfile
import time
import unittest
from unittest.mock import patch

from support import BIN


SOURCE = BIN / "boss-view"


def request(identifier, **fields):
    row = dict(id=identifier, ask=f"Ask {identifier}", status="open", session="work",
               pane="owner-id", workers=[])
    row.update(fields)
    return row


class ViewTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.view = self.root / "boss-view"
        shutil.copy2(SOURCE, self.view)
        shutil.copy2(BIN / "bossconfig.py", self.root)
        self.rows = self.root / "rows"
        self.agents = self.root / "agents"
        self.calls = self.root / "calls"
        self.env = {**os.environ, "PATH": f"{self.root}:{os.environ['PATH']}",
                    "BOSS_NOW": "2026-11-30T09:00", "TUIOS_SESSION": "boss",
                    "TERM": "xterm-256color", "STUB_DIR": temp.name}
        self.tool("boss-request", """
import os, sys
from pathlib import Path
assert sys.argv[1:] == ["list", "--json"]
print((Path(os.environ["STUB_DIR"]) / "rows").read_text())
""")
        self.tool("tuios", """
import json, os, sys
from pathlib import Path
root = Path(os.environ["STUB_DIR"])
with (root / "calls").open("a") as out:
    print(json.dumps(sys.argv[1:]), file=out)
if sys.argv[1] == "list-agents":
    assert sys.argv[1:] == ["list-agents", "--all", "--all-sessions", "--json"]
    print((root / "agents").read_text())
""")
        self.agents.write_text(json.dumps({"agents": [
            {"session": "work", "window_id": "owner-id", "name": "Pretty name", "state": "working"}
        ]}))
        self.rows.write_text("[]")

    def tool(self, name, code):
        path = self.root / name
        path.write_text("#!/usr/bin/env python3\n" + code)
        path.chmod(0o755)

    def render(self, mode, *rows, options=()):
        self.rows.write_text(json.dumps(rows))
        return subprocess.check_output([self.view, mode, *options], env=self.env, text=True,
                                       stdin=subprocess.DEVNULL, timeout=6)

    def test_digest_uses_local_dates_and_independent_signals(self):
        output = self.render("digest",
            request("decision", status="waiting_on_me", next_action="Choose a plan", actor="Alex"),
            request("snoozed", status="waiting_on_me", follow_up="2026-12-01"),
            request("fresh", status="waiting_on_me", follow_up="2026-12-01", summary="New evidence"),
            request("due-today", due="2026-11-30"),
            request("late", due="2026-11-30T15:59Z"),
            request("follow", status="waiting_external", follow_up="2026-11-30"),
            request("later", follow_up="2026-11-30T17:01Z"),
            request("done", status="done", delivered_at="2026-11-30", summary="Delivered report"),
            request("seen", status="done", summary="Old report", seen_at="2026-11-30"))
        self.assertIn("Open requests: 7", output)
        self.assertIn("Decision | decision | Ask decision | next: Choose a plan | actor: Alex", output)
        self.assertIn("Unseen result | fresh | Ask fresh | New evidence", output)
        self.assertIn("Unseen result | done | Ask done | Delivered report", output)
        self.assertIn("Overdue | late | Ask late", output)
        self.assertIn("Follow-up | follow | Ask follow", output)
        self.assertIn("Later today | later | Ask later", output)
        self.assertIn("Due today | due-today | Ask due-today | due 2026-11-30", output)
        for text in ("snoozed", "Old report", "Reassign"):
            self.assertNotIn(text, output)

    def test_digest_priority_and_delivery_clear_the_previous_action(self):
        rows = [request("owner", pane=""), request("follow", follow_up="2026-11-30T19:00"),
                request("due", due="2026-12-01T02:00Z"),
                request("late", due="2026-11-29"), request("delivered", status="done",
                        delivered_at="2026-11-29", summary="Complete", next_action="Chase a reply"),
                request("choose", status="waiting_on_me", summary="Investigated")]
        output = self.render("digest", *rows)
        self.assertEqual([line.split(" | ")[1] for line in output.splitlines()[1:]],
                         ["choose", "delivered", "late", "due", "follow", "owner"])
        self.assertIn("Decision, Unseen result | choose", output)
        self.assertIn("Due today | due | Ask due | due 2026-12-01T02:00Z", output)
        self.assertNotIn("Chase a reply", output)
        self.assertNotIn("Chase a reply", self.render("tree", *rows))

    def test_owner_identity_and_inventory_failure(self):
        rows = [request("present"), request("missing", pane="Pretty name")]
        self.assertIn("Reassign owner | missing", self.render("digest", *rows))
        self.assertNotIn("Ask present", self.render("digest", *rows))
        for broken in ("{", "{}", '{"agents":null}'):
            self.agents.write_text(broken)
            output = self.render("digest", *rows)
            self.assertIn("liveness unknown", output)
            self.assertNotIn("Reassign", output)
        self.agents.unlink()
        self.assertNotIn("Reassign", self.render("digest", *rows))

    def test_tree_includes_workers_and_seen_results(self):
        output = self.render("tree", request("one", summary="Reviewed", seen_at="2026-11-30",
            parent="boss", workers=[dict(name="helper", session="work", pane="", progress="checking")]))
        self.assertIn("Boss", output)
        self.assertIn("  one Ask one (open)", output)
        self.assertIn("Reviewed", output)
        self.assertIn("work/owner-id Pretty name, working", output)
        self.assertIn("    helper | checking", output)

    def test_older_unseen_report_survives_acknowledging_latest(self):
        output = self.render("digest", request("history", status="done", summary="Latest report",
            seen_at="2026-11-30", results=[
                {"summary": "First report", "seen_at": ""},
                {"summary": "Latest report", "seen_at": "2026-11-30"}]))
        self.assertIn("Unseen result | history | Ask history | First report", output)
        self.assertNotIn("Latest report", output)

    def test_explicit_snooze_hides_actions_until_its_time(self):
        snooze = "2026-11-30T09:30"
        row = request("paused", follow_up=snooze, snoozed_until=snooze, due="2026-11-29",
                      pane="gone", status="waiting_on_me")
        self.assertNotIn("Ask paused", self.render("digest", row))
        self.env["BOSS_NOW"] = snooze
        self.assertIn("Decision, Overdue, Follow-up, Reassign owner", self.render("digest", row))

    def test_tree_has_archive_and_session_filters(self):
        rows = [request("keep"), request("archive", status="done", summary="Checked", seen_at="today"),
                request("other", session="other", workers=[dict(name="helper", session="third", pane="", progress="")])]
        self.assertNotIn("archive", self.render("tree", *rows))
        self.assertIn("archive", self.render("tree", *rows, options=("--all", "--session", "work")))
        output = self.render("tree", *rows, options=("--session", "third"))
        self.assertIn("other", output)
        self.assertNotIn("keep", output)

    def test_action_sections_show_each_unseen_result_above_tree_with_short_ids(self):
        module = runpy.run_path(str(self.view))
        identifier = "1693c99d-03e6-45e3-bde0-71ed3dc75fbc"
        pane = "7f313e40-06a2-4e66-847d-2b602e44a33f"
        row = request(identifier, pane=pane, ask="Review release", status="waiting_on_me", results=[
            {"id": "first", "summary": "First update", "evidence": "/tmp/first"},
            {"id": "second", "summary": "Second update", "seen_at": "today"}])
        lines = module["dashboard"]([row], {}, module["timestamp"]("2026-11-30T09:00"), False)
        texts = [line.text for line in lines]
        sections = [line.text for line in lines if not line.selectable]
        self.assertEqual(sections, ["Decisions (1)"])
        self.assertEqual(len(texts), 2)
        self.assertIn("1693c99d", texts[1])
        self.assertIn("closed", texts[1])
        self.assertFalse(any(identifier in text or pane in text for text in texts))
        self.assertGreater(lines[1].dim_at, 0)
        row["recent_events"] = [dict(at="2026-11-30T09:35", action="assign")]
        detail = "\n".join(module["full_details"](row))
        for content in ("Report 1 (Unread)", "Evidence: /tmp/first", "Report 2 (Read)",
                        "Recent history", "11/30 09:35 Owner assigned", "Original request\nReview release"):
            self.assertIn(content, detail)

    def test_children_and_workers_show_only_when_the_parent_is_expanded(self):
        module = runpy.run_path(str(self.view))
        now = module["timestamp"]("2026-11-30T09:00")
        unseen = [{"id": "r", "summary": "Done", "delivered_at": "2026-11-30T08:00"}]
        parent = request("R-9", status="done", parent="some-pane", results=[
            dict(unseen[0], seen_at="2026-11-30T08:30")])
        child = request("R-10", status="done", parent="R-9", results=unseen,
                        workers=[dict(name="helper", session="work", pane="owner-id", progress="checking logs")])
        grandchild = request("R-11", parent="R-10")
        texts = [line.text for line in module["dashboard"]([child, parent, grandchild], {}, now, False,
                                                           expanded={"R-9"})]
        self.assertEqual(texts[0], "Unread Results (1)")
        self.assertTrue(texts[1].startswith("R-9 "))
        self.assertTrue(texts[2].startswith("  └ R-10 ✓ result"))
        self.assertTrue(texts[3].startswith("    + helper  checking logs"))
        self.assertIn("In Progress (1)", texts)
        self.assertTrue(texts[texts.index("In Progress (1)") + 1].startswith("R-11 "))
        folded = module["dashboard"]([child, parent], {}, now, False)
        self.assertEqual([line.text.split()[0] for line in folded], ["Unread", "R-9"])

    def test_steps_stay_off_the_board(self):
        module = runpy.run_path(str(self.view))
        now = module["timestamp"]("2026-11-30T09:00")
        steps = [dict(key="s1", text="Review PR", state="done", owner="", note="", updated_at="2026-11-30T08:00"),
                 dict(key="s2", text="Approve merge", state="waiting", owner="Alex", note="needs sign-off",
                      updated_at="2026-11-30T08:55"),
                 dict(key="s3", text="Deploy", state="doing", owner="", note="", updated_at="2026-11-28T09:00"),
                 dict(key="s4", text="Release ticket", state="todo", owner="", note="", updated_at="")]
        row = request("R-7", steps=steps, workers=[dict(name="helper", session="work", pane="owner-id",
                                                         progress="checking")])
        plain = module["dashboard"]([request("R-7")], {}, now, False, 64)
        folded = module["dashboard"]([row], {}, now, False, 64)
        self.assertEqual(folded[1].text, plain[1].text)
        lines = module["dashboard"]([row], {}, now, False, 64, expanded={"R-7"})
        texts = [line.text for line in lines]
        self.assertEqual(len(texts), 3)
        self.assertTrue(texts[2].startswith("  + helper"))
        self.assertFalse(any(word in " ".join(texts) for word in ("Review PR", "Approve merge", "▮▮")))

    def test_detail_prioritizes_outcome_and_wraps_at_word_boundaries(self):
        module = runpy.run_path(str(self.view))
        row = request("R-006", status="done", title_ko="온콜 교대 등록", actor="task boss",
                      follow_up="2026-12-01", results=[dict(id="internal-id", summary="Seven verified",
                      summary_ko="교대 7건을 확인했습니다.", evidence="https://example.com/long/path",
                      captures={"pane-id": {"status": "captured", "note": "/tmp/memory.md"}})])
        overview = [line.text for line in module["detail_lines"](row, 64)]
        self.assertIn("Seven verified", overview)
        self.assertIn("Saved /tmp/memory.md", overview)
        self.assertNotIn("pane-id", " ".join(overview))
        self.assertFalse(any(word in " ".join(overview) for word in ("task boss", "example.com", "Follow up")))
        expanded = [line.text for line in module["detail_lines"](row, 64, True)]
        self.assertIn("Original summary: Seven verified", expanded)
        self.assertNotIn("internal-id", " ".join(expanded))
        self.assertEqual(module["wrap_detail"]("교대 일정 holiday overrides", 16), ["교대 일정", "holiday", "overrides"])
        for width in (2, 16, 60):
            self.assertTrue(all(module["cells"](line.text) <= width for line in module["detail_lines"](row, width, True)))

    def test_order_and_cell_width(self):
        module = runpy.run_path(str(self.view))
        rows = [request("external", status="waiting_external"), request("open"),
                request("today", due="2026-11-30"), request("result", summary="ready"),
                request("choose", status="waiting_on_me", summary="ready")]
        for row in rows:
            row.update(title_ko="한국어 제목 길이 확인 " * 8, actor="task boss")
        for width in (12, 32, 64):
            lines = module["dashboard"](rows, {("other", "owner-id"): {}},
                      module["timestamp"]("2026-11-30T09:00"), False, width)
            tasks = [line for line in lines if line.row]
            self.assertEqual([line.row["id"] for line in tasks],
                             ["choose", "result", "today", "open", "external"])
            self.assertTrue(all(module["cells"](line.text) == width for line in tasks))
            if width == 64:
                self.assertIn("…", tasks[0].text)
                self.assertTrue(tasks[0].text.endswith("work closed · next: owner"))

    def test_result_rows_hide_me_but_keep_an_explicit_next_actor(self):
        module = runpy.run_path(str(self.view))
        rows = [request("R-001", title="English title", title_ko="한국어 제목",
                        status="waiting_on_me", actor="Alex"),
                request("R-002", summary="First result", title_ko="한국어 제목", actor="Alex"),
                request("R-003", summary="Second result", actor="Sam")]
        lines = module["dashboard"](rows, None, module["timestamp"]("2026-11-30T09:00"), False)
        decision, result, named = [line for line in lines if line.row]
        self.assertIn("! decide English title", decision.text)
        self.assertIn("✓ result 한국어 제목", result.text)
        self.assertNotIn("next:", result.text)
        self.assertIn("next: Sam", named.text)
        self.assertNotEqual(decision.tone, result.tone)
        from unittest.mock import MagicMock
        screen = MagicMock()
        screen.getmaxyx.return_value = (2, 64)
        module["draw"](screen, [decision, result], highlight=0,
                       colors={decision.tone: 256, result.tone: 512})
        spans = {args[2]: args[3] for args, kwargs in screen.addstr.call_args_list}
        self.assertTrue(spans["! decide"] & 256)
        self.assertTrue(spans["✓ result"] & 512)
        self.assertFalse(spans["! decide"] & module["curses"].A_REVERSE)

    def test_tomorrows_follow_up_keeps_todays_decision_visible(self):
        module = runpy.run_path(str(self.view))
        row = request("R-006", status="waiting_on_me", follow_up="2026-12-01",
                      session="billing", title_ko="연말 온콜 교대 등록")
        lines = module["dashboard"]([row], {}, module["timestamp"]("2026-11-30T09:00"), False, 60)
        self.assertEqual(lines[0].text, "Decisions (1)")
        self.assertTrue(lines[1].text.endswith("billing closed · next: me"))
        row["snoozed_until"] = row["follow_up"]
        lines = module["dashboard"]([row], {}, module["timestamp"]("2026-11-30T09:00"), False, 60)
        self.assertIn("snoozed", lines[1].text)

    def test_status_colors_respect_no_color(self):
        module = runpy.run_path(str(self.view))
        with patch.dict(os.environ, clear=True), patch.dict(module["palette"].__globals__) as scope:
            from unittest.mock import MagicMock
            scope["curses"] = MagicMock()
            self.assertEqual(len(module["palette"]()), 6)
            os.environ["NO_COLOR"] = ""
            self.assertEqual(module["palette"](), {})

    def test_empty_snapshot(self):
        self.assertEqual(self.render("digest"), "Open requests: 0\n")
        self.assertEqual(len(self.render("tree").splitlines()), 1)

    def test_ledger_failure_is_not_empty_digest(self):
        self.rows.write_text("invalid")
        result = subprocess.run([self.view, "digest"], text=True, capture_output=True, env=self.env)
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(result.stdout, "")

    def test_details_open_for_closed_pane_without_focus_or_message(self):
        row = request("past", status="done", pane="gone", results=[
            dict(id="r1", summary="First update", evidence="/tmp/evidence.txt")])
        self.rows.write_text(json.dumps([row]))
        master, slave = pty.openpty()
        self.addCleanup(os.close, master)
        self.addCleanup(os.close, slave)
        with subprocess.Popen([self.view, "watch"], stdin=slave, stdout=slave, stderr=slave,
                              env=self.env) as proc:
            try:
                self.wait_screen(master, b"Unread Results")
                os.write(master, b"d")
                self.wait_screen(master, b"First update")
                os.write(master, b"e")
                self.wait_screen(master, b"evidence.txt")
                os.write(master, b"q")
                self.wait_screen(master, b"Unread Results")
                os.write(master, b"q")
                end = time.monotonic() + 5
                while proc.poll() is None and time.monotonic() < end:
                    if select.select([master], [], [], 0.15)[0]:
                        os.read(master, 8192)
                self.assertEqual(proc.poll(), 0)
            finally:
                if proc.poll() is None:
                    proc.kill()
        self.assertTrue(all(json.loads(line)[0] == "list-agents" for line in self.calls.read_text().splitlines()))

    def wait_screen(self, master, needle):
        screen = bytearray()
        end = time.monotonic() + 5
        while needle not in screen and time.monotonic() < end:
            if select.select([master], [], [], 0.15)[0]:
                screen.extend(os.read(master, 8192))
        self.assertIn(needle, screen)

    def test_click_opens_live_pane_or_details_for_a_closed_pane(self):
        self.rows.write_text(json.dumps([
            request("R-001", pane="closed", title="Closed request", next_action="Read saved details"),
            request("R-002", title="Live request"),
        ]))
        master, slave = pty.openpty()
        self.addCleanup(os.close, master)
        self.addCleanup(os.close, slave)
        curses.setupterm(self.env["TERM"])
        legacy_mouse = curses.tigetstr("kmous") == b"\x1b[M"

        def click(y):
            if legacy_mouse:
                event = b"\x1b[M" + bytes((32, 36, 32 + y))
                release = b"\x1b[M" + bytes((35, 36, 32 + y))
            else:
                event = f"\x1b[<0;4;{y}M".encode()
                release = f"\x1b[<0;4;{y}m".encode()
            os.write(master, event + release)

        with subprocess.Popen([self.view, "watch"], stdin=slave, stdout=slave, stderr=slave,
                              env=self.env) as proc:
            try:
                self.wait_screen(master, b"Click/Enter open")
                motion = b"\x1b[Mc$#" if legacy_mouse else b"\x1b[<35;4;3M"
                os.write(master, motion)
                self.wait_screen(master, b"Live request")
                calls = [json.loads(line) for line in self.calls.read_text().splitlines()]
                self.assertFalse(any(args[0] == "focus-window" for args in calls))
                click(2)
                self.wait_screen(master, b"Read saved details")
                os.write(master, b"q")
                self.wait_screen(master, b"Click/Enter open")
                click(3)
                self.wait_screen(master, b"Opened work")
            finally:
                os.write(master, b"q")
                try:
                    proc.wait(timeout=3)
                except subprocess.TimeoutExpired:
                    proc.kill()
        calls = [json.loads(line) for line in self.calls.read_text().splitlines()]
        self.assertEqual([args for args in calls if args[0] == "focus-window"],
                         [["focus-window", "-s", "work", "--", "owner-id"]])

    def test_watch_navigates_worker_and_quits(self):
        session, pane = "work $(echo unsafe)", "--example pane"
        self.agents.write_text(json.dumps({"agents": [dict(session=session, window_id=pane)]}))
        self.rows.write_text(json.dumps([request("one", workers=[
            dict(name="helper", session=session, pane=pane, progress="testing")])]))
        master, slave = pty.openpty()
        self.addCleanup(os.close, master)
        self.addCleanup(os.close, slave)
        with subprocess.Popen([self.view, "watch"], stdin=slave, stdout=slave, stderr=slave,
                              env=self.env) as proc:
            try:
                screen = bytearray()
                end = time.monotonic() + 5
                while b"Click/Enter" not in screen and time.monotonic() < end:
                    if select.select([master], [], [], 0.15)[0]:
                        screen.extend(os.read(master, 8192))
                self.assertNotIn(b"helper", screen)
                os.write(master, b"jkj\n")
                end = time.monotonic() + 5
                while "Opened".encode() not in screen and time.monotonic() < end:
                    if select.select([master], [], [], 0.15)[0]:
                        screen.extend(os.read(master, 8192))
                self.assertIn("Opened".encode(), screen)
                os.write(master, b"q")
                end = time.monotonic() + 5
                while proc.poll() is None and time.monotonic() < end:
                    if select.select([master], [], [], 0.15)[0]:
                        os.read(master, 8192)
                self.assertEqual(proc.poll(), 0)
            finally:
                if proc.poll() is None:
                    proc.kill()
        self.assertEqual([json.loads(line) for line in self.calls.read_text().splitlines()][-2:],
                         [["focus-window", "-s", session, "--", pane], ["switch-session", "--", session]])


if __name__ == "__main__":
    unittest.main()
