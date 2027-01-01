#!/usr/bin/env bash
# Copyright 2026 NearlyBench Contributors
# SPDX-License-Identifier: Apache-2.0
#
# Automated 6-stage real-hardware verification suite for a physically attached
# MuseLab nanoCH32H417 (WCH CH32H417QEU6, QingKe V5F @ 480 MHz + V3F).
#
# Usage:
#   ./scripts/verify-ch32h417-hw.sh [/dev/ttyACM1] [115200]
#   make verify-ch32h417-hw

set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
SERIAL_DEV="${1:-$("${ROOT_DIR}/scripts/find-ch32h417-port.sh")}"
SERIAL_BAUD="${2:-${SERIAL_BAUD:-115200}}"

echo "Using nanoCH32H417 serial port: ${SERIAL_DEV} @ ${SERIAL_BAUD} baud"

if [ ! -e "${SERIAL_DEV}" ]; then
  echo "ERROR: Serial device ${SERIAL_DEV} not found. Is nanoCH32H417 plugged in?" >&2
  exit 1
fi

SERIAL_GID="$(stat -c '%g' "${SERIAL_DEV}")"
DOCKER_EXTRA_ARGS="--device /dev/bus/usb --device ${SERIAL_DEV} --group-add ${SERIAL_GID}"

run_in_docker() {
  DOCKER_EXTRA_ARGS="${DOCKER_EXTRA_ARGS}" "${ROOT_DIR}/scripts/docker-run.sh" "$1"
}

echo "=== [1/6] WCH-LinkE SWD Probe & Reset ==="
run_in_docker "wlink status | grep -E 'Connected to WCH-Link|Attached chip|Chip ESIG' && wlink reset"
sleep 0.3

echo "=== [2/6] Live pw_rpc SystemService.GetDeviceInfo & Ping ==="
run_in_docker "python3 - << 'PY'
import json, subprocess

def nb(*args):
    out = subprocess.check_output(
        ['/workspace/host/rust/target/debug/nb', '--rpc', 'serial://${SERIAL_DEV}@${SERIAL_BAUD}', *args],
        text=True,
    )
    return json.loads(out)

info = nb('info')
print('  DeviceInfo:', info['firmware_version'], info['board_name'], info['mcu_name'])
assert info['firmware_version'] == '0.1.0-ch32h417', info
assert info['board_name'] == 'nanoch32h417', info
assert info['is_simulator'] is False, info

p1 = nb('ping')
p2 = nb('ping')
print(f'  Ping uptime delta: {p2[\"uptime_ms\"] - p1[\"uptime_ms\"]} ms')
assert p2['uptime_ms'] >= p1['uptime_ms'], (p1, p2)

print('=== [3/6] FirmwareService & 480 MHz / 120 MHz Silicon Clock Verification ===')
fw = nb('fw', 'info')
print('  FirmwareInfo:', fw['status_message'])
assert '480MHz/120MHz' in fw['status_message'], fw
assert 'BRR=1042' in fw['status_message'], fw

print('=== [4/6] Built-In Self-Test (BIST) on Real Silicon ===')
bist = nb('bist')
print(f'  BIST all_passed={bist[\"all_passed\"]} checks={len(bist[\"checks\"])}')
assert bist['all_passed'] is True, bist

print('=== [5/6] Oscilloscope Capture & AWG Configuration ===')
awg = nb('awg', '--ch', '0', '--wave', 'sine', '--freq', '2000', '--vpp', '1.5')
assert awg['ok'] is True, awg
scope = nb('scope')
print(f'  Scope frame_id={scope[\"frame_id\"]} ch1_vpp={scope[\"ch1_stats\"][\"vpp_v\"]:.3f}V ch2_vpp={scope[\"ch2_stats\"][\"vpp_v\"]:.3f}V')
assert scope['frame_id'] >= 1, scope

print('=== [6/6] DMM, PSU Telemetry, Calibration CRC & CMSIS-DAP Status ===')
dmm = nb('dmm', '--mode', 'volts_dc')
assert dmm['unit'] == 'V', dmm
psu = nb('psu')
assert psu['usb_pd']['high_power_rails_locked'] is True, psu
cal = nb('cal')
assert cal['valid'] is True, cal
dap = nb('dap', 'status')
assert dap['enabled'] is False, dap
print('ALL 6 REAL-HARDWARE STAGES PASSED ON PHYSICAL CH32H417QEU6!')
PY"
