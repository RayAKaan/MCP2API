#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p evidence
target/release/mcp2api --version
target/release/mcp2api demo >evidence/demo.json
bash tests/offline.sh target/release/mcp2api
for task in isolation matrix boundaries states remote trial catalog; do
  python -u "tests/$task.py"
done
