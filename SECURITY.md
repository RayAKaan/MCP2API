# Security

## Scope
MCP2API is a local-first MCP gateway. Default use: run locally, connect trusted local MCP servers, expose HTTP only on loopback with a bearer token when needed.

## Defaults / controls
- HTTP API binds to `127.0.0.1` and requires `MCP2API_TOKEN` (>=32 visible ASCII chars) for `serve`.
- Host header must match bound address; requests with `Origin` are rejected.
- Auth covers all routes (including health/metrics) in HTTP mode.
- Upstream child processes are launched with `env_clear()`; only PATH + explicitly declared env vars are passed (Windows also receives required system vars for process startup). `MCP2API_TOKEN` is never passed to upstreams.
- Request body limit 1 MiB; bounded concurrency/admission (503 + Retry-After when overloaded).
- Config/grant/revoke operations use policy lock; receipts are append-only JSONL with integrity fields.
- Setup never silently edits configs; OpenCode auto-apply requires `--apply --yes`, creates backup, refuses duplicate entry.

## Unsupported / caution
- Do not expose MCP2API publicly without explicit authentication/network controls and a reviewed deployment.
- Linux production confinement/sandbox is a separate qualified mode; Windows development behavior is not proof of Linux confinement.
- Treat MCP tool descriptions/results as untrusted input.
- Do not store secrets in config files unless necessary; prefer env vars.

## Reporting
Report security issues privately to the maintainer before public disclosure.
