import json
import os
import plistlib
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

from support import BIN

OMT = BIN.parents[2] / "omt"
MACOS = sys.platform == "darwin"


class OmtTests(unittest.TestCase):
    """Run omt in a temporary home with stand-ins for every outside program."""

    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        root = Path(temp.name).resolve()
        self.home, self.tools, self.calls = root / "home", root / "tools", root / "calls"
        self.home.mkdir()
        self.tools.mkdir()
        self.calls.write_text("")
        for name in ("launchctl", "claude", "codex", "brew"):
            self.tool(name)
        self.tool("tuios", """echo '{"windows": []}'""")
        self.bin = self.home / ".local/bin"
        self.config = self.home / ".config/oh-my-tuios"
        self.tuios = self.home / ("Library/Application Support/tuios" if MACOS else ".config/tuios")
        self.env = {"HOME": str(self.home), "PATH": f"{self.tools}:{self.bin}:/usr/bin:/bin", "TZ": "UTC"}

    def tool(self, name, script="", code=0):
        path = self.tools / name
        path.write_text(f'#!/bin/sh\necho "{name} $*" >> "{self.calls}"\n{script}\nexit {code}\n')
        path.chmod(0o755)

    def omt(self, *args, code=0):
        result = subprocess.run([sys.executable, str(OMT), *args], env=self.env, capture_output=True, text=True,
                                stdin=subprocess.DEVNULL)
        self.assertEqual(result.returncode, code, result.stdout + result.stderr)
        return result.stdout + result.stderr

    def files(self):
        return {str(p): os.readlink(p) if p.is_symlink() else p.read_bytes()
                for p in self.home.rglob("*") if (p.is_symlink() or p.is_file())
                and "Caches" not in p.parts}  # Apple's Python caches bytecode under HOME

    def mine(self, path, text):
        path = self.home / path
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)
        return path

    def test_install_gives_working_commands_settings_and_skills(self):
        self.omt("install", "--user", "Alex", "--language", "Korean")
        done = subprocess.run([self.bin / "boss-request", "add", "Try it"], env=self.env, capture_output=True, text=True)
        self.assertEqual(done.stdout, "R-001\n", done.stderr)
        self.assertIn("Use Korean when talking with Alex", (self.config / "boss-flow.md").read_text())
        for folder in (".claude/skills", ".agents/skills"):
            self.assertIn("Alex's request", (self.home / folder / "spin/SKILL.md").read_text())
            self.assertTrue((self.home / folder / "handoff/SKILL.md").is_file())
        self.assertIn("boss-flow.md", (self.home / ".codex/AGENTS.md").read_text())
        calls = self.calls.read_text()
        self.assertIn("tuios integration install claude-code", calls)
        self.assertIn("tuios integration install codex", calls)
        rendered = [p for p in self.home.rglob("*") if p.suffix in (".md", ".toml", ".zsh")]
        self.assertEqual([p for p in rendered if "{{" in p.read_text()], [])

    def test_only_the_chosen_modules_and_agents_are_installed(self):
        self.omt("install", "look", "--agents", "claude")
        self.assertTrue((self.tuios / "config.d/50-oh-my-tuios-look.toml").is_file())
        self.assertFalse((self.tuios / "config.d/50-oh-my-tuios-keys.toml").exists())
        self.assertFalse((self.bin / "boss-request").exists())
        self.omt("install", "boss")
        self.assertTrue((self.home / ".claude/skills/spin/SKILL.md").is_file())
        self.assertFalse((self.home / ".agents").exists())
        self.assertFalse((self.home / ".codex/AGENTS.md").exists())
        self.assertEqual(json.loads((self.config / "config.json").read_text())["modules"], ["look", "boss"])

    def test_second_install_changes_nothing(self):
        self.omt("install", "--user", "Alex", "--digest-hour", "7")
        before = self.files()
        self.omt("install")
        self.assertEqual(self.files(), before)

    def test_dry_run_changes_nothing(self):
        self.assertIn("would link", self.omt("install", "--dry-run", "--schedule"))
        self.assertEqual(self.files(), {})
        self.assertNotRegex(self.calls.read_text(), "integration install|bootstrap|features disable")
        self.omt("install")
        before = self.files()
        self.assertIn("would remove", self.omt("uninstall", "--dry-run"))
        self.assertEqual(self.files(), before)

    def test_uninstall_restores_the_files_you_had(self):
        own = {".zshrc": "alias ll='ls -l'\n", ".claude/CLAUDE.md": "# Mine\n\n- Be brief.\n",
               ".codex/config.toml": 'model = "x"\n\n[tui]\nanimations = false\n',
               ".agents/skills/handoff/SKILL.md": "my own handoff\n"}
        for path, text in own.items():
            self.mine(path, text)
        theme = self.tuios / "themes/one-dark-green.json"
        theme.parent.mkdir(parents=True)
        theme.write_text("my own theme")
        (self.tuios / "config.toml").write_text("[startup]\ntiled = false\n")
        before = self.files()
        self.omt("install")
        changed = self.files()
        for path in (".zshrc", ".claude/CLAUDE.md", ".codex/config.toml"):
            self.assertNotEqual(changed[str(self.home / path)], before[str(self.home / path)])
            self.assertIn(own[path].encode(), changed[str(self.home / path)])
        self.assertEqual((self.home / ".agents/skills/handoff/SKILL.md").read_text(), "my own handoff\n")
        self.assertEqual((self.tuios / "config.toml").read_text(), "[startup]\ntiled = false\n")
        self.omt("uninstall")
        after = self.files()
        self.assertEqual(after.pop(str(self.config / "config.json"))[:1], b"{")
        self.assertEqual(after, before)

    def test_edits_outside_the_marked_block_survive(self):
        zshrc = self.mine(".zshrc", "one=1\n")
        self.omt("install", "shell")
        zshrc.write_text(zshrc.read_text() + "two=2\n")
        self.omt("install")
        self.assertEqual(zshrc.read_text().count(">>> oh-my-tuios >>>"), 1)
        self.omt("uninstall")
        self.assertEqual(zshrc.read_text().split(), ["one=1", "two=2"])

    def test_symlinked_dotfile_stays_a_symlink(self):
        real = self.mine("dotfiles/zshrc", "one=1\n")
        (self.home / ".zshrc").symlink_to(real)
        self.omt("install", "shell")
        self.assertTrue((self.home / ".zshrc").is_symlink())
        self.assertIn("oh-my-tuios", real.read_text())

    def test_edited_skill_is_backed_up_on_update_and_kept_on_uninstall(self):
        self.omt("install")
        skill = self.home / ".claude/skills/spin/SKILL.md"
        skill.write_text("edited once")
        self.omt("install")
        self.assertEqual([p.read_text() for p in skill.parent.glob("SKILL.md.bak-*")], ["edited once"])
        skill.write_text("edited twice")
        self.omt("uninstall")
        self.assertEqual(skill.read_text(), "edited twice")

    def test_codex_choice_about_updates_is_respected(self):
        config = self.mine(".codex/config.toml", "check_for_update_on_startup = true\n")
        self.omt("install")
        self.assertEqual(config.read_text(), "check_for_update_on_startup = true\n")

    @unittest.skipUnless(shutil.which("zsh"), "needs zsh")
    def test_shell_function_hides_warp_from_tuios(self):
        self.omt("install", "shell")
        self.tool("tuios", "env")
        env = {**self.env, "WARP_SESSION": "1", "TERM_PROGRAM": "WarpTerminal", "KEEP_ME": "yes"}
        result = subprocess.run(["zsh", "-c", 'source "$HOME/.zshrc"; tuios ls'], env=env, capture_output=True, text=True)
        self.assertIn("KEEP_ME=yes", result.stdout, result.stderr)
        self.assertNotRegex(result.stdout, "WARP_|TERM_PROGRAM")

    @unittest.skipUnless(MACOS, "LaunchAgents are macOS only")
    def test_schedule_loads_jobs_and_never_closes_panes(self):
        self.omt("install", "--schedule", "--digest-hour", "7")
        folder = self.home / "Library/LaunchAgents"
        digest = plistlib.loads((folder / "oh-my-tuios.digest.plist").read_bytes())
        self.assertEqual(digest["ProgramArguments"], [str(self.bin / "boss-notify"), "tick"])
        self.assertEqual(digest["StartCalendarInterval"], {"Hour": 7, "Minute": 0})
        self.assertNotIn("--close", plistlib.loads((folder / "oh-my-tuios.reap.plist").read_bytes())["ProgramArguments"])
        self.assertEqual(self.calls.read_text().count("launchctl bootstrap"), 2)
        self.omt("install", "--digest-hour", "8")
        self.assertEqual(self.calls.read_text().count("launchctl bootstrap"), 3)
        self.omt("uninstall")
        self.assertEqual(list(folder.iterdir()), [])

    def test_doctor_names_what_is_missing(self):
        (self.tools / "tuios").unlink()
        self.omt("install")
        self.assertIn("FAIL  tuios is missing", self.omt("doctor", code=1))
        self.tool("tuios", """echo '{"windows": [{"custom_name": "boss", "agent_state": "idle"}]}'""")
        report = self.omt("doctor")
        self.assertNotIn("FAIL", report)
        self.assertIn("ok    An agent runs in the boss pane", report)

    def test_doctor_warns_when_codex_rejects_the_tuios_option(self):
        self.omt("install")
        self.assertIn("ok    Agents can start Codex panes", self.omt("doctor"))
        self.tool("codex", 'case "$*" in *untrusted*) exit 2;; esac')
        self.assertIn("warn  This Codex version rejects", self.omt("doctor"))

    @unittest.skipUnless(MACOS, "setup is macOS only")
    def test_setup_installs_only_what_is_missing(self):
        self.tool("brew", f"""case "$*" in
  "list "*) exit 1;;
  "install tuios") printf '#!/bin/sh\\nexit 0\\n' > "{self.tools}/tuios"; chmod +x "{self.tools}/tuios";;
esac""")
        (self.tools / "tuios").unlink()
        self.omt("setup", "--yes", "--user", "Alex")
        calls = self.calls.read_text()
        self.assertIn("brew install tuios", calls)
        self.assertIn("brew install --cask font-jetbrains-mono-nerd-font", calls)
        self.assertNotIn("claude-code", calls)
        self.assertTrue((self.bin / "boss-spin").exists())

    def test_setup_needs_a_person_or_yes(self):
        self.omt("setup", code=1)
        self.assertEqual(self.files(), {})

    def test_boss_is_opened_once(self):
        self.omt("install")
        self.omt("boss")
        self.assertRegex(self.calls.read_text(), "tuios start-agent claude -s boss --name boss")
        self.assertIn("boss-view watch", self.calls.read_text())
        self.calls.write_text("")
        self.tool("tuios", """echo '{"windows": [{"custom_name": "boss", "agent_state": "idle"}, {"custom_name": "board"}]}'""")
        self.omt("boss")
        self.assertNotRegex(self.calls.read_text(), "start-agent|new-window")

    def test_invalid_settings_are_refused(self):
        for bad in (["--digest-hour", "24"], ["--timezone", "Mars/Base"], ["--agents", "gemini"], ["nonsense"]):
            self.omt("install", *bad, code=2)
        self.assertEqual(self.files(), {})


if __name__ == "__main__":
    unittest.main()
