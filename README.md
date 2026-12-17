# MCP2API

Lightweight Rust gateway for efficient MCP tool execution.

MCP2API sits between your MCP client/agent and MCP servers. It exposes compact discovery + on-demand schemas + direct calls, so large tool catalogs and large tool outputs don?t have to flood model context.

## Why use it
- Fewer/lighter tool definitions in context (compact `search/inspect/call/run` surface).
- On-demand schemas and result projection/filtering for large outputs.
- Native Rust binary, local-first, no database, no model provider.
- Works with MCP stdio/HTTP servers (supported configurations).

## Install (from source / dev)
```bash
cargo build --release --locked
# binary: target/release/mcp2api
```

## Quick start (local)
```bash
# 1) create config
mcp2api init --config ~/.mcp2api/config.json

# 2) connect a local MCP server (trusted local command)
mcp2api --config ~/.mcp2api/config.json connect myserver --trusted-local -- <mcp-server-command> [args...]

# 3) check discovery/health
mcp2api --config ~/.mcp2api/config.json check

# 4) run as MCP server for an agent/client
mcp2api --config ~/.mcp2api/config.json mcp
```

## Automatic setup (safe, explicit)
```bash
# dry-run: detects agent config files, makes NO changes
mcp2api setup --config ~/.mcp2api/config.json

# apply only for supported OpenCode JSON (creates backup, refuses duplicates)
mcp2api setup --config ~/.mcp2api/config.json --agent opencode --apply --yes

# restore a backup
mcp2api restore --backup <path>.json.bak.mcp2api --target <config-path> --yes
```
Supported auto-apply: OpenCode JSON (P0). Others are detected with manual instructions (Claude Desktop/Codex/Cursor/VS Code). No silent config edits.

## HTTP mode (optional, local/authenticated)
```bash
export MCP2API_TOKEN="<32+ visible ASCII chars>"
mcp2api --config ~/.mcp2api/config.json serve --port 8787
```
Default is local-first. Do not expose publicly without explicit auth/network controls.

## Measured (current evidence, 0.4.0 qualification harness; 0.5.0 inherits fixes)
- Correctness: 76/76 PASS. Compat: 37/37 PASS. Resilience: 49/50 (crash-recovery defect fixed in 0.5.0 candidate).
- Token payload (T2, cl100k tokenizer payload measurement): menu 161 tokens constant (0?10k tools); selected workloads show large reductions (e.g. 220,013?64; 899,016?142) and some negative/small cases (tiny payloads) ? see `qualification/processed/workloads.csv`.
- Discovery boundary (0.5.0): 10,000 tools = ready; 10,001+ = explicit `tool budget exceeded (max 10000)`.

## Limitations
- Auto-setup apply currently only OpenCode JSON; other agents manual.
- Linux production confinement/sandbox claims require Linux qualification (Windows dev profile tested).
- Some competitor cloud benchmarks are blocked without credentials/budgets (reported as blocked, not wins).
- Upstream MCP servers may require their own runtimes/env vars.

## Security
Local-first defaults, bearer+host/origin checks for HTTP, no silent config writes, backups before setup apply, no credential logging. See `SECURITY.md`.

## License
MIT (see `LICENSE`).
