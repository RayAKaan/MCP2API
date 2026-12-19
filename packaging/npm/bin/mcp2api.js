const { spawnSync } = require('node:child_process');
const path = require('node:path');
const fs = require('node:fs');

function candidates() {
  const map = {
    'win32-x64': { pkg: 'mcp2api-win32-x64', bin: 'mcp2api.exe' },
    'linux-x64': { pkg: 'mcp2api-linux-x64', bin: 'mcp2api' },
    'linux-arm64': { pkg: 'mcp2api-linux-arm64', bin: 'mcp2api' },
    'darwin-x64': { pkg: 'mcp2api-darwin-x64', bin: 'mcp2api' },
    'darwin-arm64': { pkg: 'mcp2api-darwin-arm64', bin: 'mcp2api' },
  };
  const key = `${process.platform}-${process.arch}`;
  const entry = map[key];
  if (!entry) {
    console.error(`mcp2api: unsupported platform ${key}`);
    process.exit(1);
  }
  const local = path.join(__dirname, entry.bin);
  const sibling = path.join(__dirname, '..', '..', entry.pkg, 'bin', entry.bin); // installed as sibling in node_modules
  const nested = path.join(__dirname, '..', 'node_modules', entry.pkg, 'bin', entry.bin);
  let pkgBin = null;
  try { pkgBin = path.join(path.dirname(require.resolve(`${entry.pkg}/package.json`)), 'bin', entry.bin); } catch {}
  return { key, paths: [local, sibling, nested, pkgBin].filter(Boolean) };
}

function resolveBinary() {
  const { key, paths } = candidates();
  for (const p of paths) if (fs.existsSync(p)) return p;
  console.error(`mcp2api: native binary not found for ${key}. Tried: ${paths.join('; ')}`);
  process.exit(1);
}

const bin = resolveBinary();
const r = spawnSync(bin, process.argv.slice(2), { stdio: 'inherit', windowsHide: false });
if (r.error) {
  console.error(`mcp2api: failed to launch ${bin}: ${r.error.message}`);
  process.exit(127);
}
if (r.signal) process.kill(process.pid, r.signal);
process.exit(r.status === null ? 1 : r.status);
