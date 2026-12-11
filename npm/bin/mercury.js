#!/usr/bin/env node
'use strict';
const { spawnSync } = require('node:child_process');
const { resolveBinary } = require('../lib/resolve.js');

let binary;
try {
  binary = resolveBinary();
} catch (error) {
  console.error(`mercury: ${error.message}`);
  process.exit(1);
}

const result = spawnSync(binary, process.argv.slice(2), { stdio: 'inherit' });
if (result.error) {
  console.error(`mercury: failed to run ${binary}: ${result.error.message}`);
  process.exit(1);
}
if (result.signal) {
  process.kill(process.pid, result.signal);
} else {
  process.exit(result.status ?? 1);
}
