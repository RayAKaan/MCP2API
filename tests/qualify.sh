#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p evidence
cargo fmt --check
cargo build --release --locked
cargo test --release --locked >evidence/rust.txt 2>&1
cargo clippy --release --locked --all-targets -- -D warnings >evidence/clippy.txt 2>&1
bash tests/verify.sh | tee evidence/regression.txt
python tests/production.py | tee evidence/production.txt
python tests/features.py | tee evidence/features.txt
python tests/lifecycle.py
python tests/real.py "${FILESYSTEM_JS:?set to the filesystem server entry point}"
python tests/scale.py
for task in frontier full cross context; do
  python "tests/$task.py" "${V03:?set to path of original 0.3.0 Linux executable}"
done
python tests/simple.py
python tests/memory.py
python tests/proxy.py
python tests/analyze.py
