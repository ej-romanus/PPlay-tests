#!/usr/bin/env python3
"""Runs a command when this Mac has room for it: two builds or tests of PPlay at the same time, and the others wait.

    scripts/turn.py xcodebuild test -project PPlay.xcodeproj ...
    scripts/turn.py --alone xcodebuild test ...     what measures speed, with nothing beside it

All copies of the project on this Mac take turns. test.sh, package.sh and package-mac.sh do it by themselves. Automatic
updates don't wait, but take a turn when one is free. The wait can be long, so give the command enough time or run it in the
background. With more than two or three at once, a Mac with 8 cores and 16 GB does nothing but swap, and every one takes longer.
"""
import contextlib
import fcntl
import os
import pathlib
import signal
import subprocess
import sys
import time

LOCK = pathlib.Path(os.environ.get("PPLAY_TURN_FILE", pathlib.Path.home() / "Library/Caches/PPlay-turn"))
# The first is the one that older copies of this script know.
LOCKS = [LOCK, LOCK.with_name(LOCK.name + "-2")]
# Who waits first holds this one, and only then looks for a turn. So nobody gets in between.
QUEUE = LOCK.with_name(LOCK.name + "-queue")


@contextlib.contextmanager
def turn(what, wait=True, alone=False):
    """macOS gives the turns back when this program ends, however it ends. What it starts doesn't get hold of the files."""
    LOCK.parent.mkdir(parents=True, exist_ok=True)
    files, mine, told = [open(lock, "a+") for lock in LOCKS], [], False
    queue = open(QUEUE, "a+")

    def tell():
        nonlocal told
        if not told:
            told = True
            print("Waiting for a turn after: " + ", ".join(read(file) for file in files if file not in mine), file=sys.stderr, flush=True)

    try:
        while wait and not take(queue):
            tell()
            time.sleep(1)
        while True:
            for file in files:
                if file not in mine and take(file):
                    mine.append(file)
                    file.truncate(0)
                    file.write(f"{what}\n")
                    file.flush()
                    if not alone:
                        break
            if len(mine) == (len(files) if alone else 1) or not wait:
                break
            tell()
            time.sleep(1)
        queue.close()
        yield bool(mine)
    finally:
        for file in [*files, queue]:
            file.close()


def take(file):
    try:
        fcntl.flock(file, fcntl.LOCK_EX | fcntl.LOCK_NB)
        return True
    except BlockingIOError:
        return False


def read(file):
    file.seek(0)
    return file.read().strip()


def main(command):
    alone = command[0] == "--alone"
    command = command[alone:]
    if not command:
        sys.exit(__doc__)
    if os.environ.get("PPLAY_TURN"):  # It is this one's turn already.
        os.execvp(command[0], command)
    with turn(f"{pathlib.Path.cwd()}: {' '.join(command)[:200]}", alone=alone):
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
