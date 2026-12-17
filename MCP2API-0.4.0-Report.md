# MCP2API 0.4.0 • release qualification

16 December 2026 · Rust 1.100.1 · Linux x86-64

**Decision — ready for a controlled single-host rollout after site acceptance.** The tested production profile is a non-root loopback HTTP service, one trusted client identity, one private profile, reviewed read-only grants and a sandboxed local upstream. This release was exercised locally. No customer host, system service, public endpoint or live account was changed. Start with deploy/OPERATIONS.md. Use a new profile and verify actual upstream answers before handling production data.

The main gain is keeping large intermediate arrays inside the gateway. When a client can do the same computation locally, a direct client remains competitive. A single small read favors native MCP. Use the gateway when scoped access, receipts, workflow execution or compact results justify the extra work.

## What passed

| Check | Observed outcome |
|---|---|
| Rust | 26 tests passed, zero failed or ignored. Formatting and release Clippy with warnings denied passed. |
| Restricted startup | Rejected short token, owner identity, public file or directory permissions, trusted-local bypass, invalid executable digest and missing review. |
| HTTP | Host, Origin and bearer checks, body-size rejection, per-route access, readiness, metrics, SIGTERM, restart, receipt retrieval and revocation passed. All 32 slots occupied produced 503 with Retry-After on the next request. Recovery passed. |
| Load | 256/256 correct with eight callers ranking 10,000 synthetic scores per request. 158.44 requests/s. Median 46.94 ms, p95 76.58, p99 105.15. Short burst only. |
| Policy | 24 refusals before dispatch across four wire cases. Transfer allowlist, scope filtering, revision drift, interruption and audit state tests passed. Revocation waits for admitted reads. |
| Discovery | Five successive reads issued five tool calls and zero extra listings. A 600 ms expiry caused one additional list. A change signal caused another and a changed revision was denied. No cross-call response caching. |
| Scale | 5,000 tools tested. Warm lexical search took 502 ms in that sample. One million rows in 100 pages took 6.09 s with correct winners. A short page failed. The adaptive limit dropped from four to two after a rate-limit response and recovered. |
| Local development jobs | Cancellation, interruption, confirmed resume, checkpoint reuse, cursor reassembly and revoked retrieval passed. Production disables these plaintext jobs. |
| Integration | Stdio and Streamable HTTP fixtures passed initialize 2025-11-25 and discover 2026-07-28 with paged tools, resources and prompts. Python MCP, FastMCP HTTP, generated routes, CLI and both SDK smoke tests passed. Node filesystem 2.4.3 read a known file via both lifecycles in trusted development mode. |

## Model-facing measurements

Using cl100k_base on serialized definitions, arguments and result text. Native FastMCP's 250-tool menu measured 22,002 tokens. The four-tool menu measured **157**, down **83.5%** from the 950-token 0.3.0 interface. A native single-tool menu in the orders test used just 66. With a known ID, a simple read cost a median 47 tokens for arguments and returned text, excluding menu. The larger run schema is available via inspect. Clients enforcing a closed argument list can opt into the full menu.

For 1,000 synthetic orders the task was to filter paid orders, sum by customer and select five winners. Every arm passed the same oracle. Values below are medians. First use adds observed search and inspection arguments and results. Known use includes one menu, one execution request and one result. The combined first-use discovery components were 24, 125 and 688 tokens. There were no additional intermediate model calls during execution.

| Route | Menu | Execution args | Result text | Known use | First use |
|---|---:|---:|---:|---:|---:|
| Native raw | 66 | 10 | 22,003 | 22,079 | 22,079 |
| 0.3.0 raw | 950 | 17 | 24,297 | 25,264 | 25,414 |
| 0.4.0 full menu and materialized grouping | 1,052 | 49 | 259 | 1,360 | 1,511 |
| Compact menu only | 157 | 49 | 261 | 467 | 1,304 |
| Compact receipt only | 1,052 | 45 | 109.5 | 1,206.5 | 1,359.5 |
| Incremental grouping only | 1,052 | 44 | 264 | 1,360 | 1,511 |
| Combined | 157 | 40 | 108.5 | 305.5 | 1,142.5 |

