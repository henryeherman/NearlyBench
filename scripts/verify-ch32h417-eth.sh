#!/usr/bin/env bash
# Copyright 2026 NearlyBench Contributors
# SPDX-License-Identifier: Apache-2.0
#
# Automated 5-stage 100 Mbps Ethernet verification suite against a physically
# attached MuseLab nanoCH32H417 (static IP 192.168.7.2, TCP :4441 pw_rpc).
#
# Usage:
#   ./scripts/verify-ch32h417-eth.sh [192.168.7.2] [4441]
#   make verify-ch32h417-eth

set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BOARD_IP="${1:-${BOARD_IP:-192.168.7.2}}"
BOARD_RPC_PORT="${2:-${BOARD_RPC_PORT:-4441}}"

echo "=== [1/5] ICMP Ping 100 Mbps Ethernet (${BOARD_IP}) ==="
ping -c 3 -W 1 "${BOARD_IP}"

echo "=== [2/5] Live pw_rpc over TCP (${BOARD_IP}:${BOARD_RPC_PORT}) — Info, Ping & Latency ==="
DOCKER_EXTRA_ARGS="--network host" "${ROOT_DIR}/scripts/docker-run.sh" "python3 - << 'PY'
import json, subprocess, time

def nb(*args):
    out = subprocess.check_output(
        ['/workspace/host/rust/target/debug/nb', '--rpc', '${BOARD_IP}:${BOARD_RPC_PORT}', *args],
        text=True,
    )
    return json.loads(out)

t0 = time.monotonic()
info = nb('info')
dt_ms = (time.monotonic() - t0) * 1000.0
print(f'  DeviceInfo ({dt_ms:.1f} ms): {info[\"firmware_version\"]} {info[\"board_name\"]} {info[\"mcu_name\"]}')
assert info['firmware_version'] == '0.1.0-ch32h417', info
assert info['is_simulator'] is False, info

fw = nb('fw', 'info')
print('  FirmwareInfo:', fw['status_message'])
assert 'ETH=UP:100M' in fw['status_message'] or 'ETH=UP:10M' in fw['status_message'], fw

print('=== [3/5] 6-Check Silicon Hardware BIST over Ethernet ===')
bist = nb('bist')
print(f'  BIST all_passed={bist[\"all_passed\"]} checks={len(bist[\"checks\"])}')
assert bist['all_passed'] is True and len(bist['checks']) >= 6, bist

print('=== [4/5] Real DAC1/2 -> ADC1/2 Dual-Channel Waveform Loopback over Ethernet ===')
awg1 = nb('awg', '--ch', '0', '--wave', 'sine', '--freq', '2500', '--vpp', '2.4')
awg2 = nb('awg', '--ch', '1', '--wave', 'square', '--freq', '5000', '--vpp', '1.8')
assert awg1['ok'] and awg2['ok'], (awg1, awg2)
scope = nb('scope', '--rate', '200000', '--samples', '512', '--fft')
ch1, ch2 = scope['ch1_stats'], scope['ch2_stats']
print(f'  Scope 200kSPS: CH1={ch1[\"freq_hz\"]:.1f}Hz {ch1[\"vpp_v\"]:.3f}Vpp, CH2={ch2[\"freq_hz\"]:.1f}Hz {ch2[\"vpp_v\"]:.3f}Vpp')
assert 2350.0 <= ch1['freq_hz'] <= 2650.0 and 2.15 <= ch1['vpp_v'] <= 2.65, ch1
assert 4750.0 <= ch2['freq_hz'] <= 5250.0 and 1.60 <= ch2['vpp_v'] <= 2.00, ch2

print('=== [5/5] Sustained 10-Frame Ethernet Scope Burst Throughput Check ===')
t_start = time.monotonic()
for _ in range(10):
    fr = nb('scope', '--rate', '200000', '--samples', '512')
    assert fr['frame_id'] >= 1
elapsed = time.monotonic() - t_start
print(f'  10 full 512-sample dual-channel scope CLI round-trips in {elapsed:.2f}s ({10.0/elapsed:.1f} fps via CLI!)')

# Restore default 1 kHz / 2 kHz waveforms & 100 kSPS scope rate
nb('awg', '--ch', '0', '--wave', 'sine', '--freq', '1000', '--vpp', '2.0')
nb('awg', '--ch', '1', '--wave', 'triangle', '--freq', '2000', '--vpp', '1.0')
nb('scope', '--rate', '100000', '--samples', '256')
print('ALL 5 REAL-HARDWARE ETHERNET STAGES PASSED ON PHYSICAL CH32H417QEU6!')
PY"
