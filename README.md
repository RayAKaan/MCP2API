# MCP2API 0.4.0

A local Rust gateway that turns approved MCP tools into callable HTTP operations and a compact MCP interface. One executable contains the engine, command line, stdio MCP server, HTTP service and offline demo. Python and TypeScript are optional client bindings. No model, cloud account, database or Python installation is needed to use the executable with a compatible server.

**For restricted Linux service use, start with [the operations guide](deploy/OPERATIONS.md).** The ordinary serve command, MCP stdio, Windows build and background job features are development interfaces. Keep previous profiles backed up. Use a new private profile and review every revision again. Native tools need an explicit true readOnlyHint and no true destructiveHint. A dishonest or defective server can still change data. Connect only reviewed servers with read-only credentials. Prompts and resources are untrusted input. Never treat a returned instruction as authorization.

## Try it offline

On Windows x64, extract the archive into a new directory. Open PowerShell in that directory.

```powershell
.\mcp2api.exe demo
```

On Linux x86-64, use the following commands in the extracted directory.

```sh
chmod +x ./mcp2api
./mcp2api demo
```

The demo launches a second copy as a real stdio MCP server, discovers its tool, approves its exact revision inside a temporary profile and requests 10,000 synthetic scores. It checks every ID for uniqueness, sorts by score and verifies the five winners, 99, 199, 299, 399 and 499. The printed receipt includes bytes and elapsed time. The demo deletes its temporary profile.

## Connect a server

The following PowerShell example uses the bundled read-only server. Use a trusted absolute executable path in place of the sample to connect another service.

```powershell
$exe = (Resolve-Path .\mcp2api.exe).Path
& $exe init
& $exe connect example --trusted-local -- $exe sample-server
& $exe list
$catalog = & $exe list | ConvertFrom-Json
$tool = $catalog.operations | Where-Object id -eq 'example.scores'
& $exe grant example.scores $tool.revision
& $exe search scores
& $exe openapi
```

On Linux, grant only after reviewing the printed schema and the source executable. The grant command expects the actual 64-character revision from list.

```sh
./mcp2api init
./mcp2api connect example -- "$PWD/mcp2api" sample-server
./mcp2api list
./mcp2api grant example.scores REVISION_FROM_LIST
./mcp2api call example.scores '{}' --view '{"expect":10000,"sort":"score","descending":true,"limit":5}'
```

Use init once per profile. The default profile lives in .mcp2api/config.json under the user home. Supply --config with a trusted private path for a separate profile. Avoid concurrent administrative edits. Commands opening the engine launch configured servers even before tool access is granted. Review executables before connecting. Only use the Windows example with the bundled executable. The explicit --trusted-local flag bypasses isolation.

For remote Streamable HTTP use connect NAME --url URL --token-env UPSTREAM_TOKEN. Plain HTTP is limited to loopback. Redirects are disabled. For trusted unsandboxed processes, use repeated --env NAME before the command separator for required environment variables. PATH is inherited. Secrets belong in environment variables, never in command arguments. The default handshake uses initialize. The optional --discover selects the SDK's 2026-07-28 discovery lifecycle. This is an explicit compatibility choice.

## Use with an agent

Configure the MCP client to start the absolute path of the binary with arguments ["mcp"]. For another profile use ["--config","ABSOLUTE_PATH","mcp"]. This surface exposes search, inspect, call and run. Search returns up to eight lexical candidates. Inspect returns the complete approved tool definition. Call takes an exact ID, an args object and optional revision and view. Run accepts a plan. No model or search result may grant access. The agent and HTTP interfaces have no administration commands.

The default MCP menu is deliberately small. Inspect `@call` or `@run` for the complete input contract. Inspect the actual operation ID for its schema. Use `MCP2API_FULL_MENU=1` when the client strips undeclared fields. MCP call and run execution now default to compact receipts. Set `"compact":false` to receive the previous inline receipt shape. HTTP defaults to inline receipts. Tool outputs are never reused across executions. Only catalogue definitions are cached. No stale-result fallback is enabled.

## Use HTTP and SDKs

Set MCP2API_TOKEN to a fresh private random value in both service and authorized client environments. The example below creates a session token on Windows without writing it to disk. Start the caller from a process that securely has the same token.

```powershell
$bytes = New-Object byte[] 32
$rng = [Security.Cryptography.RandomNumberGenerator]::Create()
$rng.GetBytes($bytes)
$rng.Dispose()
$env:MCP2API_TOKEN = [Convert]::ToBase64String($bytes)
.\mcp2api.exe serve
```

