#!/usr/bin/env python3
"""Unpacks a local-server-{platform}.zip and starts it the way the desktop client does.

Writes the init line, waits for the ready line, sends shutdown and expects exit status 0, all
within a minute. Runs only on the platform the bundle is built for.

  tools/local-server-dist/smoke.py target/local-server/local-server-linux-x64.zip
"""

import json
import os
import pathlib
import secrets
import stat
import subprocess
import sys
import tempfile
import zipfile

LIMIT_SECONDS = 60


def main() -> int:
    archive = pathlib.Path(sys.argv[1]).resolve()
    with tempfile.TemporaryDirectory() as scratch:
        scratch = pathlib.Path(scratch)
        with zipfile.ZipFile(archive) as bundle:
            bundle.extractall(scratch)
        root = scratch / "local-server"
        executable = root / ("ac-game.exe" if os.name == "nt" else "ac-game")
        # The client restores the execute bit too: not every unzip keeps it.
        executable.chmod(executable.stat().st_mode | stat.S_IXUSR)
        print("VERSION", (root / "VERSION").read_text(encoding="utf-8").strip())

        static_data = scratch / "static.json"
        static_data.write_text(
            json.dumps({"schemaVersion": 1, "staticVersion": "smoke", "tables": {}}),
            encoding="utf-8",
        )
        init = {
            "type": "init",
            "token": secrets.token_hex(32),
            "dataDir": str(scratch / "data"),
            "staticDataPath": str(static_data),
        }
        process = subprocess.Popen(
            [str(executable), "--spring.profiles.active=local"],
            cwd=root,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
        )
        try:
            process.stdin.write((json.dumps(init) + "\n").encode("utf-8"))
            process.stdin.flush()
            ready = json.loads(process.stdout.readline())
            print("ready", ready)
            if ready.get("type") != "ready" or ready.get("staticVersion") != "smoke":
                return 1
            process.stdin.write(b'{"type":"shutdown"}\n')
            process.stdin.flush()
            status = process.wait(timeout=LIMIT_SECONDS)
            print("exit", status)
            return 0 if status == 0 else 1
        finally:
            if process.poll() is None:
                process.kill()
                process.wait()


if __name__ == "__main__":
    sys.exit(main())
