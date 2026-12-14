import hashlib
import json
import sys
import tarfile
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import manifest as M  # noqa: E402
import package as P  # noqa: E402

VERSION = "1.2.3"


def make_dist(directory: Path, targets, catalog=True):
    if catalog:
        M.build_catalog(M.CATALOG_SRC, directory)
    for t in targets:
        directory.joinpath(M.asset_name(t)).write_bytes(t["key"].encode())
        if t["ext"] == "":
            directory.joinpath(P.tarball_name(VERSION, t["key"])).write_bytes(b"tar" + t["key"].encode())


class ReleaseScriptsTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.dir = Path(self.tmp.name)
        self.targets = P.load_targets()

    def tearDown(self):
        self.tmp.cleanup()

    def test_matrix_covers_updater_keys(self):
        self.assertEqual(
            {t["key"] for t in self.targets},
            {"linux-x86_64", "linux-aarch64", "macos-x86_64", "macos-aarch64"},
        )

    def test_matrix_has_no_windows_target(self):
        for t in self.targets:
            self.assertNotIn("windows", t["key"])
            self.assertNotIn("msvc", t["rust_target"])
            self.assertNotEqual(t["ext"], ".exe")

    def test_sums_and_manifest_use_real_hashes(self):
        make_dist(self.dir, self.targets)
        M.write_sums(self.dir)
        sums = M.read_sums(self.dir / "SHA256SUMS")
        self.assertEqual(sums["mercury-macos-aarch64"], hashlib.sha256(b"macos-aarch64").hexdigest())
        m = M.build_manifest(VERSION, "notes", sums, "https://example.test/dl", 23, 1, self.targets)
        self.assertEqual(m["sha256"]["linux-x86_64"], hashlib.sha256(b"linux-x86_64").hexdigest())
        self.assertNotIn("windows-x86_64", m["assets"])
        self.assertNotIn("windows-x86_64", m["sha256"])
        self.assertEqual(m["assets"]["macos-x86_64"], "https://example.test/dl/mercury-macos-x86_64")
        self.assertEqual(m["releases"][VERSION]["sha256"], m["sha256"])
        self.assertNotIn("mercury.dev", json.dumps(m))

    def test_catalog_assets_are_pinned_and_not_on_mercury_dev(self):
        make_dist(self.dir, self.targets)
        M.write_sums(self.dir)
        sums = M.read_sums(self.dir / "SHA256SUMS")
        index = (self.dir / "agent-detection-index.toml").read_text()
        self.assertNotIn("mercury.dev", index)
        for line in index.splitlines():
            if line.startswith("path = "):
                name = line.split('"')[1]
                self.assertTrue(name.startswith("agent-detection-"))
                self.assertIn(name, sums)
        self.assertEqual(index.count("sha256 = "), index.count("[[agents]]"))
        m = M.build_manifest(VERSION, "n", sums, "https://example.test/dl", 1, 1, self.targets)
        self.assertEqual(m["agent_detection"]["sha256"], sums["agent-detection-index.toml"])
        self.assertEqual(sums["agent-detection-index.toml"], hashlib.sha256(index.encode()).hexdigest())

    def test_manifest_requires_catalog_in_sums(self):
        make_dist(self.dir, self.targets, catalog=False)
        M.write_sums(self.dir)
        with self.assertRaises(ValueError):
            M.build_manifest(VERSION, "n", M.read_sums(self.dir / "SHA256SUMS"), "https://x", 1, 1, self.targets)

    def test_manifest_fails_on_missing_asset_or_empty_notes(self):
        make_dist(self.dir, self.targets[:2])
        M.write_sums(self.dir)
        sums = M.read_sums(self.dir / "SHA256SUMS")
        with self.assertRaises(ValueError):
            M.build_manifest(VERSION, "n", sums, "https://x", 1, 1, self.targets)
        with self.assertRaises(ValueError):
            M.build_manifest(VERSION, " ", sums, "https://x", 1, 1, self.targets[:2])

    def test_read_sums_rejects_malformed(self):
        bad = self.dir / "S"
        bad.write_text("nothex  file\n")
        with self.assertRaises(ValueError):
            M.read_sums(bad)

    def test_formula_renders_all_hashes(self):
        make_dist(self.dir, self.targets)
        M.write_sums(self.dir)
        sums = M.read_sums(self.dir / "SHA256SUMS")
        tpl = (P.ROOT / "packaging/homebrew/mercury.rb.in").read_text()
        out = M.render_formula(tpl, VERSION, "felipetomelin/mercury", sums, "Apache-2.0")
        self.assertNotRegex(out, r"@[A-Z0-9_]+@")
        self.assertIn(sums[P.tarball_name(VERSION, "linux-aarch64")], out)
        self.assertIn(f"v{VERSION}/mercury-{VERSION}-macos-aarch64.tar.gz", out)
        sums.pop(P.tarball_name(VERSION, "linux-x86_64"))
        with self.assertRaises(ValueError):
            M.render_formula(tpl, VERSION, "r", sums, "Apache-2.0")

    def test_unix_package_layout_and_reproducible(self):
        binary = self.dir / "mercury"
        binary.write_bytes(b"\x7fELFfake")
        a, _ = P.package_unix(binary, VERSION, "linux-x86_64", self.dir / "a")
        b, _ = P.package_unix(binary, VERSION, "linux-x86_64", self.dir / "b")
        self.assertEqual(a.read_bytes(), b.read_bytes())
        with tarfile.open(a) as tar:
            names = tar.getnames()
            self.assertIn(f"mercury-{VERSION}-linux-x86_64/LICENSE", names)
            self.assertIn(f"mercury-{VERSION}-linux-x86_64/NOTICE", names)
            self.assertEqual(tar.getmember(f"mercury-{VERSION}-linux-x86_64/mercury").mode, 0o755)

    def test_source_constants_are_found(self):
        self.assertIsInstance(M.source_constant("src/protocol/wire.rs", "PROTOCOL_VERSION"), int)


if __name__ == "__main__":
    unittest.main()
