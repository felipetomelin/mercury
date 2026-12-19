#!/usr/bin/env python3
"""Sign exact Mercury catalog bytes using owner-provisioned Ed25519 PEM (OpenSSL 3)."""
from __future__ import annotations


import argparse
import base64
import json
import os
from pathlib import Path
import subprocess
import tempfile
import time

MAX_BYTES = 256 * 1024
MAX_LIFETIME = 31 * 86400
ED25519_SPKI = bytes.fromhex("302a300506032b6570032100")


def sign_catalog(catalog: bytes, key: Path, epoch: int, version: int,
                 issued: int, expires: int, openssl: str = "openssl") -> dict:
    for name, value in (("epoch", epoch), ("version", version), ("issued", issued), ("expires", expires)):
        if type(value) is not int or not 0 <= value < 2**64:
            raise ValueError(f"{name} must be a u64")
    if epoch < 1 or version < 1 or not 0 < expires - issued <= MAX_LIFETIME:
        raise ValueError("epoch/version must be positive; validity must be 1..2678400 seconds")
    if len(catalog) > MAX_BYTES:
        raise ValueError("catalog exceeds 256 KiB")
    catalog.decode("utf-8", errors="strict")
    if os.name == "posix" and key.stat().st_mode & 0o077:
        raise ValueError("private key must not have group/other permissions (chmod 600)")
    public = subprocess.run([openssl, "pkey", "-in", str(key), "-pubout", "-outform", "DER"],
                            check=True, capture_output=True).stdout
    if len(public) != len(ED25519_SPKI) + 32 or not public.startswith(ED25519_SPKI):
        raise ValueError("only Ed25519 keys are supported")
    canonical = f"mercury-agent-catalog-v1\n{epoch}\n{version}\n{issued}\n{expires}\n".encode("ascii") + catalog
    with tempfile.TemporaryDirectory(prefix="mercury-catalog-sign-") as tmp:
        message = Path(tmp) / "canonical.bin"
        message.write_bytes(canonical)
        signature = subprocess.run([openssl, "pkeyutl", "-sign", "-rawin", "-inkey", str(key),
                                    "-in", str(message)], check=True, capture_output=True).stdout
    if len(signature) != 64:
        raise ValueError("OpenSSL did not return an Ed25519 signature")
    return {"schema_version": 1, "epoch": epoch, "version": version, "issued": issued,
            "expires": expires, "signature": base64.b64encode(signature).decode("ascii")}


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--catalog", type=Path, required=True)
    key = parser.add_mutually_exclusive_group(required=True)
    key.add_argument("--key-file", type=Path)
    key.add_argument("--key-env", help="environment variable NAME, never the private key itself")
    parser.add_argument("--epoch", type=int, required=True)
    parser.add_argument("--version", type=int, required=True)
    parser.add_argument("--issued", type=int, default=None)
    parser.add_argument("--expires", type=int, default=None, help="Unix seconds; default issued + 7 days")
    parser.add_argument("--openssl", default="openssl", help="OpenSSL 3 executable")
    args = parser.parse_args()
    issued = args.issued if args.issued is not None else int(time.time())
    expires = args.expires if args.expires is not None else issued + 7 * 86400
    with tempfile.TemporaryDirectory(prefix="mercury-catalog-key-") as tmp:
        path = args.key_file
        if args.key_env:
            # Remove the PEM from OpenSSL's inherited environment. The private
            # copy is a 0600 file under a private temporary directory.
            secret = os.environ.pop(args.key_env, None)
            if not secret:
                raise ValueError("required signing environment variable is empty")
            path = Path(tmp) / "key.pem"
            fd = os.open(path, os.O_CREAT | os.O_EXCL | os.O_WRONLY, 0o600)
            with os.fdopen(fd, "w", encoding="ascii") as handle:
                handle.write(secret)
            del secret
        envelope = sign_catalog(args.catalog.read_bytes(), path, args.epoch, args.version,
                                issued, expires, args.openssl)
    output = args.catalog.with_name(args.catalog.name + ".sig")
    output.write_text(json.dumps(envelope, indent=2) + "\n", encoding="utf-8")
    print(output)


if __name__ == "__main__":
    try:
        main()
    except (ValueError, OSError, subprocess.CalledProcessError) as error:
        # Never dump subprocess inputs/environment/private PEM into CI logs.
        raise SystemExit(f"catalog signing failed: {type(error).__name__}") from None
