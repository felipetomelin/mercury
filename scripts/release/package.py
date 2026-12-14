#!/usr/bin/env python3
"""Package one Mercury binary into the release assets.

Unix targets produce:
  mercury-<version>-<key>.tar.gz   mercury, LICENSE, NOTICE, THIRD-PARTY-NOTICES/
  mercury-<key>                    raw binary (what `mercury update` downloads)
Windows is not a published target (docs/adr/0004-distribuicao-por-binarios.md).
`zip-extras` is kept for when it returns: it appends LICENSE and NOTICE to the
ConPTY zip built by scripts/package_windows_conpty.py.
"""
from __future__ import annotations

import argparse
import gzip
import io
import json
import shutil
import stat
import tarfile
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
TARGETS = ROOT / "scripts" / "release" / "targets.json"
# (source in repo, destination inside the archive)
NOTICE_FILES = [
    ("LICENSE", "LICENSE"),
    ("NOTICE", "NOTICE"),
    ("vendor/portable-pty/LICENSE.md", "THIRD-PARTY-NOTICES/portable-pty-LICENSE.md"),
]
ZIP_EXTRA_FILES = [("LICENSE", "LICENSE"), ("NOTICE", "NOTICE")]


def load_targets(path: Path = TARGETS) -> list[dict]:
    return json.loads(path.read_text(encoding="utf-8"))["include"]


def tarball_name(version: str, key: str) -> str:
    return f"mercury-{version}-{key}.tar.gz"


def raw_name(key: str, ext: str = "") -> str:
    return f"mercury-{key}{ext}"


def package_unix(binary: Path, version: str, key: str, out_dir: Path, root: Path = ROOT) -> tuple[Path, Path]:
    if not binary.is_file():
        raise SystemExit(f"binary not found: {binary}")
    out_dir.mkdir(parents=True, exist_ok=True)
    prefix = f"mercury-{version}-{key}"
    tar_path = out_dir / tarball_name(version, key)

    def add(tar: tarfile.TarFile, name: str, data: bytes, mode: int) -> None:
        info = tarfile.TarInfo(f"{prefix}/{name}")
        info.size = len(data)
        info.mode = mode
        info.mtime = 0  # reproducible
        info.uid = info.gid = 0
        info.uname = info.gname = ""
        tar.addfile(info, io.BytesIO(data))

    with open(tar_path, "wb") as raw, gzip.GzipFile(fileobj=raw, mode="wb", mtime=0, compresslevel=9) as gz:
        with tarfile.open(fileobj=gz, mode="w", format=tarfile.PAX_FORMAT) as tar:
            add(tar, "mercury", binary.read_bytes(), 0o755)
            for src, dst in NOTICE_FILES:
                add(tar, dst, (root / src).read_bytes(), 0o644)

    raw_path = out_dir / raw_name(key)
    shutil.copyfile(binary, raw_path)
    raw_path.chmod(raw_path.stat().st_mode | stat.S_IXUSR | stat.S_IXGRP | stat.S_IXOTH)
    return tar_path, raw_path


def zip_extras(archive: Path, root: Path = ROOT) -> None:
    with zipfile.ZipFile(archive, "a", compression=zipfile.ZIP_DEFLATED) as zf:
        existing = set(zf.namelist())
        for src, dst in ZIP_EXTRA_FILES:
            if dst in existing:
                continue
            zf.write(root / src, dst)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="cmd", required=True)
    unix = sub.add_parser("unix")
    unix.add_argument("--binary", type=Path, required=True)
    unix.add_argument("--version", required=True)
    unix.add_argument("--key", required=True)
    unix.add_argument("--out-dir", type=Path, required=True)
    extras = sub.add_parser("zip-extras")
    extras.add_argument("--archive", type=Path, required=True)
    args = parser.parse_args()
    if args.cmd == "unix":
        for path in package_unix(args.binary, args.version, args.key, args.out_dir):
            print(path)
    else:
        zip_extras(args.archive)
        print(args.archive)


if __name__ == "__main__":
    main()
