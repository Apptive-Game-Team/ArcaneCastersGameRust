#!/usr/bin/env python3
"""Packs the server bundle the desktop client downloads and runs as its child process.

Root plan, local hosting contracts, section 4. One zip per platform, the same file names the Java
server's localServerDist task produces:

  local-server-{platform}.zip
    local-server/
      VERSION       the game server version, one line
      ac-game       the native server (ac-game.exe on Windows); no JRE is needed
  local-server-{platform}.zip.sha256   the zip's sha256 as one line of hex

The client starts local-server/ac-game --spring.profiles.active=local with local-server/ as its
working directory, where the Java bundle ran jre/bin/java -jar local-server.jar.

  tools/local-server-dist/package.py --platform linux-x64 \
      --binary target/release/ac-game --out target/local-server
"""

import argparse
import hashlib
import pathlib
import struct
import sys
import tomllib
import zipfile

WINDOWS_MACHINES = {"windows-x64": 0x8664, "windows-arm64": 0xAA64}
PLATFORMS = (*WINDOWS_MACHINES, "macos-arm64", "linux-x64")
ROOT = pathlib.Path(__file__).resolve().parents[2]
# Fixed entry times, so the same binary always gives the same zip.
ZIP_TIME = (1980, 1, 1, 0, 0, 0)


def workspace_version() -> str:
    with open(ROOT / "Cargo.toml", "rb") as manifest:
        return tomllib.load(manifest)["workspace"]["package"]["version"]


def entry(name: str, mode: int) -> zipfile.ZipInfo:
    info = zipfile.ZipInfo(name, ZIP_TIME)
    info.compress_type = zipfile.ZIP_DEFLATED
    # Unix permissions in the high bits, so an unzip that honours them keeps ac-game executable.
    info.external_attr = (0o100000 | mode) << 16
    info.create_system = 3
    return info


def has_arm64_signature(binary: bytes) -> bool:
    # ARM64 Mach-O 실행 파일은 코드 서명이 있어야 Apple Silicon에서 시작할 수 있다.
    if len(binary) < 32 or binary[:8] != bytes.fromhex("cffaedfe 0c000001"):
        return False
    kind, count, size = struct.unpack_from("<III", binary, 12)
    end = 32 + size
    if kind != 2 or end > len(binary):
        return False
    offset = 32
    for _ in range(count):
        if offset + 8 > end:
            return False
        command, length = struct.unpack_from("<II", binary, offset)
        if length < 8 or offset + length > end:
            return False
        if command == 0x1D and length == 16:  # LC_CODE_SIGNATURE
            start, length = struct.unpack_from("<II", binary, offset + 8)
            return (start >= end and length >= 12 and start + length <= len(binary)
                    and binary[start:start + 4] == bytes.fromhex("fade0cc0"))
        offset += length
    return False


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--platform", choices=PLATFORMS, required=True)
    parser.add_argument("--binary", type=pathlib.Path, required=True)
    parser.add_argument("--out", type=pathlib.Path, required=True)
    parser.add_argument("--print-version", action="store_true",
                        help="print the workspace version and exit")
    if "--print-version" in sys.argv:
        print(workspace_version())
        return 0
    arguments = parser.parse_args()

    if not arguments.binary.is_file():
        print(f"{arguments.binary} is not a file", file=sys.stderr)
        return 1
    binary = arguments.binary.read_bytes()
    if arguments.platform in WINDOWS_MACHINES:
        # Windows ARM의 x64 에뮬레이션에서는 실행 검사만으로 잘못된 패키지를 구분할 수 없다.
        offset = int.from_bytes(binary[60:64], "little")
        expected = WINDOWS_MACHINES[arguments.platform]
        if (binary[:2] != b"MZ" or offset < 64 or
                binary[offset:offset + 6] != b"PE\0\0" + expected.to_bytes(2, "little")):
            print(f"Unexpected PE architecture for {arguments.platform}", file=sys.stderr)
            return 1
    if arguments.platform == "macos-arm64" and not has_arm64_signature(binary):
        print("Expected an ARM64 Mach-O executable with a signature", file=sys.stderr)
        return 1
    version = workspace_version()
    arguments.out.mkdir(parents=True, exist_ok=True)
    (arguments.out / "VERSION").write_text(version + "\n", encoding="utf-8")

    executable = "ac-game.exe" if arguments.platform.startswith("windows") else "ac-game"
    archive = arguments.out / f"local-server-{arguments.platform}.zip"
    with zipfile.ZipFile(archive, "w") as bundle:
        bundle.writestr(entry("local-server/VERSION", 0o644), version + "\n")
        bundle.writestr(entry(f"local-server/{executable}", 0o755), binary)

    digest = hashlib.sha256(archive.read_bytes()).hexdigest()
    pathlib.Path(f"{archive}.sha256").write_text(digest + "\n", encoding="utf-8")
    print(f"{archive} {digest}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
