# Changelog

## 0.5.0 (in progress)
- Fix: operation revision identity now uses the resolved upstream executable path, so a bare command name and an absolute path to the same executable share identity; a different executable still changes the revision and invalidates grants.
- Fix: accept a single leading UTF-8 BOM when reading configuration (the file is never rewritten).
- Fix: distinguish not-granted, revision mismatch, unknown tool, invalid arguments and upstream-unavailable errors with actionable guidance.
- Fix: `check` now reports callable/authorized counts and an explanatory message instead of an ambiguous `ready` flag alone.
- Fix: `setup --apply` shows the exact target, scope and preview, supports `--target` for isolated testing, verifies the write, and `restore` refuses to overwrite later unrelated changes without `--force`.
- Fix: search explains empty results (approved tools only) instead of returning a silent empty list.
- Docs: rewritten README (concepts, verified shell examples, HTTP API, troubleshooting), reproducible benchmark subset in `bench/`.
- Add: regression tests for BOM configs, executable identity and search hints.
- Fix: detect closed upstream transport and recover/reconnect (resolves stale-ready after child crash).
- Fix: inherit required Windows system env vars for trusted-local child startup (fixes FastMCP/asyncio WinError 10106 case).
- Fix: surface real discovery errors (tool budget / timeout / JSON-RPC) instead of generic masked message.
- Fix: 10k-tool discovery boundary handled explicitly (`ready: 10000` at limit; clear budget error above limit).
- Add: `check` command for config health summary.
- Add: `setup` dry-run agent detection and guarded OpenCode auto-apply with backup; `restore` command.
- Docs: simplified local-first README.
- CI: minimal fmt/clippy/test/release workflow.

