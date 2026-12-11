#!/usr/bin/env python3
"""SHA256SUMS and latest.json generation from real release files.

`sums`      writes SHA256SUMS for every file in a directory (sha256sum format).
`manifest`  writes latest.json in the schema src/update.rs parses: raw binaries
            for unix keys, a zip for windows, hashes copied from SHA256SUMS.
`catalog`   writes the agent-detection catalog as flat release assets
            (agent-detection-index.toml with a sha256 per entry, plus
            agent-detection-<file>.toml); latest.json pins the index sha256.
`formula`   renders packaging/homebrew/mercury.rb.in from SHA256SUMS.
The updater feed base is a single parameter (--asset-base-url); the default is
the GitHub Releases download URL of the tag, never a third-party domain.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from package import ROOT, load_targets, raw_name, tarball_name  # noqa: E402

DEFAULT_REPO = "felipetomelin/mercury"
SHA_RE = re.compile(r"^[0-9a-f]{64}$")
CATALOG_SRC = ROOT / "distribution" / "agent-detection"
CATALOG_PREFIX = "agent-detection-"
CATALOG_INDEX = f"{CATALOG_PREFIX}index.toml"


def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1 << 20), b""):
            digest.update(chunk)
    return digest.hexdigest()


def write_sums(directory: Path, output: str = "SHA256SUMS") -> Path:
    lines = [
        f"{sha256_file(p)}  {p.name}"
        for p in sorted(directory.iterdir())
        if p.is_file() and p.name not in (output, "latest.json")
    ]
    if not lines:
        raise SystemExit(f"no files to checksum in {directory}")
    target = directory / output
    target.write_text("\n".join(lines) + "\n", encoding="utf-8")
    return target


def read_sums(path: Path) -> dict[str, str]:
    sums: dict[str, str] = {}
    for line in path.read_text(encoding="utf-8").splitlines():
        if not line.strip():
            continue
        digest, _, name = line.partition("  ")
        if not SHA_RE.match(digest) or not name or "/" in name:
            raise ValueError(f"malformed SHA256SUMS line: {line!r}")
        sums[name] = digest
    return sums


def build_catalog(src: Path, out: Path) -> Path:
    """Copy index.toml + manifests as flat assets; add sha256 to every entry."""
    index = (src / "index.toml").read_text(encoding="utf-8")
    entries = re.findall(r'^path = "([^"]+)"$', index, flags=re.M)
    if not entries:
        raise SystemExit(f"no catalog entries in {src / 'index.toml'}")
    for rel in entries:
        if "/" in rel or ".." in rel:
            raise SystemExit(f"unsafe catalog path {rel!r}")
        data = (src / rel).read_bytes()
        (out / f"{CATALOG_PREFIX}{rel}").write_bytes(data)
        index = index.replace(
            f'path = "{rel}"',
            f'path = "{CATALOG_PREFIX}{rel}"\nsha256 = "{hashlib.sha256(data).hexdigest()}"',
        )
    target = out / CATALOG_INDEX
    target.write_text(index, encoding="utf-8")
    return target


def asset_name(target: dict) -> str:
    # windows asset is the zip with the ConPTY bundle, unix is the raw binary
    return f"mercury-{target['key']}.zip" if target["ext"] == ".exe" else raw_name(target["key"])


def build_manifest(version: str, notes: str, sums: dict[str, str], asset_base_url: str,
                   protocol: int, endpoint_generation: int, targets: list[dict]) -> dict:
    catalog_sha = sums.get(CATALOG_INDEX)
    if catalog_sha is None:
        raise ValueError(f"{CATALOG_INDEX} missing from SHA256SUMS (run the catalog step first)")
    if not notes.strip():
        raise ValueError("release notes must not be empty (the updater rejects empty notes)")
    base = asset_base_url.rstrip("/")
    assets: dict[str, str] = {}
    hashes: dict[str, str] = {}
    for target in targets:
        name = asset_name(target)
        if name not in sums:
            raise ValueError(f"{name} missing from SHA256SUMS (matrix target {target['key']})")
        assets[target["key"]] = f"{base}/{name}"
        hashes[target["key"]] = sums[name]
    return {
        "version": version,
        "protocol": protocol,
        "endpoint_generation": endpoint_generation,
        "notes": notes,
        "assets": assets,
        "sha256": hashes,
        "announcement": None,
        "agent_detection": {"sha256": catalog_sha},
        "releases": {version: {"notes": notes, "announcement": None, "assets": assets, "sha256": hashes}},
    }


def source_constant(path: str, name: str) -> int:
    text = (ROOT / path).read_text(encoding="utf-8")
    match = re.search(rf"\bconst {name}: u32 = (\d+);", text)
    if not match:
        raise SystemExit(f"{name} not found in {path}")
    return int(match.group(1))


def render_formula(template: str, version: str, repo: str, sums: dict[str, str], license_id: str) -> str:
    out = template.replace("@VERSION@", version).replace("@REPO@", repo).replace("@LICENSE@", license_id)
    for key in ("macos-aarch64", "macos-x86_64", "linux-x86_64", "linux-aarch64"):
        name = tarball_name(version, key)
        if name not in sums:
            raise ValueError(f"{name} missing from SHA256SUMS")
        out = out.replace(f"@SHA256_{key.upper().replace('-', '_')}@", sums[name])
    leftover = re.findall(r"@[A-Z0-9_]+@", out)
    if leftover:
        raise ValueError(f"unresolved placeholders: {leftover}")
    return out


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="cmd", required=True)
    s = sub.add_parser("sums")
    s.add_argument("--dir", type=Path, required=True)
    c = sub.add_parser("catalog")
    c.add_argument("--dir", type=Path, required=True)
    c.add_argument("--src", type=Path, default=CATALOG_SRC)
    m = sub.add_parser("manifest")
    m.add_argument("--dir", type=Path, required=True)
    m.add_argument("--version", required=True)
    m.add_argument("--notes-file", type=Path, required=True)
    m.add_argument("--repo", default=DEFAULT_REPO)
    m.add_argument("--asset-base-url", help="default: https://github.com/<repo>/releases/download/v<version>")
    m.add_argument("--targets", type=Path)
    f = sub.add_parser("formula")
    f.add_argument("--sums", type=Path, required=True)
    f.add_argument("--version", required=True)
    f.add_argument("--repo", default=DEFAULT_REPO)
    f.add_argument("--template", type=Path, default=ROOT / "packaging/homebrew/mercury.rb.in")
    f.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()

    if args.cmd == "sums":
        print(write_sums(args.dir))
    elif args.cmd == "catalog":
        print(build_catalog(args.src, args.dir))
    elif args.cmd == "manifest":
        base = args.asset_base_url or f"https://github.com/{args.repo}/releases/download/v{args.version}"
        targets = load_targets(args.targets) if args.targets else load_targets()
        manifest = build_manifest(
            args.version,
            args.notes_file.read_text(encoding="utf-8").strip(),
            read_sums(args.dir / "SHA256SUMS"),
            base,
            source_constant("src/protocol/wire.rs", "PROTOCOL_VERSION"),
            source_constant("src/protocol/endpoint.rs", "ENDPOINT_PROTOCOL_GENERATION"),
            targets,
        )
        out = args.dir / "latest.json"
        out.write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
        print(out)
    else:
        sums = read_sums(args.sums)
        text = render_formula(args.template.read_text(encoding="utf-8"), args.version, args.repo, sums, "Apache-2.0")
        args.output.write_text(text, encoding="utf-8")
        print(args.output)


if __name__ == "__main__":
    main()
