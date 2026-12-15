"""Point every test at the repo's own commands and a fixed config."""
import os
import sys
from pathlib import Path

BIN = Path(__file__).resolve().parents[1] / "modules/boss/bin"
CONFIG = Path(__file__).resolve().with_name("config.json")
os.environ["BOSS_CONFIG"] = str(CONFIG)
sys.path.insert(0, str(BIN))
