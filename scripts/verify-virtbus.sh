#!/usr/bin/env bash
# Copyright 2026 NearlyBench Contributors
# SPDX-License-Identifier: Apache-2.0
#
# Automated End-to-End Closed-Loop Verification of the Option A Virtual Bus Bridge:
#   Real ARM Cortex-M33 Zephyr production drivers (Husb238Pd, Ina219Monitor,
#   Mcp4251Digipot, LPADC0, DAC0/1) running inside QEMU -> UART4 binary bridge ->
#   external Rust `nearlybench-plantsim` VirtualHardwarePlant!
#
# Verifies:
#   1. Boot-time I2C init of HUSB238 (0x08) & 3x INA219 (0x40/0x41/0x44) + SPI MCP4251
#   2. Closed-loop SPI->Analog->I2C: `nb psu --vplus 5.0` writes MCP4251 wiper via SPI,
#      Rust plant updates OPA2544 rail voltage & 50 Ohm load current, and firmware reads
#      5.00V / 100 mA back through real INA219 I2C registers!
#   3. Live fault injection from Rust PlantSim HTTP API:
#      - 5V-only laptop USB mode (HUSB238 switches to 5V -> firmware locks rails)
#      - V+ dead-short -> INA219 reads 340 mA > 300 mA -> firmware trips OC breaker!
#      - HUSB238 I2C NACK -> firmware gracefully falls back to 5V reduced-power mode!
#   4. Live DMM ADC read & AWG DAC write across the virtual bus bridge.

set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
ELF="${ROOT_DIR}/firmware/build-qemu-virtbus/zephyr/zephyr.elf"
NB_SIM="${ROOT_DIR}/host/rust/target/debug/nb-sim"
NB="${ROOT_DIR}/host/rust/target/debug/nb"

BASE_PORT=4640
RPC_ADDR="127.0.0.1:4641"
HTTP_PORT=8280
API="http://127.0.0.1:${HTTP_PORT}"

if [ ! -f "${ELF}" ]; then
  echo "ERROR: ${ELF} not found. Run 'make fw-qemu-virtbus' first." >&2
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

echo "=== [1/5] Launching QEMU Cortex-M33 (production drivers) + Rust PlantSim Virtual Bus Bridge ==="
"${NB_SIM}" --virtbus --elf "${ELF}" --base-port "${BASE_PORT}" --http-bind "127.0.0.1:${HTTP_PORT}" >/tmp/nb_virtbus_sim.log 2>&1 &
SIM_PID=$!

for _ in $(seq 1 40); do
  if curl -fsS "${API}/api/v1/health" >/dev/null 2>&1; then
    break
  fi
  sleep 0.25
done
curl -fsS "${API}/api/v1/health" >/dev/null || {
  echo "ERROR: VirtBus QEMU simulator failed to start:" >&2
  cat /tmp/nb_virtbus_sim.log >&2
  exit 1
}

echo "=== [2/5] Verifying boot-time real I2C & SPI driver init across bridge ==="
curl -fsS "${API}/api/v1/plant/state" | python3 -c '
import json, sys
s = json.load(sys.stdin)
assert s["i2c_txns"] >= 4, f"Expected real I2C boot txns, got {s}"
assert s["spi_txns"] >= 2, f"Expected real SPI MCP4251 boot txns, got {s}"
assert s["negotiated_mv"] == 20000, f"Expected HUSB238 20V negotiation, got {s}"
print("  OK: Boot verified — i2c_txns=", s["i2c_txns"], "spi_txns=", s["spi_txns"], "PD_mV=", s["negotiated_mv"])
'
"${NB}" --rpc "${RPC_ADDR}" bist | python3 -c '
import json, sys
r = json.load(sys.stdin)
assert r["all_passed"] is True, f"HW BIST over virtbus failed: {r}"
print("  OK: Real hardware BIST (HUSB238 + 3x INA219 + NVS CRC) passed 5/5!")
'

echo "=== [3/5] Verifying closed-loop MCP4251 (SPI) -> Rust Plant -> INA219 (I2C) physics ==="
"${NB}" --rpc "${RPC_ADDR}" psu --vplus 5.0 --vminus -4.0 | python3 -c '
import json, sys
p = json.load(sys.stdin)
vp_v = p["v_plus"]["measured_v"]
vp_i = p["v_plus"]["measured_ma"]
vm_v = p["v_minus"]["measured_v"]
vm_i = p["v_minus"]["measured_ma"]
assert 4.85 <= vp_v <= 5.15, f"Expected V+ ~5.0V via INA219, got {vp_v}"
assert 95.0 <= vp_i <= 105.0, f"Expected V+ ~100mA across 50R load, got {vp_i}"
assert 3.85 <= vm_v <= 4.15, f"Expected V- ~4.0V mag via INA219, got {vm_v}"
assert -85.0 <= vm_i <= -75.0, f"Expected V- ~-80mA signed shunt, got {vm_i}"
assert p["v_plus"]["fault_overcurrent"] is False
print(f"  OK: Closed-loop SPI->INA219: V+={vp_v:.3f}V/{vp_i:.1f}mA, V-={vm_v:.3f}V/{vm_i:.1f}mA")
'

