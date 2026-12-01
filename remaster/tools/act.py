#!/usr/bin/env python3
"""Do things in the headless game as a player and print what it says.

usage: act.py STEP [STEP ...]
  VERB hot N | VERB X Y | VERB row N | VERB exit X Y   a command, then a click on that thing
  hot N | X Y | row N | exit X Y                         just a click (no command chosen first)
  read                                                   press A through the text until it's gone
  any line play.py takes (wait N, a, b, shot NAME, nes NAME, ...)
VERB is EXAM OPEN CLOSE SPEAK TAKE LEAVE HIT USE SELF SAVE MOVE. After each step the text is read
through and what the game said is printed, then where it is and what's in the notebook.
"""
import re
import subprocess
import sys
from pathlib import Path

PLAY = Path(__file__).resolve().parent / "play.py"
VERBS = {"EXAM", "OPEN", "CLOSE", "SPEAK", "TAKE", "LEAVE", "HIT", "USE", "SELF", "SAVE", "MOVE"}


def play(*c):
    return subprocess.run([sys.executable, str(PLAY), *c], capture_output=True, text=True).stdout


def text(out):
    return [l[4:] for l in out.splitlines() if l.startswith("  | ") and l[4:].strip()]


def read():
    said = []
    out = play("settle")
    for _ in range(30):
        lines = text(out)
        if lines and (not said or said[-len(lines):] != lines):
            said += lines
        if "(more)" not in out:
            break
        out = play("a", "settle")
    return out, said


def click(words):
    if words[0] == "hot":
        return f"hot {words[1]}"
    if words[0] == "row":
        return f"row {words[1]}"
    if words[0] == "exit":
        return f"exit {words[1]} {words[2]}"
    return f"click {words[0]} {words[1]}"


def main():
    for step in sys.argv[1:]:
        w = step.split()
        before, said_before = read()  # whatever the game is still saying, read through first
        if said_before:
            print("  (it said: " + " ".join(said_before) + ")")
        if w[0].upper() in VERBS:
            play("settle", f"cmd {w[0].upper()}", "wait 8")
            if len(w) > 1:
                play(click(w[1:]))
        elif w[0] in ("hot", "row", "exit") or (len(w) == 2 and w[0].isdigit()):
            play(click(w))
        elif w[0] != "read":
            play(step)
        out, said = read()
        print(f"> {step}: " + (" ".join(said) if said else "(nothing said)"))
    m = re.search(r"room (\w\w)\s+scene (\w\w)", out)
    page = re.findall(r"row (\d): (.*)", out)
    print(f"  now room {m[1]} scene {m[2]}; page {re.search(r'page: (.*)', out)[1]}: " + ", ".join(r for _, r in page))
    hots = re.findall(r"hot (\d+): x (\d+)-(\d+) y (\d+)-(\d+)", out)
    print("  hotspots: " + "  ".join(f"{i}:{x1}-{x2},{y1}-{y2}" for i, x1, x2, y1, y2 in hots))


if __name__ == "__main__":
    main()
