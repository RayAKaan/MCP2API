#!/usr/bin/env python3
"""Deterministic, dependency-free MCP2API benchmark subset.

Measures JSON byte sizes for a full upstream result vs locally projected
results, and checks each projection against an independent oracle.

Usage:
    python bench/run.py [--mcp2api PATH] [--json OUT]

No network, credentials or model access are used.
"""
import argparse
import json
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

ROWS = 10_000


def oracle_top5():
    # sample-server returns id=i, score=i%100. Highest score is 99.
    rows = [{"id": i, "score": i % 100} for i in range(ROWS)]
    rows.sort(key=lambda r: (-r["score"], r["id"]))
    return rows[:5]


def oracle_distinct_scores():
    return sorted({i % 100 for i in range(ROWS)})


def find_bin(explicit):
    if explicit:
        return explicit
    env = os.environ.get("MCP2API_EXE")
    if env:
        return env
    found = shutil.which("mcp2api")
    if found:
        return found
    here = Path(__file__).resolve().parent.parent / "target" / "release"
    for name in ("mcp2api.exe", "mcp2api"):
        if (here / name).exists():
            return str(here / name)
    sys.exit("mcp2api binary not found; pass --mcp2api or set MCP2API_EXE")


def run(exe, *args, cwd):
    r = subprocess.run([exe, *args], cwd=cwd, capture_output=True, text=True)
    if r.returncode != 0:
        sys.stderr.write(r.stdout + r.stderr)
        raise SystemExit(f"command failed ({r.returncode}): {' '.join(args)}")
    return r.stdout


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--mcp2api")
    ap.add_argument("--json")
    a = ap.parse_args()
    exe = find_bin(a.mcp2api)
    observations = {
        "mcp2api": subprocess.run([exe, "--version"], capture_output=True, text=True).stdout.strip(),
        "tokenizer": "none (byte counts only)",
        "dataset": {"generator": "sample-server (deterministic: id=i, score=i%100)", "rows": ROWS},
        "workloads": [],
    }
    with tempfile.TemporaryDirectory() as td:
        cfg = str(Path(td) / "bench.json")
        run(exe, "init", "--config", cfg, cwd=td)
        run(exe, "connect", "--config", cfg, "bench", "--trusted-local", "--", exe, "sample-server", cwd=td)
        rev = json.loads(run(exe, "list", "--config", cfg, cwd=td))["operations"][0]["revision"]
        run(exe, "grant", "--config", cfg, "bench.scores", rev, cwd=td)

        cases = [
            ("W1_full", None, None),
            ("W2_top5", {"sort": "score", "descending": True, "limit": 5}, lambda rows: rows == oracle_top5()),
            ("W3_distinct_scores", {"distinct": "score"}, lambda rows: sorted(r["score"] for r in rows) == oracle_distinct_scores()),
            ("W4_count", {"aggregate": "count"}, lambda rows: rows == ROWS),
        ]
        full_bytes = None
        for name, view, check in cases:
            args = [exe, "call", "--config", cfg, "bench.scores", "{}"]
            if view is not None:
                args += ["--view", json.dumps(view)]
            r = subprocess.run(args, cwd=td, capture_output=True, text=True)
            if r.returncode != 0:
                sys.stderr.write(r.stdout + r.stderr)
                raise SystemExit(f"{name} failed")
            out_bytes = len(r.stdout.encode())
            payload = json.loads(r.stdout)
            result = payload.get("result", {})
            rows = result.get("rows", []) if isinstance(result, dict) else []
            if name == "W1_full" and isinstance(result, dict) and "content" in result:
                rows = [None] * ROWS  # raw upstream payload returned in full
            receipt = payload.get("receipt", {})
            if name == "W1_full":
                full_bytes = out_bytes
            if name == "W4_count":
                ok = payload.get("result", {}).get("value") == ROWS
            else:
                ok = check(rows) if check else None
            observations["workloads"].append({
                "name": name,
                "view": view,
                "stdout_bytes": out_bytes,
                "receipt_source_bytes": receipt.get("source_bytes"),
                "receipt_result_bytes": receipt.get("result_bytes"),
                "rows_returned": len(rows),
                "oracle": ok,
            })
        for w in observations["workloads"]:
            if w["name"] != "W1_full" and full_bytes:
                w["stdout_reduction_pct"] = round(100 * (1 - w["stdout_bytes"] / full_bytes), 2)
    text = json.dumps(observations, indent=2)
    print(text)
    if a.json:
        Path(a.json).write_text(text + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
