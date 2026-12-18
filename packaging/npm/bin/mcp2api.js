const { spawnSync } = require('node:child_process');
const path = require('node:path');
const fs = require('node:fs');

function resolveBinary() {
  const map = {
    'win32-x64': 'mcp2api.exe',
    'linux-x64': 'mcp2api',
    'linux-arm64': 'mcp2api',
    'darwin-x64': 'mcp2api',
    'darwin-arm64': 'mcp2api',
  };
  const key = `${process.platform}-${process.arch}`;
  const name = map[key];
  if (!name) {
    console.error(`mcp2api: unsupported platform ${key}`);
    process.exit(1);
  }
  const local = path.join(__dirname, name);
  if (!fs.existsSync(local)) {
    console.error(`mcp2api: native binary not found for ${key}. Expected ${local}. Install a platform package or use a release binary.`);
    process.exit(1);
  }
  return local;
}

const bin = resolveBinary();
const r = spawnSync(bin, process.argv.slice(2), { stdio: 'inherit', windowsHide: false });
if (r.error) {
  console.error(`mcp2api: failed to launch ${bin}: ${r.error.message}`);
  process.exit(127);
}
if (r.signal) process.kill(process.pid, r.signal);
process.exit(r.status === null ? 1 : r.status);
