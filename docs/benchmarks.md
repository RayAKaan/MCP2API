# Benchmarks

Only reproducible measurements are published here. Run them yourself with [`bench/`](../bench/README.md).

## What is measured

- **Byte reduction** (deterministic, reproducible): JSON payload bytes returned by the upstream tool vs bytes returned after local projection. This is a data-size measurement, not a token or cost measurement.
- **Correctness oracle**: projected rows must equal the independently computed expected rows.

## What is NOT measured / blocked

- **Tokenizer-measured reduction**: no tokenizer run is included yet (tokenizer identity must be pinned before claiming it).
- **Provider-reported reduction**: needs provider usage data from live model sessions (no credentials/budget here).
- **End-to-end task performance**: needs model runs and a task harness.
- **Competitive comparison with native MCP / other gateways**: requires controlled equivalent environments; not established.

Do not read the byte figures as token savings, cost savings, or model-context savings. A 99% byte reduction is not a 99% token saving.

## Internal qualification evidence

Correctness, resilience and compatibility harness results and the full workload evidence are maintained outside the source release in the project's qualification workspace; they are not included in this package and are not claimed as publicly reproducible.
