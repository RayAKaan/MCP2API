# Changelog

## 0.5.0 (in progress)
- Fix: detect closed upstream transport and recover/reconnect (resolves stale-ready after child crash).
- Fix: inherit required Windows system env vars for trusted-local child startup (fixes FastMCP/asyncio WinError 10106 case).
- Fix: surface real discovery errors (tool budget / timeout / JSON-RPC) instead of generic masked message.
- Fix: 10k-tool discovery boundary handled explicitly (`ready: 10000` at limit; clear budget error above limit).
- Add: `check` command for config health summary.
- Add: `setup` dry-run agent detection and guarded OpenCode auto-apply with backup; `restore` command.
- Docs: simplified local-first README.
- CI: minimal fmt/clippy/test/release workflow.
