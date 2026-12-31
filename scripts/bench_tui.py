#!/usr/bin/env python3
"""Mide en POSIX el tiempo desde el lanzamiento hasta mostrar las 50.000 pistas."""
import errno
import fcntl
import os
from pathlib import Path
import pty
import select
import sqlite3
import struct
import subprocess
import sys
import tempfile
import termios
import time


def main():
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else "target/release/nixomusic").resolve()
    with tempfile.TemporaryDirectory() as tmp:
        data = Path(tmp)
        subprocess.run([binary, "--data-dir", data, "list"], check=True, stdout=subprocess.DEVNULL)
        with sqlite3.connect(data / "catalog.db") as db:
            db.executemany(
                """INSERT INTO track (id,path,title,title_norm,duration_secs,size_bytes,date_modified,date_added,fingerprint)
                   VALUES (?, ?, ?, ?, 30, 1200, 0, '2026-12-31T00:00:00Z', ?)""",
                ((f"bench-{i}", str(data / f"{i}.mp3"), f"Pista {i:05}", f"pista {i:05}", f"fp-{i}")
                 for i in range(50_000)),
            )
        master, slave = pty.openpty()
        fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 24, 100, 0, 0))
        env = dict(os.environ)
        env.pop("NO_COLOR", None)
        try:
            start = time.monotonic()
            with subprocess.Popen([binary, "--data-dir", data], stdin=slave, stdout=slave, stderr=slave, env=env) as child:
                body = bytearray()
                try:
                    deadline = start + 10
                    # Ratatui writes diffs, so the title can be split by cursor
                    # controls. This visible row only appears after catalog load.
                    while b"00017" not in body:
                        remaining = deadline - time.monotonic()
                        if remaining <= 0 or not select.select([master], [], [], remaining)[0]:
                            raise RuntimeError(f"El catálogo no apareció: {body[-512:]!r}")
                        try:
                            body.extend(os.read(master, 65536))
                        except OSError as exc:
                            if exc.errno == errno.EIO:
                                raise RuntimeError("El terminal se cerró antes de mostrar el catálogo") from exc
                            raise
                    elapsed = (time.monotonic() - start) * 1000
                    os.write(master, b"q")
                    if child.wait(timeout=5) != 0:
                        raise RuntimeError(f"La TUI salió con código {child.returncode}")
                finally:
                    if child.poll() is None:
                        child.kill()
            print(f"SC-005 | 50000 pistas: {elapsed:.0f} ms hasta mostrar la biblioteca (meta < 300 ms)")
        finally:
            os.close(slave)
            os.close(master)


if __name__ == "__main__":
    main()
