# Configuration

`mcp2api init --config <file>` creates a private empty configuration. The file is JSON:

```json
{
  "servers": {
    "demo": {
      "command": "C:/tools/mcp2api.exe",
      "args": ["sample-server"],
      "env": [],
      "url": null,
      "token_env": null,
      "discover": false,
      "trusted_local": true
    }
  },
  "grants": {"demo.scores": "<revision>"},
  "scopes": {},
  "transfers": [],
  "limits": {},
  "reviewed": {},
  "pins": {}
}
```

## Fields

- `servers.<name>`: upstream MCP server.
  - `command` + `args`: stdio server command (absolute path recommended).
  - `url`: HTTP MCP endpoint (HTTPS, or HTTP on loopback only).
  - `token_env`: environment variable holding a bearer token for HTTP upstreams.
  - `env`: extra environment variable names passed to a trusted-local child.
  - `discover`: use MCP discovery lifecycle instead of plain initialize.
  - `trusted_local`: run the command directly (no sandbox). Without it, Linux x86-64 sandboxing via `bwrap` is required.
- `grants`: operation id -> approved revision. A grant is valid only for that exact revision.
- `scopes`: principal -> list of operation ids (for `--principal` other than `owner`).
- `transfers`, `limits`: advanced scheduling and per-server concurrency limits.
- `reviewed`: the tool definition you reviewed at grant time (drift is reported against it).
- `pins`: server name -> expected executable SHA-256 for non-trusted upstreams.

## Files next to the config

- `<config>.policy.lock`, `<config>.audit.lock`: lock files.
- `<config>.receipts.jsonl`: append-only receipts. Read one with `mcp2api receipt <id>`.
- `<config>.runs/`: multi-step execution checkpoints.

## Environment

- `MCP2API_TOKEN`: required for `serve` (32+ visible ASCII characters). Never forwarded to upstreams.
- `MCP2API_FULL_MENU=1`: expose the full tool menu over MCP.
- `MCP2API_JOURNAL`: journal mode for advanced deployments.

## Encoding

UTF-8 JSON. A single leading UTF-8 BOM is accepted (0.5.0+) and the file is never rewritten during validation.