Combined known-use context fell 98.6% versus handing native raw results to a model. First use fell 94.8%. The comparison assumes raw data enters context. A client-side reducer can also hide raw results. These are deterministic tool transcripts, excluding provider framing, model reasoning, conversation replay and final prose. No paid model or measured billing. No cost-per-correct-model-completion claim. The test made one upstream call per execution in every arm. Native and 0.3 timings include Python reduction for answer comparison.

## Timing and memory

| Workload | Native | 0.3.0 | 0.4.0 |
|---|---:|---:|---:|
| Small stdio read, p50 / p95 / p99 ms | 1.15 / 5.58 / 21.91 | 2.73 / 11.24 / 39.85 | 2.69 / 10.67 / 19.46 |
| Parallel two-server join, median ms | 12.45 | 13.93 | 13.62 |
| 1,000 paid-order fixture rows before filtering, median ms | 5.78 | 8.00 | 6.28 |
| 50,000 order rows, median ms | 297.85 | 512.82 | 180.46 |
| 100,000-row HTTP ranking, median ms | — | 217.03 | 230.51 |

The last workload regressed 6.2%. An unchanged ranking algorithm and a noisy shared host limit attribution. Twenty reads split between two upstreams took 109.11 ms scheduled and 224.66 ms serially in 0.4.0. The two-server join required one gateway request and two upstream reads. Native used two concurrent calls. The 0.4.0 serial join took 24.62 ms. All returned the same joined rows.

For 50,000 orders the median Rust service high-water mark fell from 73,522 to 44,370 KiB across four fresh processes per mode. Median processing time fell from 106.42 to 35.75 ms. Each mode received the entire MCP message. Incremental JSON folding avoids holding all decoded rows at once. It has bounded group cardinality. Existing structured arrays are already materialized. This test measured process RSS and elapsed stages, excluding upstream memory. It does not measure allocations or total CPU per arm.

**Alternative architecture.** MCPProxy direct routing plus an external Python reducer returned the same 67-token normalized answer. Over 30 interleaved measured runs per route on 1,000 rows, its median was 106.40 ms versus 15.24 ms for gateway HTTP. The proxy returned 100,949 text bytes to the reducer. The gateway returned a 305-byte compact envelope. The Python MCP Streamable HTTP client and the gateway JSON HTTP client have different transport costs. Both servers still read the full data. This is a comparison of these two complete routes, with no intrinsic token advantage once both reduce data outside the model. Payload sizes exclude framing and are not packet counts.

## Reproduction and decision limits

See evidence/summary.json, raw observations and tests/analyze.py. The stdio comparison covered 1,618 timed checked calls including delayed, concurrent and payload cases. Its short-read arms use full receipts, 100 measurements each. The grouping experiment uses eight measured calls per size per arm after warmup and fixed arm order. HTTP rankings use 15 interleaved samples per size per release. Tail values from small groups are descriptive only. Variability, client choice, data distribution and a shared runner preclude universal speed claims. The experiment covers selected combinations. It does not establish a global optimum or an exhaustive compatibility matrix.

Linux grew from 17,690,672 to 17,966,664 bytes, about 1.6%. Cargo.lock changed only the project version. An offline comparison of 277 locked packages against a RustSec snapshot yielded 83 matching advisory comparisons and one unmaintained dependency flag for chrono 0.4.46, RUSTSEC-2026-0543. This limited script uses Node semver. Refresh the snapshot and run a formal dependency review before site approval. No independent security certification, sustained soak, signed distribution or live TLS upstream qualification was performed.

The systemd template passed syntax verification with a staged executable. The actual unit was not started under systemd here. Windows x64 was cross-compiled and inspected only. Do not treat Windows, containers, network-facing, multi-tenant or write-enabled deployments as qualified. The service depends on a trusted operator, private local disk and reviewed upstreams. Hashes cannot replace filesystem integrity, read-only credentials or a retention policy. A grant or server annotation cannot prove upstream behavior. Review missing grants, unknown outcomes, pending receipts and observed error rates before increasing traffic.
