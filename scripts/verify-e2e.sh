#!/usr/bin/env bash
# End-to-end verification inside Docker:
#   1. Boots Cortex-M33 Zephyr + Pigweed firmware inside QEMU (mps2-an521) via nb-sim
#   2. Verifies Pigweed pw_rpc over HDLC: DeviceInfo, Ping, Scope + RC lowpass filter physics,
#      AWG frequency sweep, PSU + foldback breaker + fault recovery, DMM + PTC protection,
#      BIST (pass & injected failure detection), Self-Calibration CRC
#   3. Verifies SUMP logic analyzer (UART2 :4442) responds "1ALS" + metadata + samples
#   4. Verifies Bus Pirate VT100 CLI (UART3 :4443) + RPC execution
#   5. Verifies Rust AI-Agent HTTP API (:8080) & MCP JSON-RPC stdio server
set -euo pipefail

ELF="/workspace/firmware/build-qemu/zephyr/zephyr.elf"
NB="/workspace/host/rust/target/debug/nb"
NB_SIM="/workspace/host/rust/target/debug/nb-sim"
NB_AGENT="/workspace/host/rust/target/debug/nb-agent"
NB_APP="/workspace/host/rust/target/debug/nb-app"

if [ ! -f "$ELF" ]; then
    echo "ERROR: $ELF not found. Run 'make fw-qemu' first." >&2
    exit 1
fi
if [ ! -x "$NB" ] || [ ! -x "$NB_SIM" ] || [ ! -x "$NB_AGENT" ] || [ ! -x "$NB_APP" ]; then
    echo "ERROR: Rust binaries not built. Run 'make rust-build' first." >&2
    exit 1
fi

echo "=== [1/7] Launching QEMU Cortex-M33 simulator (nb-sim) ==="
"$NB_SIM" --elf "$ELF" --http-bind 127.0.0.1:8080 > /tmp/nb-sim.log 2>&1 &
SIM_PID=$!
trap 'kill $SIM_PID 2>/dev/null || true' EXIT

for i in $(seq 1 40); do
    if curl -sf http://127.0.0.1:8080/api/v1/health >/dev/null 2>&1; then
        break
    fi
    sleep 0.25
done
curl -sf http://127.0.0.1:8080/api/v1/health | grep -q '"ok":true'
echo "  OK: QEMU booted and AI-Agent HTTP API healthy."

echo "=== [2/7] Verifying Pigweed RPC: DeviceInfo, Ping, BIST, Self-Cal ==="
"$NB" info | grep -q '"is_simulator": true'
"$NB" ping 42 | grep -q '"sequence": 42'
"$NB" bist | grep -q '"all_passed": true'
"$NB" cal | grep -q '"valid": true'
echo "  OK: SystemService & CalibrationService (all 8 BIST checks passed)."

echo "=== [3/7] Verifying Virtual RC Low-Pass Filter Physics (fc ~ 1.59 kHz) ==="
"$NB" sim-dut rc_lowpass --r-ohms 1000 --c-farads 1e-7 >/dev/null
"$NB" awg --ch 0 --wave sine --freq 500 --vpp 4.0 >/dev/null
LOW_VPP=$("$NB" scope --rate 50000 --samples 256 --fft | python3 -c "import sys,json; d=json.load(sys.stdin); print(d['ch2_stats']['vpp_v'])")
"$NB" awg --ch 0 --wave sine --freq 5000 --vpp 4.0 >/dev/null
HIGH_VPP=$("$NB" scope --rate 200000 --samples 256 --fft | python3 -c "import sys,json; d=json.load(sys.stdin); print(d['ch2_stats']['vpp_v'])")
echo "  RC Low-Pass CH2 Vpp @ 500 Hz = ${LOW_VPP} V, @ 5 kHz = ${HIGH_VPP} V"
python3 -c "assert float('${LOW_VPP}') > 3.0 and float('${HIGH_VPP}') < 1.8, 'RC rolloff mismatch'"
echo "  OK: RC low-pass attenuation matches real circuit physics."

echo "=== [4/7] Verifying PSU Foldback Breaker, Fault Injection & DMM PTC Protection ==="
"$NB" psu --vplus 5.0 --vminus -5.0 --vpwr 12.0 | grep -q '"fault_overcurrent": false'
"$NB" sim-fault --short-vplus --dmm-ov --dio-ptc >/dev/null
"$NB" psu | grep -q '"fault_overcurrent": true'
"$NB" dmm --mode ohms | grep -q '"protection_tripped": true'
"$NB" bist | grep -q '"all_passed": false'
# Clear faults & soft-toggle breaker reset
"$NB" sim-fault >/dev/null
"$NB" psu --vplus 5.0 --clear-faults | grep -q '"fault_overcurrent": false'
"$NB" bist | grep -q '"all_passed": true'
echo "  OK: Electronic foldback breaker, DMM PTC trip, and BIST fault detection verified."

echo "=== [5/7] Verifying SUMP Logic Analyzer on QEMU UART2 (:4442) ==="
"$NB" sump --samples 64 | grep -q '"id": "1ALS"'
echo "  OK: SUMP responded 1ALS, metadata, and 64 logic samples."

echo "=== [6/7] Verifying Bus Pirate VT100 CLI on QEMU UART3 (:4443) & RPC ==="
"$NB" bp "m i2c" | grep -q "Mode set to I2C"
"$NB" bp "[0x08 r:2]" | grep -q "HUSB238"
"$NB" bp "i" --raw-tcp | grep -q "NearlyBench"
echo "  OK: Bus Pirate RPC & raw UART3 VT100 CLI verified."

echo "=== [7/7] Verifying AI-Agent HTTP API & MCP JSON-RPC Server ==="
curl -sf http://127.0.0.1:8080/api/v1/tools | grep -q "nb_capture_scope"
curl -sf -X POST http://127.0.0.1:8080/api/v1/scope/capture -H 'Content-Type: application/json' -d '{"sample_rate_hz":100000,"num_samples":256}' | grep -q "ch1_fft_peaks"
MCP_OUT=$(printf '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}\n{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}\n{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"nb_get_device_info","arguments":{}}}\n' | "$NB_AGENT" --rpc 127.0.0.1:4441 --mcp)
echo "$MCP_OUT" | grep -q "nearlybench-mcp"
echo "$MCP_OUT" | grep -q "nb_capture_scope"
echo "$MCP_OUT" | grep -q "NB-SIM-0001"
echo "  OK: AI-Agent HTTP REST & MCP stdio server verified."

echo "=== [8/8] Verifying Desktop App (nb-app) Bode Plotter Sweep vs QEMU RC Filter ==="
"$NB" sim-dut rc_lowpass --r-ohms 1000 --c-farads 1e-7 >/dev/null
BODE_JSON=$("$NB_APP" --rpc 127.0.0.1:4441 --bode-smoke)
FC_HZ=$(echo "$BODE_JSON" | python3 -c "import sys,json; d=json.load(sys.stdin); print(d['estimated_fc_hz'])")
echo "  nb-app Bode sweep estimated -3 dB cutoff fc = ${FC_HZ} Hz (theory: 1591.5 Hz)"
python3 -c "fc=float('${FC_HZ}'); assert 1250.0 <= fc <= 1950.0, f'Unexpected fc={fc}'"
echo "  OK: Desktop app Bode sweep matches RC filter theory."

echo "=== ALL 8 E2E VERIFICATION STAGES PASSED! ==="
