#!/usr/bin/env bash
# Local release smoke (macOS/Linux). Never publishes or touches the network.
#
#   scripts/release/smoke.sh [path-to-mercury-binary]
#
# Default binary: target/release/mercury, else target/debug/mercury.
# Checks: tarball layout + notices, SHA256SUMS verifies (and detects tampering),
# latest.json is real and parses with the updater's expectations, Homebrew
# formula renders (ruby -c), and `npm pack` + install resolves and runs the
# binary for THIS platform.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
BIN="${1:-}"
if [ -z "$BIN" ]; then
  for c in "$ROOT/target/release/mercury" "$ROOT/target/debug/mercury"; do
    [ -x "$c" ] && BIN="$c" && break
  done
fi
[ -x "${BIN:-}" ] || { echo "no mercury binary found; build one or pass a path" >&2; exit 2; }
BIN="$(cd "$(dirname "$BIN")" && pwd)/$(basename "$BIN")"

case "$(uname -s)-$(uname -m)" in
  Darwin-arm64) KEY=macos-aarch64; NPM=darwin-arm64 ;;
  Darwin-x86_64) KEY=macos-x86_64; NPM=darwin-x64 ;;
  Linux-x86_64) KEY=linux-x86_64; NPM=linux-x64 ;;
  Linux-aarch64|Linux-arm64) KEY=linux-aarch64; NPM=linux-arm64 ;;
  *) echo "unsupported host" >&2; exit 2 ;;
esac

VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' "$ROOT/Cargo.toml" | head -n1)"
WORK="$(mktemp -d "${TMPDIR:-/tmp}/mercury-release-smoke.XXXXXX")"
trap 'rm -rf "$WORK"' EXIT
DIST="$WORK/dist"
step() { printf '\n== %s\n' "$*"; }
fail() { echo "FAIL: $*" >&2; exit 1; }
sha() { shasum -a 256 "$1" | awk '{print $1}'; }

step "binary reports version $VERSION"
"$BIN" --version | tee "$WORK/version.txt"
grep -q "$VERSION" "$WORK/version.txt" || fail "binary version differs from Cargo.toml"

step "package tarball + raw binary ($KEY)"
python3 "$ROOT/scripts/release/package.py" unix --binary "$BIN" --version "$VERSION" --key "$KEY" --out-dir "$DIST"
TARBALL="$DIST/mercury-$VERSION-$KEY.tar.gz"
tar -tzf "$TARBALL" | sort > "$WORK/tar.list"
for f in mercury LICENSE NOTICE THIRD-PARTY-NOTICES/portable-pty-LICENSE.md; do
  grep -qx "mercury-$VERSION-$KEY/$f" "$WORK/tar.list" || fail "tarball is missing $f"
done
mkdir "$WORK/x" && tar -xzf "$TARBALL" -C "$WORK/x"
[ "$(sha "$WORK/x/mercury-$VERSION-$KEY/mercury")" = "$(sha "$BIN")" ] || fail "binary in tarball differs"
[ -x "$WORK/x/mercury-$VERSION-$KEY/mercury" ] || fail "binary in tarball is not executable"
cmp "$ROOT/LICENSE" "$WORK/x/mercury-$VERSION-$KEY/LICENSE"
cmp "$ROOT/NOTICE" "$WORK/x/mercury-$VERSION-$KEY/NOTICE"
echo "tarball ok"

step "agent-detection catalog assets"
python3 "$ROOT/scripts/release/manifest.py" catalog --dir "$DIST"

step "SHA256SUMS"
python3 "$ROOT/scripts/release/manifest.py" sums --dir "$DIST"
(cd "$DIST" && shasum -a 256 -c SHA256SUMS)
cp -R "$DIST" "$WORK/tampered"
printf x >> "$WORK/tampered/mercury-$KEY"
if (cd "$WORK/tampered" && shasum -a 256 -c SHA256SUMS >/dev/null 2>&1); then fail "tampering not detected"; fi
echo "checksum verification and tamper detection ok"

