# MCP2API

MCP2API connects your existing MCP servers to AI agents and applications through a compact interface. It lets them discover tools, execute approved operations and filter large responses locally before the results are sent back to the model.

A tool returns 10,000 records. You only need the five highest scores. MCP2API can process the records locally and return just those five results instead of putting all 10,000 rows into the model context.

> **Status: release candidate (0.5.0).** This is not a published release. Prebuilt binaries are staged by the maintainer; there are no public package-registry downloads yet (see Installation).

## 1. What MCP2API does

- Runs as a local **MCP gateway**: one small, stable MCP surface (`search`, `inspect`, `call`, `run`) in front of any number of upstream MCP servers.
- Discovers upstream tools, shows their schemas and a **revision hash**, and executes a tool only after you explicitly **grant** that exact revision.
- Can **project** results locally (filter, sort, limit, select fields, distinct, aggregate) before returning them to the caller.
- Can also serve an authenticated local **HTTP API** for non-MCP clients.

## 2. Why someone would use it

- Keep an agent's tool list small while covering many upstream servers.
- Put an explicit approval step between discovery and execution.
- Return only the part of a large result that is actually needed.
- Use one gateway from both MCP clients and plain HTTP clients.

## 3. When direct MCP may be preferable

If you have a single MCP server and no need for approval gates, projection, or an HTTP interface, connecting the client directly to that server is simpler. MCP2API adds a layer; use it when that layer earns its keep.

## 4. Installation

### Prebuilt binary (release candidate, staged)

There is currently **no public download**. Staged release-candidate binaries for `x86_64-pc-windows-msvc`, `x86_64-unknown-linux-gnu`, `x86_64-apple-darwin` and `aarch64-apple-darwin` are provided by the maintainer on request. The Windows executable in the evaluation package is:

```
mcp2api.exe    (mcp2api 0.5.0)
```

Check it with:

```powershell
.\mcp2api.exe --version
```

### From source

Prerequisites:

- Rust **1.89 or newer** (`rustup` recommended). The project uses edition 2024.
- Windows: the MSVC build tools (`Visual Studio Build Tools` with "Desktop development with C++").
- macOS: Xcode command line tools. Linux: a C toolchain (`build-essential`).

```bash
git clone https://github.com/RayAKaan/MCP2API.git
cd MCP2API
cargo install --path . --locked
```

Troubleshooting a source build:

- `can't find crate for core/std (E0463)`: your active toolchain is missing the target. Run `rustup target add x86_64-pc-windows-msvc` (Windows), or `rustup run <toolchain> cargo install --path . --locked`.
- `link.exe not found`: install the MSVC build tools.
- `error: package requires rustc 1.89`: run `rustup update`.

## 5. One-command demonstration

No project, configuration, credentials, network or Rust installation needed:

```bash
mcp2api demo
```

The demo starts a sample MCP server in a separate process, discovers its tool, grants it, lists 10,000 sample scores, and projects the five highest scores locally. Its JSON output includes a `demonstration` block with measured values: records processed, records returned, records omitted, source bytes and result bytes (byte sizes, not token counts).

## 6. Connecting an existing server

```bash
mcp2api init --config mcp2api.json
# trusted local stdio server (anything after -- is the server command):
mcp2api connect --config mcp2api.json demo --trusted-local -- mcp2api sample-server
# or an HTTP MCP server:
mcp2api connect --config mcp2api.json remote --url https://example.com/mcp --token-env MY_TOKEN
mcp2api check --config mcp2api.json
mcp2api list  --config mcp2api.json
```

