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
sleep 1.5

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

print('=== [3/6] FirmwareService & 480 MHz / 120 MHz Silicon Clock + VREFINT ===')
fw = nb('fw', 'info')
print('  FirmwareInfo:', fw['status_message'])
assert '480MHz/120MHz' in fw['status_message'], fw
assert 'BRR=1042' in fw['status_message'], fw
assert 'VREF=1.' in fw['status_message'], fw

print('=== [4/6] Built-In Self-Test (BIST) — Real VREFINT & DAC1/2->ADC1/2 Linearity ===')
bist = nb('bist')
print(f'  BIST all_passed={bist[\"all_passed\"]} checks={len(bist[\"checks\"])}')
for c in bist['checks']:
    print(f'    - {c[\"name\"]}: passed={c[\"passed\"]} meas={c[\"measured\"]:.4f}{c[\"unit\"]} exp={c[\"expected\"]}')
assert bist['all_passed'] is True, bist
assert len(bist['checks']) >= 6, bist

print('=== [5/6] Real Hardware DAC1/2 -> ADC1/2 Dual-Channel Waveform Loopback & 20 MSPS HSADC ===')
awg1 = nb('awg', '--ch', '0', '--wave', 'sine', '--freq', '2500', '--vpp', '2.4')
awg2 = nb('awg', '--ch', '1', '--wave', 'square', '--freq', '5000', '--vpp', '1.8')
print('  AWG1:', awg1['message'])
print('  AWG2:', awg2['message'])
assert awg1['ok'] and awg2['ok'], (awg1, awg2)
scope = nb('scope', '--rate', '200000', '--samples', '512', '--fft')
ch1 = scope['ch1_stats']
ch2 = scope['ch2_stats']
print(f'  Scope 200kSPS: CH1={ch1[\"freq_hz\"]:.1f}Hz {ch1[\"vpp_v\"]:.3f}Vpp ({ch1[\"vrms_v\"]:.3f}Vrms), '
      f'CH2={ch2[\"freq_hz\"]:.1f}Hz {ch2[\"vpp_v\"]:.3f}Vpp ({ch2[\"vrms_v\"]:.3f}Vrms)')
assert 2350.0 <= ch1['freq_hz'] <= 2650.0, ch1
assert 2.15 <= ch1['vpp_v'] <= 2.65, ch1
assert 4750.0 <= ch2['freq_hz'] <= 5250.0, ch2
assert 1.60 <= ch2['vpp_v'] <= 2.00, ch2

hs = nb('scope', '--rate', '20000000', '--samples', '256')
print(f'  HSADC Burst: rate={hs[\"sample_rate_hz\"]}Hz frame_id={hs[\"frame_id\"]} '
      f'ch1_vmean={hs[\"ch1_stats\"][\"vmean_v\"]:.3f}V vpp={hs[\"ch1_stats\"][\"vpp_v\"]:.3f}V')
assert hs['sample_rate_hz'] == 20000000, hs
assert hs['ch1_stats']['vpp_v'] < 0.12, f'HSADC startup/settling transient too large: {hs[\"ch1_stats\"]}'

# Verify zero sample-0 glitch on 100 kSPS dual ADC1/ADC2 with flat DC setpoints
nb('awg', '--ch', '0', '--wave', 'dc', '--offset', '0.5')
nb('awg', '--ch', '1', '--wave', 'dc', '--offset', '-0.5')
dc = nb('scope', '--rate', '100000', '--samples', '256')
print(f'  DC Flatness 100kSPS: CH1={dc[\"ch1_stats\"][\"vmean_v\"]:.3f}V ({dc[\"ch1_stats\"][\"vpp_v\"]:.4f}Vpp), '
      f'CH2={dc[\"ch2_stats\"][\"vmean_v\"]:.3f}V ({dc[\"ch2_stats\"][\"vpp_v\"]:.4f}Vpp)')
assert dc['ch1_stats']['vpp_v'] < 0.05, dc['ch1_stats']
assert dc['ch2_stats']['vpp_v'] < 0.05, dc['ch2_stats']

# Restore default 1 kHz / 2 kHz boot tones & 100 kSPS scope rate
nb('awg', '--ch', '0', '--wave', 'sine', '--freq', '1000', '--vpp', '2.0')
nb('awg', '--ch', '1', '--wave', 'triangle', '--freq', '2000', '--vpp', '1.0')
nb('scope', '--rate', '100000', '--samples', '256')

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
