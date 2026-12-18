# MCP2API

Local MCP gateway that exposes a small stable MCP surface (`search`, `inspect`, `call`, `run`) and executes approved upstream tool calls with verified result projection.

## Install (source)

```bash
cargo install --path . --locked
```

Prebuilt binaries/packages are release artifacts when published. Do not assume a package name is available until the corresponding release is published.

## Quick start

```bash
mcp2api init --config mcp2api.json
mcp2api connect --config mcp2api.json demo -- cargo run --quiet -- sample-server
mcp2api check --config mcp2api.json
mcp2api --config mcp2api.json mcp
```

For agent config generation (dry-run by default):

```bash
mcp2api setup --config /absolute/path/mcp2api.json
# explicit apply (OpenCode only):
mcp2api setup --config /absolute/path/mcp2api.json --apply --yes --agent opencode
```

## Safety model

- Local-first stdio MCP gateway.
- Upstream tools are discovered but not callable until explicitly granted.
- Trusted-local subprocesses inherit only minimal required system env vars on Windows; `MCP2API_TOKEN` is never passed through.
- HTTP server binds loopback and requires bearer token + matching Host + no Origin.

## Verified evidence (this workspace, T2 token counting)

- Rust tests: `cargo test --workspace --release --locked` passing.
- Qualification harness (0.5.0): correctness 76/76, resilience 50/50, compatibility 37/37.
- Workloads (13, all correct): median 118 MCP2API-attributable response tokens; 11/13 <500 and <1000; 2/13 >1000 due to requested large payloads (`distinct` 997-row result, 100KB scalar limitation case).

See `CHANGELOG.md` and `SECURITY.md`. Raw qualification evidence is maintained outside the source release zip.
