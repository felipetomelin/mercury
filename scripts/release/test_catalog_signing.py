#!/usr/bin/env python3
"""Publisher regression tests. Only the explicitly synthetic private fixture is used."""
import base64
import importlib.util
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

HERE = Path(__file__).resolve().parent
SPEC = importlib.util.spec_from_file_location("catalog_signing", HERE / "catalog_signing.py")
assert SPEC is not None and SPEC.loader is not None
signing = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(signing)
FIXTURE = HERE.parent.parent / "tests/fixtures/catalog-signing/SYNTHETIC-ONLY-ed25519.pem"
OPENSSL = os.environ.get("OPENSSL", "openssl")


class CatalogSigningTests(unittest.TestCase):
    def test_publisher_signs_exact_cross_language_bytes(self):
        with tempfile.TemporaryDirectory() as tmp:
            tmp = Path(tmp)
            key = tmp / "SYNTHETIC-ONLY.pem"
            shutil.copyfile(FIXTURE, key)
            key.chmod(0o600)
            catalog = b"schema_version = 1\n"
            envelope = signing.sign_catalog(catalog, key, 1, 7, 100, 3700, OPENSSL)
            self.assertEqual(set(envelope), {"schema_version", "epoch", "version", "issued", "expires", "signature"})
            canonical = b"mercury-agent-catalog-v1\n1\n7\n100\n3700\n" + catalog
            (tmp / "message").write_bytes(canonical)
            (tmp / "sig").write_bytes(base64.b64decode(envelope["signature"], validate=True))
            subprocess.run([OPENSSL, "pkey", "-in", str(key), "-pubout", "-out", str(tmp / "public")], check=True, capture_output=True)
            command = [OPENSSL, "pkeyutl", "-verify", "-pubin", "-inkey", str(tmp / "public"), "-rawin", "-in", str(tmp / "message"), "-sigfile", str(tmp / "sig")]
            subprocess.run(command, check=True, capture_output=True)
            (tmp / "message").write_bytes(canonical + b"\n")
            self.assertNotEqual(subprocess.run(command, capture_output=True).returncode, 0)
            self.assertEqual(envelope, signing.sign_catalog(catalog, key, 1, 7, 100, 3700, OPENSSL))

    def test_cli_environment_key_is_removed_from_temporary_storage(self):
        with tempfile.TemporaryDirectory() as tmp:
            tmp = Path(tmp)
            scratch = tmp / "scratch"
            scratch.mkdir()
            catalog = tmp / "index.toml"
            catalog.write_bytes(b"schema_version = 1\n")
            env = dict(os.environ, TMPDIR=str(scratch), SYNTHETIC_ONLY_KEY=FIXTURE.read_text())
            result = subprocess.run([sys.executable, str(HERE / "catalog_signing.py"),
                                     "--catalog", str(catalog), "--key-env", "SYNTHETIC_ONLY_KEY",
                                     "--epoch", "1", "--version", "7", "--issued", "100", "--expires", "3700",
                                     "--openssl", OPENSSL], env=env, capture_output=True, text=True)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertNotIn("PRIVATE KEY", result.stdout + result.stderr)
            self.assertEqual(list(scratch.iterdir()), [])
            self.assertEqual(catalog.with_name("index.toml.sig").read_bytes(),
                             (FIXTURE.parent / "index.toml.sig").read_bytes())

    def test_invalid_metadata_is_rejected_before_openssl(self):
        for epoch, version, issued, expires in [(0, 1, 100, 200), (1, 0, 100, 200), (1, 1, 100, 100), (1, 1, 100, 100 + 32 * 86400), (1, 2**64, 100, 200)]:
            with self.subTest(epoch=epoch, version=version, expires=expires):
                with self.assertRaises(ValueError):
                    signing.sign_catalog(b"schema_version = 1\n", Path("missing-key"), epoch, version, issued, expires, "must-not-run")


if __name__ == "__main__":
    unittest.main()
