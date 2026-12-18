#!/usr/bin/env node
const { spawnSync } = require('node:child_process');
const path = require('node:path');
const fs = require('node:fs');
const pkg = process.platform === 'win32' ? 'mcp2api.exe' : 'mcp2api';
const local = path.join(__dirname, pkg);
const bin = fs.existsSync(local) ? local : pkg;
const r = spawnSync(bin, process.argv.slice(2), { stdio: 'inherit' });
if (r.error) { console.error(`mcp2api: failed to launch ${bin}: ${r.error.message}`); process.exit(127); }
process.exit(r.status === null ? 1 : r.status);