`connect` stores the command exactly as given. Bare command names are resolved like the operating system resolves them (Windows: the gateway's own directory, the working directory, then `PATH`; Unix: `PATH`), so an absolute path is the most predictable choice.

## 7. Understanding permissions

- **Tool**: one operation exposed by an upstream MCP server (for example `demo.scores`).
- **Revision**: a SHA-256 hash identifying the discovered tool *and* its execution identity (upstream command/settings, tool schema and metadata).
- **Grant**: your explicit approval of one exact revision.
- **Revocation**: `mcp2api revoke <id>` removes the grant.

If the upstream executable resolves differently, the tool definition changes, or the server configuration changes, the revision changes and the old grant no longer applies. That is intentional. `check`/`list`/`call` tell you what happened and what to do.

## 8. First successful invocation

```bash
mcp2api list --config mcp2api.json          # note the revision of demo.scores
mcp2api grant --config mcp2api.json demo.scores <REVISION>
mcp2api call --config mcp2api.json demo.scores '{}'
# project a large result locally:
mcp2api call --config mcp2api.json demo.scores '{}' --view '{"sort":"score","descending":true,"limit":5}'
```

### Shell-specific JSON arguments (verified)

Windows PowerShell 5.1 strips double quotes inside single-quoted arguments. These forms work:

```powershell
# PowerShell 5.1 / 7: escape the inner quotes
mcp2api call --config mcp2api.json demo.scores '{}' --view '{\"limit\":5}'
# or use --% to stop PowerShell from parsing the rest of the line
mcp2api --% call --config mcp2api.json demo.scores {} --view {"limit":5}
```

Command Prompt (`cmd.exe`):

```bat
mcp2api call --config mcp2api.json demo.scores "{}" --view "{\"limit\":5}"
```

Bash / Git Bash:

```bash
mcp2api call --config mcp2api.json demo.scores '{}' --view '{"limit":5}'
```

For complex arguments, prefer a plan file: `mcp2api run plan.json` (see `mcp2api run --help`).

## 9. OpenCode integration

```bash
mcp2api setup --config /absolute/path/mcp2api.json            # dry run: shows target, scope, preview
mcp2api setup --config /absolute/path/mcp2api.json --apply --yes --agent opencode
```

The dry run prints the exact target file, whether it is the user-level (global) configuration or a custom target, a redacted preview of the entry, and warnings when the executable or config lives in a temporary directory. Apply is currently implemented for OpenCode JSON only, creates a backup, refuses duplicates, verifies the write, and keeps a manifest so `restore` will not overwrite later unrelated edits. Use `--target <file>` to apply to an isolated configuration while testing.

Equivalent manual OpenCode entry:

```json
{
  "mcp": {
    "mcp2api": {
      "type": "local",
      "command": ["C:/tools/mcp2api.exe", "mcp", "--config", "C:/work/mcp2api.json"],
      "enabled": true
    }
  }
}
```

## 10. Using MCP2API as an HTTP API

```powershell
$env:MCP2API_TOKEN = 'at-least-32-visible-ascii-characters'
mcp2api --config mcp2api.json serve --port 8787
```

Requests must send `Authorization: Bearer <token>` and no `Origin` header. Verified endpoints:

```
GET  /health/live                 -> 200
GET  /health/ready                -> 200 when upstreams are connected
GET  /metrics
GET  /openapi.json
GET  /v1/tools
POST /v1/search   {"query":"scores"}
POST /v1/inspect  {"id":"demo.scores"}
POST /v1/call     {"id":"demo.scores","args":{},"view":{"limit":2}}
POST /v1/run      <plan json>
```

Verified example:

```powershell
Invoke-WebRequest -Uri http://127.0.0.1:8787/v1/call -Method POST `
  -Headers @{Authorization="Bearer $env:MCP2API_TOKEN"} `
  -ContentType 'application/json' `
  -Body '{"id":"demo.scores","args":{},"view":{"limit":2}}' -UseBasicParsing
```

The HTTP server binds to `127.0.0.1` only.

## 11. Result filtering and projection

`call` accepts a `view` object; `run` accepts views per call plus `join`, `combine`, `group` and `pages`. Supported view keys: `pointer`, `fields`, `filter`, `sort`, `descending`, `limit`, `distinct`, `aggregate` (`count` or `sum:<field>`), `range`, `expect`, `unique`.

```bash
mcp2api call --config mcp2api.json demo.scores '{}' --view '{"fields":["id","score"],"sort":"score","descending":true,"limit":3}'
```

Projection is lossless only for what you ask for; MCP2API never silently drops data you did not project away.

## 12. Troubleshooting

| Symptom | Meaning / fix |
|---|---|
| `tool 'x' has not been granted` | Review with `mcp2api list`, then `mcp2api grant x <revision>`. |
| `revision mismatch` | The executable, server config or tool definition changed. Re-review and grant the current revision. |
| `cannot start upstream ... executable not found` | Use an absolute path or fix `PATH`. |
| `upstream unavailable: ...` | `check` shows the server's error (missing program, crash, timeout, budget). |
| `invalid config ... expected value at line 1 column 1` | The file is not JSON (often a UTF-8 BOM from old editors). MCP2API accepts one leading BOM since 0.5.0; otherwise re-save as UTF-8 without BOM. |
| PowerShell JSON quoting errors | See the shell-specific examples in section 8. |
| `setup` targeted the wrong file | Dry run first; use `--target` for isolated configs. |

## 13. Security and limitations

- Local-first: upstream child processes get a cleared environment with only `PATH`, declared variables and required Windows system variables; `MCP2API_TOKEN` is never forwarded.
- HTTP mode requires a bearer token, a matching Host header and no Origin header.
- Do not expose the HTTP server publicly without additional network controls and review.
- Treat tool descriptions and results as untrusted input.
- Upstream executable identity is part of the revision. Content pinning of non-trusted upstreams is supported via `pins`/`grant`.
- Sandboxed (non-trusted-local) execution requires Linux x86-64 with `bwrap`.
- Known workspace limits: `call` without a view returns the full upstream payload by design; use a view when you need less.

## 14. Reproducible benchmarks

A small, deterministic benchmark subset ships in [`bench/`](bench/README.md): dataset generator, workload definitions, commands, correctness oracle, raw observations and interpretation. It measures **JSON byte sizes** only. Tokenizer-measured, provider-reported and end-to-end task savings are not claimed here because they have not been reproduced from public materials.

## License

MIT. See `LICENSE`.
