"""Where things are. The boss commands own the settings, so their defaults exist once."""
import os
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parents[1]
MODULES = REPO / "modules"
BOSS_BIN = MODULES / "boss/bin"
sys.path.insert(0, str(BOSS_BIN))
import bossconfig  # noqa: E402

MACOS = sys.platform == "darwin"
HOME = Path.home()
BIN = HOME / ".local/bin"
CONFIG_DIR = bossconfig.CONFIG_DIR
CONFIG = CONFIG_DIR / "config.json"
MANIFEST = CONFIG_DIR / "manifest.json"
STATE = HOME / ".local/state/oh-my-tuios"
LAUNCH_AGENTS = HOME / "Library/LaunchAgents"

if os.getenv("XDG_CONFIG_HOME"):
    TUIOS = Path(os.environ["XDG_CONFIG_HOME"]) / "tuios"
elif MACOS:
    TUIOS = HOME / "Library/Application Support/tuios"
else:
    TUIOS = HOME / ".config/tuios"

# Each agent's program, instructions file and skills folder.
AGENTS = {
    "claude": {"rules": HOME / ".claude/CLAUDE.md", "skills": HOME / ".claude/skills",
               "integration": "claude-code", "cask": "claude-code", "login": "claude auth login",
               "status": ["claude", "auth", "status"]},
    "codex": {"rules": HOME / ".codex/AGENTS.md", "skills": HOME / ".agents/skills",
              "integration": "codex", "cask": "codex", "login": "codex login",
              "status": ["codex", "login", "status"]},
}
