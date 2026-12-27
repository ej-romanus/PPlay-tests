#!/usr/bin/env python3
"""Runs a command when nothing else of PPlay is building or testing on this Mac, and waits for that if needed.

    scripts/turn.py xcodebuild test -project PPlay.xcodeproj ...

All copies of the project on this Mac take turns. test.sh, package.sh and package-mac.sh do it by themselves. Automatic
updates don't wait. The wait can be long, so give the command enough time or run it in the background.
"""
import fcntl
import os
import pathlib
import signal
import subprocess
import sys

LOCK = pathlib.Path(os.environ.get("PPLAY_TURN_FILE", pathlib.Path.home() / "Library/Caches/PPlay-turn"))


def main(command):
    if os.environ.get("PPLAY_TURN"):  # It is this one's turn already.
        os.execvp(command[0], command)
    LOCK.parent.mkdir(parents=True, exist_ok=True)
    # macOS gives the turn back when this program ends, however it ends. What it starts doesn't get hold of the file.
    with open(LOCK, "a+") as lock:
        try:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            lock.seek(0)
            print(f"Waiting for a turn after: {lock.read().strip()}", file=sys.stderr, flush=True)
            fcntl.flock(lock, fcntl.LOCK_EX)
        lock.truncate(0)
        lock.write(f"{pathlib.Path.cwd()}: {' '.join(command)[:200]}\n")
        lock.flush()
        process = subprocess.Popen(command, env={**os.environ, "PPLAY_TURN": "1"})
        signal.signal(signal.SIGTERM, lambda *_: process.terminate())
        while True:
            try:
                code = process.wait()
                break
            except KeyboardInterrupt:
                pass  # The command got it too, and ends by itself.
        return 128 - code if code < 0 else code


if __name__ == "__main__":
    if not sys.argv[1:]:
        sys.exit(__doc__)
    sys.exit(main(sys.argv[1:]))