step "latest.json from real hashes (only $KEY exists locally -> restricted matrix)"
python3 - "$ROOT" "$WORK" "$KEY" <<'PY'
import json, sys
root, work, key = sys.argv[1:]
t = [x for x in json.load(open(f"{root}/scripts/release/targets.json"))["include"] if x["key"] == key]
json.dump({"include": t}, open(f"{work}/targets.json", "w"))
PY
echo "smoke notes" > "$WORK/notes.md"
python3 "$ROOT/scripts/release/manifest.py" manifest --dir "$DIST" --version "$VERSION" \
  --notes-file "$WORK/notes.md" --targets "$WORK/targets.json"
python3 - "$DIST" "$KEY" "$BIN" "$VERSION" <<'PY'
import hashlib, json, sys
dist, key, binary, version = sys.argv[1:]
m = json.load(open(f"{dist}/latest.json"))
want = hashlib.sha256(open(binary, "rb").read()).hexdigest()
assert m["version"] == version, m["version"]
assert m["sha256"][key] == want, "manifest sha256 != binary sha256"
assert m["assets"][key].endswith(f"/v{version}/mercury-{key}"), m["assets"][key]
assert "mercury.dev" not in json.dumps(m)
assert m["releases"][version]["sha256"] == m["sha256"]
assert m["notes"].strip()
print("latest.json ok:", m["assets"][key])
PY

step "Homebrew formula renders"
python3 - "$ROOT" "$WORK" "$VERSION" <<'PY'
import sys
sys.path.insert(0, f"{sys.argv[1]}/scripts/release")
from manifest import render_formula
root, work, version = sys.argv[1:]
sums = {f"mercury-{version}-{k}.tar.gz": "a" * 64 for k in ("macos-aarch64", "macos-x86_64", "linux-x86_64", "linux-aarch64")}
tpl = open(f"{root}/packaging/homebrew/mercury.rb.in").read()
open(f"{work}/mercury.rb", "w").write(render_formula(tpl, version, "felipetomelin/mercury", sums, "Apache-2.0"))
PY
if command -v ruby >/dev/null; then ruby -c "$WORK/mercury.rb"; fi

step "npm pack + install resolves the binary ($NPM)"
if ! command -v npm >/dev/null; then echo "npm not found; skipping" ; exit 0; fi
node "$ROOT/npm/scripts/generate-platform-packages.js" --version "$VERSION" --out "$WORK/npm-out" --source "$NPM=$BIN" >/dev/null
mkdir "$WORK/tgz"
for pkg in "$WORK/npm-out/$NPM" "$WORK/npm-out/mercury"; do
  (cd "$pkg" && npm pack --silent --pack-destination "$WORK/tgz" >/dev/null)
done
ls "$WORK/tgz"
# Install both tarballs offline into a scratch prefix; the main package's
# optionalDependencies on the other platforms are not resolvable offline, so
# install the platform package first and the main one with --no-optional.
mkdir "$WORK/proj" && cd "$WORK/proj" && npm init -y >/dev/null
npm install --offline --no-audit --no-fund --silent \
  "$WORK/tgz/felipetomelin-mercury-$NPM-$VERSION.tgz" >/dev/null
npm install --offline --no-audit --no-fund --silent --omit=optional --no-save \
  "$WORK/tgz/felipetomelin-mercury-$VERSION.tgz" >/dev/null
OUT="$(./node_modules/.bin/mercury --version)"
echo "via npm bin: $OUT"
echo "$OUT" | grep -q "$VERSION" || fail "npm-resolved binary did not report $VERSION"
RESOLVED="$(node -e "console.log(require('./node_modules/@felipetomelin/mercury/lib/resolve.js').resolveBinary({resolvePackageJson:(id)=>require.resolve(id,{paths:[process.cwd()]})}))")"
[ "$(sha "$RESOLVED")" = "$(sha "$BIN")" ] || fail "resolved binary differs from local binary"
echo "npm resolution ok: $RESOLVED"

printf '\nSMOKE OK (%s, %s)\n' "$KEY" "$VERSION"
