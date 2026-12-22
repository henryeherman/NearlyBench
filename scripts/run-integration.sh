#!/usr/bin/env bash
# Launches QEMU Cortex-M33 (nb-sim) + nb-app (--headless) inside Docker,
# runs the full Python Integration/HIL test suite + EOL acceptance runner,
# and tears down cleanly.
set -euo pipefail

ELF="/workspace/firmware/build-qemu/zephyr/zephyr.elf"
NB_SIM="/workspace/host/rust/target/debug/nb-sim"
NB_APP="/workspace/host/rust/target/debug/nb-app"

"$NB_SIM" --elf "$ELF" --http-bind 127.0.0.1:8080 > /tmp/ci-nb-sim.log 2>&1 &
SIM_PID=$!
trap 'kill $APP_PID $SIM_PID 2>/dev/null || true' EXIT

for i in $(seq 1 40); do
    if curl -sf http://127.0.0.1:8080/api/v1/health >/dev/null 2>&1; then
        break
    fi
    sleep 0.25
done

"$NB_APP" --rpc 127.0.0.1:4441 --control-http 127.0.0.1:8090 --headless > /tmp/ci-nb-app.log 2>&1 &
APP_PID=$!

for i in $(seq 1 30); do
    if curl -sf http://127.0.0.1:8090/api/v1/health >/dev/null 2>&1; then
        break
    fi
    sleep 0.2
done

echo "=== Running Integration / HIL Test Suite ==="
NB_APP_URL="http://127.0.0.1:8090" python3 /workspace/tests/integration/test_instrument_hil.py

echo "=== Running Live Streaming RPC & Multi-Client HDLC Mux Stress Tests ==="
(cd /workspace/host/rust && NB_RPC_ADDR="127.0.0.1:4441" cargo test -p nearlybench-core --test live_qemu_rpc)

echo "=== Running EOL Manufacturing Acceptance Test ==="
python3 /workspace/tests/eol_acceptance.py --url http://127.0.0.1:8090 --out-dir /tmp