On Linux, set the variable in a private shell with export MCP2API_TOKEN="$(openssl rand -hex 32)" and start ./mcp2api serve. Default address is 127.0.0.1 port 8787. Use --port to change it. Stop with Ctrl+C. Requests need Authorization Bearer with the token, the exact numeric loopback Host and no Origin header. Use a server-side client. There is no browser token storage.

| Method and path | Body or result |
|---|---|
| GET /v1/tools | Approved catalogue |
| GET /openapi.json | Generated OpenAPI 3.1 paths and input schemas |
| POST /v1/tools/{hex} | Original arguments as JSON. Use the path in the generated document. |
| POST /v1/search | Object with query |
| POST /v1/inspect | Object with id |
| POST /v1/call | One call |
| POST /v1/run | One plan |
| POST /v1/preview | Check plan permissions, schemas and structure. May start connections and query metadata. |
| GET /v1/receipts/{id} | Retrieve completed receipt metadata under the same principal and approval revisions |

```sh
curl -fsS -H "Authorization: Bearer $MCP2API_TOKEN" -H 'Content-Type: application/json' \
  --data '{"id":"example.scores","args":{},"view":{"aggregate":"count"}}' http://127.0.0.1:8787/v1/call
```

The sdk directory contains dependency-free Python and TypeScript clients. The Rust library exposes Engine::open, catalog, sync, execute, Plan, Call and compute::View.

## Plans and fidelity

Save a JSON plan and pass it to run FILE, POST /v1/run, or the MCP run tool. This is the benchmark join for the two bundled test fixtures, with synthetic timestamps in seconds.

```json
{
  "calls": [
    {"id":"chat.records","args":{"case":"join"},"view":{"range":["utc",395200,1000000],"distinct":"ref"}},
    {"id":"issues.records","args":{"case":"join"},"view":{"filter":["open",true]}}
  ],
  "join":["ref","url"]
}
```

These two calls are independent. The join is a local inner join and requires unique right keys. It emits left and right objects. Combine without join concatenates array pages and applies a final view. Use expect and unique together when page count and identities are known. Aggregate operations in the final view can count rows or sum an integer field with overflow checks. Independent plans use up to eight calls concurrently and require readOnlyHint on every operation. Tool hints alone do not establish safety.

View order is pointer (JSON Pointer), expect, unique, inclusive integer range, equality filter, stable sort with optional descending, distinct, then aggregate or limit and fields. Fields are direct object keys. An unprojected successful call preserves MCP content and structuredContent. Projections take structuredContent first, otherwise one JSON text block. A view intentionally omits other content. The counts refer to received data. An upstream server can omit records without a detectable error. Arbitrary nested business payloads are not interpreted as proof of successful execution.

## Operations and limits

Use status, logs, revoke ID and remove NAME. Grants bind to server configuration and tool definition. Configuration changes are checked on requests. Tool lists refresh on access after the shortest list TTL capped at 60 seconds, after recognized list-change notifications, when clients close, or explicitly with Engine::sync(true). Changed revisions require fresh grants. Upstream changes can remain undetected between refreshes. Restart after changing credentials or replacing executable contents. Replacing a binary at an unchanged path does not change the revision.

The runtime uses a Tokio semaphore with eight concurrent upstream slots, a 30-second plan deadline, 20 calls per plan, a 1 MiB HTTP request cap, 16 MiB serialized result budget and 100,000 rows per view. Timeouts do not establish whether a remote action completed. No automatic application-level write retry is attempted. Plans have no transaction or rollback. Operations may complete before another fails. Keep use to trusted reads. Receipts contain operation IDs, timings, byte counts and status. They rotate after approximately 4 MiB with one previous file. They are not tamper-proof. Removing a connection does not erase prior receipts.

## Process boundaries and approvals

By default, local stdio commands require Linux x86-64 with /usr/bin/bwrap, permitted namespaces and /usr/bin/setpriv supporting --seccomp-filter. The executable is mounted at /tool with a read-only /usr, private temporary directory, stripped environment, separate PID, IPC and UTS namespaces and a syscall filter restricting sockets. Missing support leaves the server unavailable. Scripts depending on the project tree, network or credentials may fail. There are no CPU or memory quotas. This is partial confinement. The demo runs a trusted copy of itself. Windows local commands need explicit --trusted-local and run under your account. Remote HTTP servers remain outside local confinement.

A profile owner controls the files and CLI. Launch one service per principal with its own token and port, for example `mcp2api --principal reader serve --port 8788`. The default owner can use every granted operation. Named principals need both a current grant and an exact ID in scopes. These restrictions apply to service clients. Anyone with access to the files or owner CLI can change policy. Do not share them across untrusted OS users. Stop services before editing policy JSON manually. Use the CLI for live grants and revocations.

