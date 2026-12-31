#!/usr/bin/env bash
# Copyright 2026 NearlyBench Contributors
# SPDX-License-Identifier: Apache-2.0
#
# Automated End-to-End Verification for NearlyBench RISC-V 32 QEMU (qemu_riscv32):
#   1. Boots Zephyr RV32IMAC firmware inside qemu-system-riscv32 via nb-sim --arch riscv32
#   2. Verifies Pigweed pw_rpc/pw_hdlc: Ping, DeviceInfo, BIST, Scope RC physics
#   3. Verifies 5V USB Reduced-Power Mode, FirmwareService OTA/MSC, and CMSIS-DAP RPC

set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
ELF="${ROOT_DIR}/firmware/build-qemu-riscv/zephyr/zephyr.elf"
NB_SIM="${ROOT_DIR}/host/rust/target/debug/nb-sim"
NB="${ROOT_DIR}/host/rust/target/debug/nb"

BASE_PORT=4540
RPC_ADDR="127.0.0.1:4541"
HTTP_PORT=8180

if [ ! -f "${ELF}" ]; then
  echo "ERROR: ${ELF} not found. Run 'make fw-qemu-riscv' first." >&2
  exit 1
fi
if [ ! -x "${NB_SIM}" ] || [ ! -x "${NB}" ]; then
  echo "ERROR: Rust host binaries not built. Run 'make rust-build' first." >&2
  exit 1
fi

cleanup() {
  if [ -n "${SIM_PID:-}" ]; then
    kill "${SIM_PID}" 2>/dev/null || true
    wait "${SIM_PID}" 2>/dev/null || true
  fi
}
trap cleanup EXIT

echo "=== [1/5] Launching RISC-V 32 QEMU simulator (qemu_riscv32 via nb-sim --arch riscv32) ==="
"${NB_SIM}" --arch riscv32 --elf "${ELF}" --base-port "${BASE_PORT}" --http-bind "127.0.0.1:${HTTP_PORT}" >/tmp/nb_riscv_sim.log 2>&1 &
SIM_PID=$!

for _ in $(seq 1 40); do
  if curl -fsS "http://127.0.0.1:${HTTP_PORT}/api/v1/health" >/dev/null 2>&1; then
    break
  fi
  sleep 0.25
done
curl -fsS "http://127.0.0.1:${HTTP_PORT}/api/v1/health" >/dev/null || {
  echo "ERROR: RISC-V QEMU simulator failed to become healthy:" >&2
  cat /tmp/nb_riscv_sim.log >&2
  exit 1
}
echo "  OK: qemu_riscv32 booted and HTTP API healthy."

echo "=== [2/5] Verifying Pigweed pw_rpc on RISC-V (DeviceInfo, Ping, BIST) ==="
INFO=$("${NB}" --rpc "${RPC_ADDR}" info)
echo "${INFO}" | python3 -c '
import json, sys
d = json.load(sys.stdin)
assert d["board_name"] == "qemu_riscv32", f"expected qemu_riscv32, got {d}"
assert d["is_simulator"] is True
print("  OK:", d["board_name"], "fw=" + d["firmware_version"], "mcu=" + d["mcu_name"])
'
"${NB}" --rpc "${RPC_ADDR}" ping 77 | grep -q '"sequence": 77'
"${NB}" --rpc "${RPC_ADDR}" bist | python3 -c '
import json, sys
r = json.load(sys.stdin)
assert r["all_passed"] is True, f"BIST failed: {r}"
print("  OK: All", len(r["checks"]), "BIST checks passed on RISC-V 32.")
'

echo "=== [3/5] Verifying Scope Capture & RC Low-Pass Physics on RISC-V ==="
"${NB}" --rpc "${RPC_ADDR}" sim-dut rc_lowpass --r-ohms 1000 --c-farads 100e-9 >/dev/null
"${NB}" --rpc "${RPC_ADDR}" awg --ch 0 --wave sine --freq 500 --vpp 4.0 >/dev/null
V500=$("${NB}" --rpc "${RPC_ADDR}" scope --rate 100000 --samples 256 | python3 -c 'import json,sys; print(json.load(sys.stdin)["ch2_stats"]["vpp_v"])')
"${NB}" --rpc "${RPC_ADDR}" awg --ch 0 --wave sine --freq 5000 --vpp 4.0 >/dev/null
V5K=$("${NB}" --rpc "${RPC_ADDR}" scope --rate 100000 --samples 256 | python3 -c 'import json,sys; print(json.load(sys.stdin)["ch2_stats"]["vpp_v"])')
python3 -c "v1=${V500}; v2=${V5K}; assert v1 > 3.0 and v2 < 1.8 and v1 > v2 * 2.0, (v1, v2); print(f'  OK: RC Low-Pass CH2 Vpp @ 500 Hz = {v1:.2f} V, @ 5 kHz = {v2:.2f} V')"

echo "=== [4/5] Verifying 5V USB Reduced-Power Mode & FirmwareService OTA/MSC on RISC-V ==="
"${NB}" --rpc "${RPC_ADDR}" sim-dut rc_lowpass --pd-w 5 >/dev/null
"${NB}" --rpc "${RPC_ADDR}" psu --vplus 5.0 --vpwr 12.0 | python3 -c '
import json, sys
p = json.load(sys.stdin)
assert p["usb_pd"]["high_power_rails_locked"] is True
assert p["v_plus"]["enabled"] is False
assert p["v_pwr"]["enabled"] is False
print("  OK: 5V USB reduced-power mode safely locked high-power rails.")
'
"${NB}" --rpc "${RPC_ADDR}" fw update --version 0.2.0-rv32 --reboot | python3 -c '
import json, sys
s = json.load(sys.stdin)
assert s["ok"] is True and s["bytes_staged"] > 0
'
"${NB}" --rpc "${RPC_ADDR}" fw confirm | grep -q '"ok": true'
"${NB}" --rpc "${RPC_ADDR}" fw info | python3 -c '
import json, sys
f = json.load(sys.stdin)
assert f["active_version"] == "0.2.0-rv32" and f["image_confirmed"] is True
print("  OK: FirmwareService OTA + ConfirmImage passed on RISC-V 32.")
'
"${NB}" --rpc "${RPC_ADDR}" fw msc | grep -q '"ok": true'
"${NB}" --rpc "${RPC_ADDR}" fw msc --disable | grep -q '"ok": true'
"${NB}" --rpc "${RPC_ADDR}" sim-dut rc_lowpass --pd-w 45 >/dev/null

echo "=== [5/5] Verifying CMSIS-DAP Probe & Flash on RISC-V ==="
"${NB}" --rpc "${RPC_ADDR}" dap enable >/dev/null
"${NB}" --rpc "${RPC_ADDR}" dap probe | grep -q '731911287'
"${NB}" --rpc "${RPC_ADDR}" dap flash | grep -q '"ok": true'
"${NB}" --rpc "${RPC_ADDR}" dap disable >/dev/null
echo "  OK: CMSIS-DAP probe & flash verified on RISC-V 32."

echo "=== ALL 5 RISC-V QEMU VERIFICATION STAGES PASSED! ==="
