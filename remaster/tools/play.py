#!/usr/bin/env python3
"""Play the remastered game a step at a time from the command line, headless and silent.

usage: play.py --launch           launches dejavu-remaster in the background, driven by commands
       play.py "cmd OPEN" "hot 2"  runs these commands, then prints what the game shows
       play.py --stop

The game runs with DV_FAST=1 (no window shown, no sound, no pacing) and DV_CONTROL (src/control.rs
lists the commands). Its folder is build/play: in.txt, out.txt, screenshots from `shot NAME`.
"""
import os
import subprocess
import sys
import time
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
DIR = REPO / "build" / "play"
EXE = REPO / "remaster" / "target" / "release" / "dejavu-remaster.exe"


def start(extra=()):
    DIR.mkdir(parents=True, exist_ok=True)
    for f in ("in.txt", "out.txt"):
        (DIR / f).unlink(missing_ok=True)
    cfg = DIR / "play.ini"
    cfg.write_text("[Features]\nMouseAndTouch = 1\n[Display]\nWidescreen = 16:9\n[Remaster]\nShader = sharp\n")
    env = dict(os.environ, DV_FAST="1", DV_CONTROL=str(DIR))
    log = open(DIR / "game.log", "w")
    p = subprocess.Popen([str(EXE), str(REPO / "Deja Vu (USA).nes"), "--config", str(cfg),
                          "--save", str(DIR / "play.sav"), "--frames", "100000000", *extra],
                         env=env, stdout=log, stderr=subprocess.STDOUT, cwd=str(DIR))
    (DIR / "pid").write_text(str(p.pid))
    print(f"started, pid {p.pid}")


def run(commands):
    out = DIR / "out.txt"
    n = int(time.time() * 1000)
    (DIR / "in.txt").write_text(f"#{n}\n" + "\n".join(commands) + "\n")
    deadline = time.time() + 120
    while time.time() < deadline:
        if out.is_file():
            text = out.read_text(errors="replace")
            if text.rstrip().endswith(f"#{n} done"):
                print(text.rstrip().rsplit("\n", 1)[0])
                return
        time.sleep(0.05)
    sys.exit("play: no answer from the game in 120 s")


def stop():
    pid = (DIR / "pid").read_text().strip()
    subprocess.run(["taskkill", "/PID", pid, "/F"], capture_output=True)
    print("stopped")


if __name__ == "__main__":
    if sys.argv[1:2] == ["--launch"]:
        start(sys.argv[2:])  # anything after --launch goes to the game (--audio-wav FILE, ...)
    elif sys.argv[1:] == ["--stop"]:
        stop()
    else:
        run(sys.argv[1:])
