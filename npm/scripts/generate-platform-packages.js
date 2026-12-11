#!/usr/bin/env node
'use strict';
// Generates publishable npm packages from release binaries.
//
//   node scripts/generate-platform-packages.js --version 0.9.3 --out ./out \
//     --source darwin-arm64=/path/to/mercury \
//     --source win32-x64=/path/to/stage-dir   (dir must contain mercury.exe)
//
// Writes out/<platform>/ for each --source and out/mercury/ (the main package
// with exact-pinned optionalDependencies for ALL supported platforms).
const fs = require('node:fs');
const path = require('node:path');
const { SCOPE, SUPPORTED, binaryFileName } = require('../lib/resolve.js');

const ROOT = path.resolve(__dirname, '..', '..');
const NPM_DIR = path.resolve(__dirname, '..');
const OS_CPU = {
  'darwin-arm64': { os: ['darwin'], cpu: ['arm64'] },
  'darwin-x64': { os: ['darwin'], cpu: ['x64'] },
  // Linux binaries are glibc builds (see docs/dev/release.md).
  'linux-arm64': { os: ['linux'], cpu: ['arm64'], libc: ['glibc'] },
  'linux-x64': { os: ['linux'], cpu: ['x64'], libc: ['glibc'] },
  'win32-x64': { os: ['win32'], cpu: ['x64'] },
};
const COMMON = {
  license: 'Apache-2.0',
  repository: { type: 'git', url: 'git+https://github.com/felipetomelin/mercury.git' },
  homepage: 'https://github.com/felipetomelin/mercury',
  publishConfig: { access: 'public' },
};

function parseArgs(argv) {
  const args = { sources: {} };
  for (let i = 0; i < argv.length; i += 1) {
    const flag = argv[i];
    if (flag === '--version') args.version = argv[++i];
    else if (flag === '--out') args.out = argv[++i];
    else if (flag === '--source') {
      const [key, ...rest] = argv[++i].split('=');
      args.sources[key] = rest.join('=');
    } else throw new Error(`unknown argument ${flag}`);
  }
  if (!/^\d+\.\d+\.\d+$/.test(args.version || '')) throw new Error('--version must be x.y.z');
  if (!args.out) throw new Error('--out is required');
  for (const key of Object.keys(args.sources)) {
    if (!SUPPORTED.has(key)) throw new Error(`unsupported platform ${key}`);
  }
  return args;
}

function copyTree(src, dst) {
  fs.cpSync(src, dst, { recursive: true, dereference: false });
}

function generatePlatformPackage({ key, source, version, outDir }) {
  const pkgDir = path.join(outDir, key);
  fs.rmSync(pkgDir, { recursive: true, force: true });
  fs.mkdirSync(path.join(pkgDir, 'bin'), { recursive: true });
  const exe = binaryFileName(key.startsWith('win32') ? 'win32' : key);
  const stat = fs.statSync(source);
  if (stat.isDirectory()) {
    // Windows stage dir: mercury.exe + conpty/ + THIRD-PARTY-NOTICES/
    if (!fs.existsSync(path.join(source, exe))) throw new Error(`${source} has no ${exe}`);
    for (const entry of fs.readdirSync(source)) {
      const target = entry === exe ? path.join(pkgDir, 'bin', exe) : path.join(pkgDir, 'bin', entry);
      copyTree(path.join(source, entry), target);
    }
  } else {
    fs.copyFileSync(source, path.join(pkgDir, 'bin', exe));
  }
  if (exe === 'mercury') fs.chmodSync(path.join(pkgDir, 'bin', exe), 0o755);
  for (const file of ['LICENSE', 'NOTICE']) fs.copyFileSync(path.join(ROOT, file), path.join(pkgDir, file));
  const notices = path.join(pkgDir, 'THIRD-PARTY-NOTICES');
  fs.mkdirSync(notices, { recursive: true });
  fs.copyFileSync(
    path.join(ROOT, 'vendor/portable-pty/LICENSE.md'),
    path.join(notices, 'portable-pty-LICENSE.md'),
  );
  const manifest = {
    name: `${SCOPE}/mercury-${key}`,
    version,
    description: `Mercury prebuilt binary for ${key}`,
    ...OS_CPU[key],
    ...COMMON,
    files: ['bin/', 'LICENSE', 'NOTICE', 'THIRD-PARTY-NOTICES/'],
  };
  fs.writeFileSync(path.join(pkgDir, 'package.json'), `${JSON.stringify(manifest, null, 2)}\n`);
  fs.writeFileSync(
    path.join(pkgDir, 'README.md'),
    `Platform binary for ${key}. Install \`@felipetomelin/mercury\` instead.\n`,
  );
  return pkgDir;
}

function generateMainPackage({ version, outDir }) {
  const pkgDir = path.join(outDir, 'mercury');
  fs.rmSync(pkgDir, { recursive: true, force: true });
  fs.mkdirSync(pkgDir, { recursive: true });
  copyTree(path.join(NPM_DIR, 'bin'), path.join(pkgDir, 'bin'));
  copyTree(path.join(NPM_DIR, 'lib'), path.join(pkgDir, 'lib'));
  fs.copyFileSync(path.join(NPM_DIR, 'README.md'), path.join(pkgDir, 'README.md'));
  for (const file of ['LICENSE', 'NOTICE']) fs.copyFileSync(path.join(ROOT, file), path.join(pkgDir, file));
  const manifest = JSON.parse(fs.readFileSync(path.join(NPM_DIR, 'package.json'), 'utf8'));
  manifest.version = version;
  manifest.optionalDependencies = Object.fromEntries(
    [...SUPPORTED].sort().map((key) => [`${SCOPE}/mercury-${key}`, version]),
  );
  delete manifest.scripts;
  fs.writeFileSync(path.join(pkgDir, 'package.json'), `${JSON.stringify(manifest, null, 2)}\n`);
  return pkgDir;
}

function generate({ version, out, sources }) {
  const outDir = path.resolve(out);
  fs.mkdirSync(outDir, { recursive: true });
  const dirs = [];
  for (const [key, source] of Object.entries(sources)) {
    dirs.push(generatePlatformPackage({ key, source: path.resolve(source), version, outDir }));
  }
  dirs.push(generateMainPackage({ version, outDir }));
  return dirs;
}

if (require.main === module) {
  try {
    for (const dir of generate(parseArgs(process.argv.slice(2)))) console.log(dir);
  } catch (error) {
    console.error(error.message);
    process.exit(1);
  }
}

module.exports = { parseArgs, generate };
