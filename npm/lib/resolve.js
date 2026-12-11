'use strict';
// Resolves the native Mercury binary shipped by a per-platform optional
// dependency (same pattern as esbuild/biome). No postinstall, no downloads.
const path = require('node:path');

const SCOPE = '@felipetomelin';
// node `${process.platform}-${process.arch}` -> package suffix
const SUPPORTED = new Set([
  'darwin-arm64',
  'darwin-x64',
  'linux-arm64',
  'linux-x64',
  'win32-x64',
]);

function platformKey(platform = process.platform, arch = process.arch) {
  return `${platform}-${arch}`;
}

function platformPackageName(platform = process.platform, arch = process.arch) {
  const key = platformKey(platform, arch);
  return SUPPORTED.has(key) ? `${SCOPE}/mercury-${key}` : null;
}

function binaryFileName(platform = process.platform) {
  return platform === 'win32' ? 'mercury.exe' : 'mercury';
}

// `resolvePackageJson` is injectable for tests; defaults to require.resolve.
function resolveBinary({
  platform = process.platform,
  arch = process.arch,
  resolvePackageJson = (id) => require.resolve(id),
} = {}) {
  const name = platformPackageName(platform, arch);
  if (!name) {
    throw new Error(
      `Mercury has no prebuilt binary for ${platformKey(platform, arch)}. ` +
        `Supported: ${[...SUPPORTED].join(', ')}.`,
    );
  }
  let manifest;
  try {
    manifest = resolvePackageJson(`${name}/package.json`);
  } catch (error) {
    throw new Error(
      `The platform package ${name} is not installed. ` +
        'Reinstall without --omit=optional / --no-optional, e.g. ' +
        '`npm install -g @felipetomelin/mercury`.',
      { cause: error },
    );
  }
  return path.join(path.dirname(manifest), 'bin', binaryFileName(platform));
}

module.exports = { SCOPE, SUPPORTED, platformKey, platformPackageName, binaryFileName, resolveBinary };
