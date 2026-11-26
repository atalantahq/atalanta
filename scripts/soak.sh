#!/usr/bin/env bash
# SPDX-FileCopyrightText: the Atalanta authors
# SPDX-License-Identifier: AGPL-3.0-only

# Run one suite N times and report passed / failed / flaky counts.
# Usage: soak.sh <suite> <n> [extra atalanta run args...]
set -euo pipefail

cd "$(dirname "$0")/.."

usage() {
    echo "usage: $0 <suite> <n> [extra atalanta run args...]" >&2
    exit 2
}
[[ $# -ge 2 ]] || usage
SUITE="$1"
N="$2"
shift 2
[[ "$N" =~ ^[1-9][0-9]*$ ]] || usage

ATALANTA="${ATALANTA:-target/debug/atalanta}"
[[ -x "$ATALANTA" ]] || ATALANTA="$(command -v atalanta || true)"
if [[ -z "$ATALANTA" ]]; then
    echo "error: atalanta binary not found (build it, or set ATALANTA)" >&2
    exit 2
fi

SOAK_DIR="${SOAK_DIR:-$(mktemp -d)}"

passed=0
failed=0
flaky=0

for (( i=1; i<=N; i++ )); do
    dir="$SOAK_DIR/run-$i"
    mkdir -p "$dir"
    rc=0
    "$ATALANTA" run "$SUITE" --report json --artifacts-dir "$dir" "$@" >"$dir.log" 2>&1 || rc=$?
    is_flaky=0
    if [[ -f "$dir/results.json" ]]; then
        if python3 -I -c 'import json,sys
d=json.load(open(sys.argv[1]))
sys.exit(0 if any(t.get("status")=="retried" for t in d.get("tests",[])) else 1)' "$dir/results.json"; then
            is_flaky=1
        fi
    fi
    if [[ $rc -eq 0 ]]; then
        passed=$((passed + 1))
        if [[ $is_flaky -eq 1 ]]; then
            flaky=$((flaky + 1))
            echo "run $i/$N: passed (flaky)"
        else
            echo "run $i/$N: passed"
        fi
    else
        failed=$((failed + 1))
        echo "run $i/$N: failed"
    fi
done

echo "passed $passed, failed $failed, flaky $flaky of $N runs"
echo "results: $SOAK_DIR"

python3 -I - <<'PY' "$SOAK_DIR" "$N"
import json, os, sys
from collections import defaultdict
base, n = sys.argv[1], int(sys.argv[2])
failed = defaultdict(int)
retried = defaultdict(int)
for i in range(1, n + 1):
    p = os.path.join(base, f"run-{i}", "results.json")
    if not os.path.exists(p):
        continue
    with open(p) as f:
        data = json.load(f)
    for t in data.get("tests", []):
        st = t.get("status")
        name = t.get("test_name")
        if st == "failed":
            failed[name] += 1
        elif st == "retried":
            retried[name] += 1
rows = []
for name in set(list(failed) + list(retried)):
    rows.append((failed.get(name, 0), retried.get(name, 0), name))
rows.sort(key=lambda r: (-r[0], -r[1], r[2]))
if rows:
    print("failed retried test")
    for f, r, name in rows:
        print(f"{f} {r} {name}")
PY

if [[ $failed -gt 0 ]]; then
    exit 1
fi
exit 0