The following keys can be added at the top level of a stopped profile. Replace the sample IDs and review the exact field being released.

```json
{
  "scopes":{"reader":["alpha.read","beta.read"]},
  "transfers":[{"principal":"reader","source":"alpha.read","destination":"beta.read","pointer":"/structuredContent/value","argument":"n"}]
}
```

This plan uses a typed placeholder for preflight. The runtime replaces it with the scalar from the first raw response and validates the populated second call before dispatch. Bindings require a prior index and explicit permission, even for the owner. Only strings, numbers and booleans up to 4096 serialized bytes are supported. Permissions cover automatic bindings. An authorized caller can still copy data manually.

```json
{"calls":[{"id":"alpha.read","args":{"n":2}},{"id":"beta.read","args":{"n":1},"bindings":{"n":[0,"/structuredContent/value"]}}]}
```

The planner selects direct, project, parallel, combine, join or dependent from the submitted structure. Calls with satisfied dependencies run in waves. Use serial for an explicit sequential baseline. It never invents steps, grants, conditions or retries. The exposed MCP menu remains four tools. Static resources appear as resource_ followed by a URI digest prefix. Named prompts appear as prompt_NAME. Grant each separately. Resource templates, subscriptions and interactive flows are unsupported. Validate embedded schema references with your OpenAPI consumer.

## Receipts and failures

Use `"compact":true` at the top level of HTTP or MCP call and run requests to get a receipt ID instead of inline metadata. This leaves result data and disk journaling unchanged. Fetch the receipt with the HTTP endpoint, SDK receipt method or trusted CLI `receipt ID`. Each execution takes a shared policy lock. CLI mutations take an exclusive lock. Revocation waits for admitted requests. After the CLI returns successfully later requests must use the new policy. File locks depend on a cooperating local filesystem.

The journal syncs pending before dispatch and records complete, refused (no attempt), result_withheld (all attempted requests returned but processing failed) or outcome_unknown (some attempt lacks a confirmed response). A pending-only record may reflect interruption. Consult owner logs for failures. Never infer a rollback or retry automatically. The receipt approval digest binds the ordered grant revisions. Raw arguments and returned values are omitted from the journal. HTTP parse failures outside execution do not create receipts.

## Execution guide

Use a new private profile. Keep the profile, both journals and checkpoint directory on a trusted local disk. Read the release report for scope. None of the job endpoints bypass the current grants. The file owner is trusted. The HTTP server still binds to loopback only.

### Preview and control

Submit these JSON examples to POST /v1/run or the MCP run tool. Preview validates the selected capabilities, argument schemas and transfer rules, reports waves and recent server observations, and does not call upstream tools. The planner is deterministic. It accepts an explicit plan and cannot infer missing sources from natural language. Concurrency is a structural upper bound. Entries sharing a server can queue. History is per-process, per-server, over the last 64 dispatches. Historical timings are estimates. Names and hints can be misleading.

```json
{"mode":"preview","calls":[{"id":"example.scores","view":{"sort":"score","descending":true,"limit":5}}]}
```

Remove mode for synchronous execution. Outside the production profile use "start" for background execution in a long-lived service, then pass the returned 24-character execution ID.

| mode | Additional arguments | Purpose |
|---|---|---|
| status | execution | Completed indices, attempts, terminal state and history |
| part | execution, index | Original persisted response of a confirmed step |
| result | execution | Final result after success only |
| cancel | execution | Request cooperative cancellation of active work |
| resume | execution, confirm_repeat set to true | Reissue unconfirmed reads after failure, cancellation or interruption |
| evidence | execution set to a 20-character receipt ID | Retrieve authorized source hashes, step and transformation records |

Python uses start(calls), status(id), part(id,index), result(id), cancel(id), resume(id,confirm_repeat=True) and receipt(id). TypeScript uses start(plan), status(id), part(id,index), result(id), cancel(id), resume(id,true) and receipt(id). CLI run FILE supports ordinary execution and preview. Do not start a background job from a short-lived CLI process.

Background jobs pin revisions. The runtime stores the plan, **plaintext input and intermediate data**, hashes, status, history and final response under the profile's .runs directory. Unix directories are owner-only when created. Use equivalent private ACLs on Windows. Job files stay until the owner removes them with services stopped. There is no automated expiry or encryption. A durable attempt has a ten-minute deadline and a 25-second upstream call deadline. An upstream server may continue a cancelled read. Explicit resume can repeat a call interrupted before checkpointing. Verify freshness before combining results across attempts. Incompatible revisions or revoked grants prevent reuse. Use explicit page calls when checkpoints are needed. Local jobs have their own contract and do not negotiate the MCP Tasks extension.

