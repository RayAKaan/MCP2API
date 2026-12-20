# Benchmark subset

Small, deterministic and dependency-free (Python 3 + the `mcp2api` binary).

```bash
python bench/run.py                       # uses mcp2api from PATH or target/release
python bench/run.py --mcp2api ./mcp2api.exe --json bench/observations.json
```

## Contents

- **Dataset generator**: the built-in `sample-server` produces a fixed dataset (`id=i, score=i%100`, 10,000 rows). No random seed is involved.
- **Workload definitions**: `W1_full` (no view), `W2_top5` (sort/desc/limit), `W3_distinct_scores` (`distinct`), `W4_count` (`aggregate: count`).
- **Correctness oracle**: expected rows are computed independently in `run.py`, not taken from MCP2API.
- **Tokenizer identity**: none. Only JSON byte counts are reported.
- **Representative observations**: `observations.json` (one machine, one binary; re-run for your own).

## Interpretation

- `stdout_bytes` includes the receipt plus result JSON on stdout.
- `receipt_source_bytes` / `receipt_result_bytes` are MCP2API's measured upstream payload and projected result sizes.
- `stdout_reduction_pct` compares projected stdout to full stdout. It is a **byte** reduction.

## Known limitations

- Byte counts are not token counts; no tokenizer is applied.
- One upstream tool and one dataset; this is a subset, not the full qualification suite.
- Latency is not measured here (see the evaluation notes for separate micro-measurements).