echo "=== [4/5] Verifying live fault injection (short-circuit OC trip, 5V-only USB, I2C NACK) ==="
# 4a. Inject V+ hard short in Rust plant -> real INA219 reads 340 mA > 300 mA -> firmware trips OC fault!
curl -fsS -X POST "${API}/api/v1/plant/fault" -H "Content-Type: application/json" \
  -d '{"short_vplus": true}' >/dev/null
"${NB}" --rpc "${RPC_ADDR}" psu | python3 -c '
import json, sys
p = json.load(sys.stdin)
assert p["v_plus"]["fault_overcurrent"] is True, f"Expected OC trip on V+ short: {p}"
print("  OK: V+ dead-short tripped real firmware OC breaker (INA219 read", round(p["v_plus"]["measured_ma"], 1), "mA)")
'
# Clear fault in plant & firmware
curl -fsS -X POST "${API}/api/v1/plant/fault" -H "Content-Type: application/json" \
  -d '{"short_vplus": false}' >/dev/null
"${NB}" --rpc "${RPC_ADDR}" psu --clear-faults >/dev/null

# 4b. Switch simulated charger to 5V-only laptop (5W) -> real HUSB238 I2C reports 5V -> firmware locks rails
curl -fsS -X POST "${API}/api/v1/plant/config" -H "Content-Type: application/json" \
  -d '{"charger_wattage_w": 5}' >/dev/null
"${NB}" --rpc "${RPC_ADDR}" psu | python3 -c '
import json, sys
p = json.load(sys.stdin)
assert p["usb_pd"]["high_power_rails_locked"] is True, f"Expected 5V USB lockout: {p}"
assert p["v_plus"]["enabled"] is False
print("  OK: 5V-only charger via real HUSB238 I2C triggered POWER_MODE_USB_5V_REDUCED!")
'

# 4c. Inject HUSB238 I2C NACK fault -> firmware fails safe into 5V reduced-power fallback
curl -fsS -X POST "${API}/api/v1/plant/config" -H "Content-Type: application/json" \
  -d '{"charger_wattage_w": 45}' >/dev/null
curl -fsS -X POST "${API}/api/v1/plant/fault" -H "Content-Type: application/json" \
  -d '{"husb238_nack": true}' >/dev/null
"${NB}" --rpc "${RPC_ADDR}" psu | python3 -c '
import json, sys
p = json.load(sys.stdin)
assert p["usb_pd"]["high_power_rails_locked"] is True, f"Expected fail-safe 5V fallback on HUSB238 NACK: {p}"
print("  OK: HUSB238 I2C NACK safely fell back to 5V reduced-power mode!")
'
curl -fsS -X POST "${API}/api/v1/plant/fault" -H "Content-Type: application/json" \
  -d '{"husb238_nack": false}' >/dev/null

echo "=== [5/5] Verifying DMM ADC read & AWG DAC write over virtual bus ==="
curl -fsS -X POST "${API}/api/v1/plant/config" -H "Content-Type: application/json" \
  -d '{"dmm_external_v": 2.500}' >/dev/null
"${NB}" --rpc "${RPC_ADDR}" dmm --mode volts_dc | python3 -c '
import json, sys
r = json.load(sys.stdin)
assert 2.45 <= r["value"] <= 2.55, f"Expected DMM ~2.500V via virt ADC, got {r}"
print("  OK: DMM ADC read", round(r["value"], 4), r["unit"], "across virtual bus!")
'
"${NB}" --rpc "${RPC_ADDR}" awg --ch 0 --wave dc --freq 1000 --vpp 0 --offset 2.5 >/dev/null
curl -fsS "${API}/api/v1/plant/state" | python3 -c '
import json, sys
s = json.load(sys.stdin)
assert s["dac_writes"] >= 1 and s["adc_reads"] >= 1
assert 3000 <= s["dac_codes"][0] <= 3150, f"Expected DAC0 ~3071 for +2.5V offset, got {s}"
print("  OK: AWG DAC0 wrote code", s["dac_codes"][0], "txns: i2c=", s["i2c_txns"], "spi=", s["spi_txns"], "adc=", s["adc_reads"], "dac=", s["dac_writes"])
'

echo "=== ALL 5 VIRTUAL BUS BRIDGE VERIFICATION STAGES PASSED! ==="