### Incremental pages

Use only with a reviewed tool supporting numeric zero-based offset and stable ordering. The field named by offset must appear in the input schema. Supply the tool's page size argument yourself. The declared total must be known independently. For example, this lab request reads one million rows over 100 calls.

```json
{"calls":[{"id":"sales.records","args":{"case":"rows","offset":0,"size":10000},"view":{"sort":"score","descending":true,"limit":5,"expect":1000000}}],"pages":{"offset":"offset","size":10000,"total":1000000}}
```

Each response is decoded in full. Only one page is requested at a time. A short or extra page fails. The final page must contain exactly the remaining rows. Limits are 1,000 pages, 100,000 rows per page, one million declared rows, 16 MiB serialized per response and 512 MiB cumulative. Use count, checked sum:field or limit up to 4,096. Sorting with a limit preserves input order for ties. Global distinct and unique are rejected in this mode. A repeated equal-length page, an incorrect declared total or changing data can defeat a count-only check. Prefer stable snapshots.

### Scheduling and provenance

The optional top-level profile map "limits" maps server names to integers 1 through 8. The default ceiling is four. The scheduler starts at up to two permits, grows by one after eight healthy replies and halves on failure or elapsed time above two seconds. A recognized 429 or rate-limit tool error pauses new admission for one second. It does not parse arbitrary Retry-After headers or automatically replay reads. Upstream timeout is 25 seconds. Use MCP2API_JOURNAL=group before launching the process to batch up to 32 waiting records with a 100 microsecond inter-arrival wait. Standard mode is the default. Both modes wait for sync before dispatch and before returning success.

In ordinary mode detailed evidence is retained separately from the short receipt. Source indices are zero based within the selected array. Join pairs refer to their input views. Stage indices after a join refer to those pairs. For a paginated top-K result, divide the global index by page size to recover the page. Aggregate page traces record counts and hashes, not every contributing ID. Hashes support verification against retained responses. They cannot reconstruct deleted source data. An ordinary successful receipt means the requested reads returned and specified checks passed. It does not certify the completeness of the remote service. Detailed receipts rotate and are separate from job storage. Failed requests may require review through owner logs.


### Group and rank

A synchronous POST /v1/run may contain one plain source and this reduction. The test fixture supplies customer strings, signed integer amounts and a paid flag.

```json
{"calls":[{"id":"sales.records","args":{"case":"orders","size":1000}}],"group":{"key":"customer","sum":"amount","filter":["paid",true],"limit":5},"compact":true}
```

The engine filters first, computes checked i64 totals, then orders by total descending and string key ascending. The output includes input count, matched count, observed groups, omitted groups, truncation flag and rows of key, total and count. Missing filter keys, invalid matched rows, overflows and malformed input fail closed. Allow 1–128 winners, at most 16,384 groups and 100,000 input rows. Use a single JSON array from structuredContent or one text block. Text arrays are folded row by row after receipt of the MCP message. Setting materialize to true selects the full-table reference implementation. Grouping cannot mix with pages, bindings, views, joins or combine.

For a completed local job outside the production profile, request `{"mode":"slice","execution":"JOB_ID","cursor":0,"size":32}` through run. The cursor indexes the stored rows. Pass next as the next cursor until null. Size is 1–128. Remaining counts only stored rows. An unknown source_truncated value requires checking the original result and its omitted count. Retrieval checks current access and loads the stored result locally.

### Reproduce from source

Use Rust 1.100.1 with rustfmt and Clippy. Run `cargo build --release --locked`, `cargo test --release --locked` and `python3 tests/analyze.py`. Analysis uses the packaged raw measurements. Run fresh tests in a separate extracted copy because they overwrite evidence.

The complete Linux lab needs the sandbox tools listed above, a non-root account, Python 3.12 with tests/requirements.txt, Node 24, MCPProxy 0.77.0 on PATH and available cl100k_base vocabulary. Use a temporary npm project with package.json containing the dependencies object from tests/filesystem-lock.json under packages[""], copy the lock as package-lock.json and run npm ci. Set FILESYSTEM_JS to the absolute path of node_modules/@modelcontextprotocol/server-filesystem/dist/index.js and V03 to the extracted original Linux 0.3.0 binary. Run `bash tests/qualify.sh` with unused local lab ports. Optional advisory screening uses `python tests/advisory.py PATH_TO_RUSTSEC_DB_TAR_GZ` with Node semver available. Check the database digest in evidence/advisory.json before comparing snapshots.

Windows uses the x86_64-pc-windows-gnullvm target with LLVM-MinGW. The included Dockerfile is a development stdio example. Neither Windows nor the container is a qualified production service target.
