# Benchmarks (measured)

## Token efficiency (T2, cl100k_base approximation via harness)
Source: `H:\MCP2API-Qualification\qualification\raw\workloads-summary.json` (0.4.0/0.5.0-compatible workload harness reruns, 13 workloads, all correct).

| Metric | Value |
|---|---:|
| Workloads correct | 13/13 |
| Mean MCP2API-attributable response tokens | 2753.5 |
| Median | 118 |
| p90 | 12570 |
| p95 | 21996 |
| Max | 21996 |
| <500 tokens | 11/13 (84.6%) |
| <1000 tokens | 11/13 (84.6%) |
| >1000 tokens | 2/13 |

Outliers are payload-driven: `W05_distinct_customers` (997-row requested result) and `W13_big_scalar` (100KB scalar limitation case). Tiny-call overhead exists but remains small (`W07` 52 vs native 11, `W08` 50 vs 11).

## Functional qualification (0.5.0, local Windows)
- `cargo test --workspace --release --locked`: PASS
- Harness correctness: 76/76 PASS
- Harness resilience: 50/50 PASS
- Harness compatibility: 37/37 PASS

## Not measured / blocked
- Provider T1 token traces (no credentials/budget).
- External competitor live runs (Anthropic PTC/Cloudflare/Goose runtime creds unavailable).
- Linux confinement/systemd/SIGTERM production qualification (Windows host).
- 24-hour sustained operation (not run in this session).
