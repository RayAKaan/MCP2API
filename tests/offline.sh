#!/usr/bin/env bash
# Owner-only, throwaway profile for a complete round trip.
set -eu
binary="$(cd "$(dirname "$1")" && pwd)/$(basename "$1")"
root=$(mktemp -d)
trap 'rm -rf "$root"' EXIT
gateway() { "$binary" --config "$root/private.json" "$@"; }
gateway init
gateway connect local -- "$binary" sample-server
hash=$(gateway list | python3 -c "import sys,json; print(json.load(sys.stdin)['operations'][0]['revision'])")
if gateway call local.scores 2>/dev/null; then exit 1; fi
gateway grant local.scores "$hash"
gateway call local.scores '{}' --view '{"aggregate":"count","unique":"id","expect":10000}' | python3 -c "import sys,json; assert json.load(sys.stdin)['result']['value']==10000"
gateway revoke local.scores
if gateway call local.scores 2>/dev/null; then exit 1; fi
gateway remove local
gateway status
echo 'Offline grant and revoke passed'
