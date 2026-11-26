#!/usr/bin/env bash
# SPDX-FileCopyrightText: the Atalanta authors
# SPDX-License-Identifier: AGPL-3.0-only

# Per-step duration and settle time of the iOS smoke suite
# (tests/smoke/ios-settings.yaml) on a booted simulator, with WebDriverAgent
# and with AtalantaRunner, ROUNDS runs each after one warm-up run. The
# runner is kept between runs (ATALANTA_KEEP_WDA=1), so the numbers are warm.
#
#   DEVICE=<simulator udid> ROUNDS=10 ./scripts/measure/ios-smoke.sh
source "$(dirname "$0")/lib.sh"
dir="$(out_dir ios-smoke)"
suite="$REPO_ROOT/tests/smoke/ios-settings.yaml"
export ATALANTA_KEEP_WDA=1
for runner in wda atalanta; do
    if [[ $runner == atalanta ]]; then export ATALANTA_IOS_RUNNER=atalanta; else unset ATALANTA_IOS_RUNNER; fi
    ROUNDS=1 run_variant "warmup-$runner" "$suite" "$dir"
    run_variant "$runner" "$suite" "$dir"
done
summarize "$dir" wda atalanta
