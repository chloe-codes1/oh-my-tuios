"""Settings shared by omt and the boss-* commands. Defaults live here and nowhere else."""
import json
import os
from pathlib import Path
from zoneinfo import ZoneInfo, ZoneInfoNotFoundError

NAME = "oh-my-tuios"
CONFIG_DIR = Path.home() / ".config" / NAME


def system_timezone():
    """The IANA name of the machine's time zone, or UTC when it cannot be read."""
    if os.getenv("TZ"):
        return os.environ["TZ"].lstrip(":")
    target = os.path.realpath("/etc/localtime")
    return target.split("zoneinfo/", 1)[1] if "zoneinfo/" in target else "UTC"


def load():
    path = Path(os.getenv("BOSS_CONFIG") or CONFIG_DIR / "config.json").expanduser()
    settings = {
        "user_name": "the user",
        "language": "English",
        "timezone": system_timezone(),
        "agents": ["claude", "codex"],
        "agent_command": "codex --approve-for-me",
        "workspace": "~",
        "digest_hour": 9,
    }
    if path.is_file():
        try:
            settings.update(json.loads(path.read_text()))
        except ValueError as error:
            raise SystemExit(f"Invalid config {path}: {error}")
    return settings


SETTINGS = load()
try:
    ZONE = ZoneInfo(SETTINGS["timezone"])
except (ValueError, ZoneInfoNotFoundError):
    raise SystemExit(f"Unknown timezone in the oh-my-tuios config: {SETTINGS['timezone']}")
# The boss is found by session and pane name, so it can be closed and reopened.
BOSS = (os.getenv("BOSS_SESSION") or "boss", os.getenv("BOSS_PANE") or "boss")
