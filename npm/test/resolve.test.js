'use strict';
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawnSync } = require('node:child_process');
const { platformPackageName, resolveBinary, SUPPORTED, binaryFileName } = require('../lib/resolve.js');
const { generate } = require('../scripts/generate-platform-packages.js');

test('maps every supported platform to a scoped package', () => {
  assert.equal(platformPackageName('darwin', 'arm64'), '@felipetomelin/mercury-darwin-arm64');
  assert.equal(platformPackageName('darwin', 'x64'), '@felipetomelin/mercury-darwin-x64');
  assert.equal(platformPackageName('linux', 'x64'), '@felipetomelin/mercury-linux-x64');
  assert.equal(platformPackageName('linux', 'arm64'), '@felipetomelin/mercury-linux-arm64');
  assert.equal(platformPackageName('win32', 'x64'), '@felipetomelin/mercury-win32-x64');
  assert.equal(SUPPORTED.size, 5);
});

test('unsupported platforms are rejected with the supported list', () => {
  assert.equal(platformPackageName('win32', 'arm64'), null);
  assert.throws(() => resolveBinary({ platform: 'win32', arch: 'arm64' }), /no prebuilt binary for win32-arm64/);
  assert.throws(() => resolveBinary({ platform: 'freebsd', arch: 'x64' }), /Supported:/);
});

test('resolves bin/mercury beside the platform package.json', () => {
  const seen = [];
  const bin = resolveBinary({
    platform: 'darwin',
    arch: 'arm64',
    resolvePackageJson: (id) => {
      seen.push(id);
      return '/x/node_modules/@felipetomelin/mercury-darwin-arm64/package.json';
    },
  });
  assert.deepEqual(seen, ['@felipetomelin/mercury-darwin-arm64/package.json']);
  assert.equal(bin, path.join('/x/node_modules/@felipetomelin/mercury-darwin-arm64', 'bin', 'mercury'));
});

test('windows binary has .exe', () => {
  assert.equal(binaryFileName('win32'), 'mercury.exe');
  const bin = resolveBinary({ platform: 'win32', arch: 'x64', resolvePackageJson: () => path.join('/p', 'package.json') });
  assert.equal(path.basename(bin), 'mercury.exe');
});

test('missing optional dependency gives an actionable error', () => {
  assert.throws(
    () => resolveBinary({ platform: 'linux', arch: 'x64', resolvePackageJson: () => { throw new Error('nope'); } }),
    /not installed.*omit=optional/s,
  );
});

test('main package.json pins every platform package to its own version', () => {
  const pkg = require('../package.json');
  const expected = [...SUPPORTED].map((k) => `@felipetomelin/mercury-${k}`).sort();
  assert.deepEqual(Object.keys(pkg.optionalDependencies).sort(), expected);
  for (const v of Object.values(pkg.optionalDependencies)) assert.equal(v, pkg.version);
  assert.equal(pkg.scripts.postinstall, undefined);
  assert.equal(pkg.scripts.install, undefined);
});

test('generator emits platform + main packages and the wrapper runs the binary', () => {
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'mercury-npm-test-'));
  try {
    const fake = path.join(tmp, 'fake-mercury');
    fs.writeFileSync(fake, '#!/bin/sh\necho "fake $@"\nexit 7\n');
    fs.chmodSync(fake, 0o755);
    const winDir = path.join(tmp, 'win');
    fs.mkdirSync(path.join(winDir, 'conpty'), { recursive: true });
    fs.writeFileSync(path.join(winDir, 'mercury.exe'), 'MZ');
    fs.writeFileSync(path.join(winDir, 'conpty', 'conpty.dll'), 'x');
    const out = path.join(tmp, 'out');
    generate({ version: '1.2.3', out, sources: { 'darwin-arm64': fake, 'win32-x64': winDir } });

    const mac = JSON.parse(fs.readFileSync(path.join(out, 'darwin-arm64/package.json'), 'utf8'));
    assert.deepEqual([mac.os, mac.cpu, mac.version], [['darwin'], ['arm64'], '1.2.3']);
    assert.ok(fs.existsSync(path.join(out, 'win32-x64/bin/mercury.exe')));
    assert.ok(fs.existsSync(path.join(out, 'win32-x64/bin/conpty/conpty.dll')));
    const main = JSON.parse(fs.readFileSync(path.join(out, 'mercury/package.json'), 'utf8'));
    assert.equal(main.optionalDependencies['@felipetomelin/mercury-linux-x64'], '1.2.3');
    assert.equal(main.version, '1.2.3');

    // simulate an installed tree and run the real wrapper on this platform
    if (process.platform === 'darwin' && process.arch === 'arm64') {
      const nm = path.join(tmp, 'node_modules/@felipetomelin');
      fs.mkdirSync(nm, { recursive: true });
      fs.cpSync(path.join(out, 'mercury'), path.join(nm, 'mercury'), { recursive: true });
      fs.cpSync(path.join(out, 'darwin-arm64'), path.join(nm, 'mercury-darwin-arm64'), { recursive: true });
      const res = spawnSync(process.execPath, [path.join(nm, 'mercury/bin/mercury.js'), 'a', 'b'], { encoding: 'utf8' });
      assert.equal(res.stdout.trim(), 'fake a b');
      assert.equal(res.status, 7);
    }
  } finally {
    fs.rmSync(tmp, { recursive: true, force: true });
  }
});
