"""Offline execution tests for the actual workflow shell blocks (stdlib only).

ZIG_TEST_REV=HEAD tests the baseline without changing the checkout.
ZIG_TEST_ARCHIVE optionally supplies a real pinned archive for a positive smoke.
Downloads and extraction/execution are instrumented; hashes use real host tools.
"""
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
WORKFLOWS = ("release.yml", "session-restore.yml")
PLATFORMS = [(t["zig_arch"], t["zig_os"]) for t in json.loads(
    (ROOT / "scripts/release/targets.json").read_text())["include"]]


def install_block(workflow):
    path = f".github/workflows/{workflow}"
    rev = os.environ.get("ZIG_TEST_REV")
    text = (subprocess.check_output(["git", "show", f"{rev}:{path}"], cwd=ROOT,
                                    text=True) if rev else (ROOT / path).read_text())
    step = text.split("      - name: Install Zig", 1)[1]
    lines = step.split("        run: |\n", 1)[1].splitlines()
    block = []
    for line in lines:
        if line and not line.startswith("          "):
            break
        block.append(line[10:])
    if not block:
        raise AssertionError("missing Zig install shell block")
    return "\n".join(block) + "\n"


class ZigIntegrityTest(unittest.TestCase):
    def run_install(self, workflow, arch, system, payload=b"corrupt archive", trusted=False,
                    fallback=False):
        block = install_block(workflow)
        if trusted:
            # Synthetic approved fixture: change only expected digests, not control flow.
            block = re.sub(r"expected=[0-9a-f]{64}",
                           "expected=" + hashlib.sha256(payload).hexdigest(), block)
        with tempfile.TemporaryDirectory(prefix="zig-integrity-") as tmp:
            root = Path(tmp)
            tools = root / "bin"
            tools.mkdir()
            fixture = root / "fixture"
            fixture.write_bytes(payload)
            events = root / "events"
            env_file = root / "env"
            folder = f"zig-{arch}-{system}-0.16.0"
            # Only controlled commands are on PATH: network can never be reached.
            def tool(name, source):
                p = tools / name
                p.write_text(f"#!{sys.executable}\n" + source)
                p.chmod(0o700)
            tool("curl", "import os,sys,shutil\nfrom pathlib import Path\n"
                 "Path(os.environ['EVENTS']).open('a').write('download\\n')\n"
                 "shutil.copyfile(os.environ['FIXTURE'], sys.argv[sys.argv.index('--output')+1])\n")
            tool("uname", "import os,sys\nprint(os.environ['TEST_OS'] if sys.argv[1]=='-s' else os.environ['TEST_ARCH'])\n")
            tool("tar", "import os\nfrom pathlib import Path\n"
                 "Path(os.environ['EVENTS']).open('a').write('extract\\n')\n"
                 "p=Path(os.environ['RUNNER_TEMP'])/os.environ['ZIG_FOLDER']/'zig'\n"
                 "p.parent.mkdir(parents=True,exist_ok=True)\n"
                 "p.write_text('#!/bin/sh\\nprintf \\\"execute\\\\n\\\" >> \\\"$EVENTS\\\"\\necho 0.16.0\\n')\n"
                 "p.chmod(0o700)\n")
            for name in (("shasum", "cut") if fallback else ("sha256sum", "cut")):
                target = shutil.which(name)
                assert target is not None, f"required local hash tool: {name}"
                (tools / name).symlink_to(target)
            env = dict(os.environ, PATH=str(tools), RUNNER_TEMP=tmp,
                       GITHUB_ENV=str(env_file), ZIG_FOLDER=folder, ZIG_EXT="tar.xz",
                       ZIG_VERSION="0.16.0", EVENTS=str(events), FIXTURE=str(fixture),
                       TEST_OS={"macos": "Darwin", "linux": "Linux"}.get(system, system),
                       TEST_ARCH=arch)
            result = subprocess.run(["/bin/bash", "--noprofile", "--norc", "-e",
                                     "-o", "pipefail", "-c", block], env=env,
                                    capture_output=True, text=True, timeout=30)
            return result, events.read_text().splitlines() if events.exists() else [], (
                env_file.read_text() if env_file.exists() else "")

    def test_corrupt_archive_stops_before_extraction_and_execution(self):
        for workflow in WORKFLOWS:
            for arch, system in PLATFORMS:
                for fallback in (False, True):
                    with self.subTest(workflow=workflow, arch=arch, system=system, fallback=fallback):
                        result, events, exports = self.run_install(workflow, arch, system,
                                                                  fallback=fallback)
                        self.assertNotEqual(result.returncode, 0)
                        self.assertEqual(events, ["download"], result.stderr)
                        self.assertIn("checksum mismatch", result.stderr)
                        self.assertEqual(exports, "")

    def test_unknown_platform_stops_before_download(self):
        for workflow in WORKFLOWS:
            with self.subTest(workflow=workflow):
                result, events, exports = self.run_install(workflow, "riscv64", "linux")
                self.assertNotEqual(result.returncode, 0)
                self.assertEqual(events, [], result.stderr)
                self.assertEqual(exports, "")

    def test_approved_fixture_reaches_extraction_and_exports(self):
        for workflow in WORKFLOWS:
            for arch, system in PLATFORMS:
                for fallback in (False, True):
                    with self.subTest(workflow=workflow, arch=arch, system=system, fallback=fallback):
                        result, events, exports = self.run_install(
                            workflow, arch, system, b"approved fixture", trusted=True,
                            fallback=fallback)
                        self.assertEqual(result.returncode, 0, result.stderr)
                        self.assertEqual(events, ["download", "extract", "execute"]
                                         if workflow == "release.yml" else ["download", "extract"])
                        self.assertIn(f"/zig-{arch}-{system}-0.16.0/zig", exports)
                        self.assertIn("ZIG_GLOBAL_CACHE_DIR=", exports)

    @unittest.skipUnless(os.environ.get("ZIG_TEST_ARCHIVE"), "optional local real archive")
    def test_real_archive_matches_unmodified_pins(self):
        import tarfile
        archive = Path(os.environ["ZIG_TEST_ARCHIVE"])
        with tarfile.open(archive) as tf:
            member = tf.next()
            assert member is not None
            folder = member.name.split("/")[0]
        match = re.fullmatch(r"zig-(aarch64|x86_64)-(macos|linux)-0\.16\.0", folder)
        assert match is not None
        arch, system = match.groups()
        payload = archive.read_bytes()
        damaged = bytes([payload[0] ^ 1]) + payload[1:]
        for workflow in WORKFLOWS:
            for fallback in (False, True):
                with self.subTest(workflow=workflow, fallback=fallback):
                    result, events, exports = self.run_install(
                        workflow, arch, system, payload, fallback=fallback)
                    self.assertEqual(result.returncode, 0, result.stderr)
                    self.assertIn("extract", events)
                    self.assertIn("ZIG=", exports)
                    result, events, exports = self.run_install(
                        workflow, arch, system, damaged, fallback=fallback)
                    self.assertNotEqual(result.returncode, 0)
                    self.assertEqual(events, ["download"])
                    self.assertIn("checksum mismatch", result.stderr)
                    self.assertEqual(exports, "")


if __name__ == "__main__":
    unittest.main()
