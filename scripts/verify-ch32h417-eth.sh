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

echo "=== [1/6] Dual-Stack ICMPv4 Ping (${BOARD_IP}) & Zero-Config IPv6 Link-Local Discovery ==="
ping -c 3 -W 1 "${BOARD_IP}"

echo "=== [2/6] Live pw_rpc over Pure IPv6 Link-Local ('--rpc auto') & Dual-Stack IPv4 ==="
DOCKER_EXTRA_ARGS="--network host" "${ROOT_DIR}/scripts/docker-run.sh" "python3 - << 'PY'
import json, subprocess, time

def nb_target(target, *args):
    out = subprocess.check_output(
        ['/workspace/host/rust/target/debug/nb', '--rpc', target, *args],
        text=True,
    )
    return json.loads(out)

def nb(*args):
    return nb_target('${BOARD_IP}:${BOARD_RPC_PORT}', *args)

# 2a. Zero-config IPv6 Link-Local auto-discovery (--rpc auto -> [fe80::...%iface]:4441)
t0 = time.monotonic()
v6_info = nb_target('auto', 'info')
v6_dt = (time.monotonic() - t0) * 1000.0
v6_fw = nb_target('auto', 'fw', 'info')
print(f'  IPv6 Link-Local Auto-Connect ({v6_dt:.1f} ms): {v6_info[\"firmware_version\"]} {v6_info[\"board_name\"]}')
print('  IPv6 FirmwareInfo:', v6_fw['status_message'])
assert v6_info['firmware_version'] == '0.1.0-ch32h417', v6_info
assert 'V6=fe80::' in v6_fw['status_message'], v6_fw
assert 'ETH=UP:100M' in v6_fw['status_message'] or 'ETH=UP:10M' in v6_fw['status_message'], v6_fw

# 2b. Verify IPv4 dual-stack endpoint concurrently
t0 = time.monotonic()
info = nb('info')
dt_ms = (time.monotonic() - t0) * 1000.0
print(f'  IPv4 Dual-Stack DeviceInfo ({dt_ms:.1f} ms): {info[\"firmware_version\"]} {info[\"board_name\"]} {info[\"mcu_name\"]}')
assert info['firmware_version'] == '0.1.0-ch32h417', info
assert info['is_simulator'] is False, info

fw = nb('fw', 'info')
assert 'V6=fe80::' in fw['status_message'], fw

print('=== [3/6] 11-Check Silicon Hardware BIST & Live Self-Cal over IPv6 Link-Local ===')
cal = nb_target('auto', 'cal')
assert cal['valid'] is True and cal['crc32'] != 0, cal
bist = nb_target('auto', 'bist')
print(f'  BIST over IPv6 all_passed={bist[\"all_passed\"]} checks={len(bist[\"checks\"])} ({bist[\"duration_ms\"]} ms)')
assert bist['all_passed'] is True and len(bist['checks']) >= 11, bist
bist_map = {c['name']: c['passed'] for c in bist['checks']}
for k in ('dio_pupd_ok', 'dio_walking_bridge_ok', 'ext_probe_pins_ok'):
    assert bist_map.get(k) is True, f'Missing/failed GPIO BIST {k}: {bist}'

print('=== [4/6] Multi-Waveform Loopback + FFT Harmonics + External Mode over Ethernet ===')
def peak_near(peaks, target_hz, tol_hz=500.0):
    matches = [p for p in peaks if abs(p['freq_hz'] - target_hz) <= tol_hz]
    return max(matches, key=lambda p: p['magnitude_v']) if matches else None

awg1 = nb('awg', '--ch', '0', '--wave', 'sine', '--freq', '2500', '--vpp', '2.4')
awg2 = nb('awg', '--ch', '1', '--wave', 'square', '--freq', '2500', '--vpp', '2.0')
assert awg1['ok'] and awg2['ok'], (awg1, awg2)
scope = nb('scope', '--rate', '200000', '--samples', '512', '--fft', '--loopback')
ch1, ch2 = scope['ch1_stats'], scope['ch2_stats']
p1, p2 = scope['ch1_fft_peaks'], scope['ch2_fft_peaks']
print(f'  Sine/Square 200kSPS: CH1={ch1[\"freq_hz\"]:.1f}Hz {ch1[\"vpp_v\"]:.3f}Vpp, CH2={ch2[\"freq_hz\"]:.1f}Hz {ch2[\"vpp_v\"]:.3f}Vpp')
assert scope['internal_loopback'] is True
assert 2350.0 <= ch1['freq_hz'] <= 2650.0 and 2.15 <= ch1['vpp_v'] <= 2.65, ch1
assert (p1[0]['magnitude_dbv'] - p1[1]['magnitude_dbv']) > 20.0, p1
sq_f1, sq_f3 = peak_near(p2, 2500.0), peak_near(p2, 7500.0)
assert sq_f1 and sq_f3 and -13.0 <= (sq_f3['magnitude_dbv'] - sq_f1['magnitude_dbv']) <= -6.5, p2

nb('awg', '--ch', '0', '--wave', 'triangle', '--freq', '2500', '--vpp', '2.0')
nb('awg', '--ch', '1', '--wave', 'ramp', '--freq', '2500', '--vpp', '2.0')
sc2 = nb('scope', '--rate', '200000', '--samples', '512', '--fft', '--loopback')
ramp_f1, ramp_f2 = peak_near(sc2['ch2_fft_peaks'], 2500.0), peak_near(sc2['ch2_fft_peaks'], 5000.0)
assert ramp_f1 and ramp_f2 and -9.5 <= (ramp_f2['magnitude_dbv'] - ramp_f1['magnitude_dbv']) <= -3.0, sc2['ch2_fft_peaks']
print(f'  Ramp 2nd even harmonic: {ramp_f2[\"magnitude_dbv\"] - ramp_f1[\"magnitude_dbv\"]:.2f} dB (ideal -6.02 dB)')

ext = nb('scope', '--rate', '200000', '--samples', '256')
assert ext['internal_loopback'] is False and ext['ch1_stats']['vpp_v'] < 0.8, ext

# 4b. Hardware Trigger Modes over Ethernet IPv6 Link-Local
nb_target('auto', 'awg', '--ch', '0', '--wave', 'sine', '--freq', '2500', '--vpp', '2.4')
nb_target('auto', 'awg', '--ch', '1', '--wave', 'square', '--freq', '2500', '--vpp', '2.0')
tr_r = nb_target('auto', 'scope', '--rate', '200000', '--samples', '256', '--loopback',
                 '--trig-mode', 'normal', '--trig-edge', 'rising', '--trig-src', 'ch1',
                 '--trig-level', '0.0', '--pre-trig', '25', '--samples-out')
assert tr_r['triggered'] is True and tr_r['trigger_index'] == 64 and tr_r['ch1_volts'][66] > tr_r['ch1_volts'][62], tr_r
tr_f = nb_target('auto', 'scope', '--rate', '200000', '--samples', '256', '--loopback',
                 '--trig-mode', 'normal', '--trig-edge', 'falling', '--trig-src', 'ch1',
                 '--trig-level', '0.0', '--pre-trig', '25', '--samples-out')
assert tr_f['triggered'] is True and tr_f['trigger_index'] == 64 and tr_f['ch1_volts'][66] < tr_f['ch1_volts'][62], tr_f
tr_nm = nb_target('auto', 'scope', '--rate', '200000', '--samples', '256', '--loopback',
                  '--trig-mode', 'normal', '--trig-edge', 'rising', '--trig-level', '1.55')
assert tr_nm['triggered'] is False and tr_nm['num_samples'] == 0, tr_nm
tr_am = nb_target('auto', 'scope', '--rate', '200000', '--samples', '256', '--loopback',
                  '--trig-mode', 'auto', '--trig-edge', 'rising', '--trig-level', '1.55')
assert tr_am['triggered'] is False and tr_am['num_samples'] == 256, tr_am
print('  Trigger Modes over IPv6: Rising/Falling/Normal-Wait/Auto-Fallback PASSED!')

# 4c. Oscilloscope Math Mode, Calculus Cross-Checks & Glitch Tests over IPv6
nb_target('auto', 'awg', '--ch', '0', '--wave', 'sine', '--freq', '2500', '--vpp', '2.0')
nb_target('auto', 'awg', '--ch', '1', '--wave', 'sine', '--freq', '2500', '--vpp', '2.0')
m_mul = nb_target('auto', 'scope', '--rate', '200000', '--samples', '512', '--loopback',
                  '--math', 'mul', '--math-scale', '2.0', '--math-unit', 'W', '--fft', '--stats')
assert m_mul['math_op'] == 'multiply' and m_mul['math_stats']['unit'] == 'W', m_mul
assert abs(m_mul['math_fft_peaks'][0]['freq_hz'] - 5000.0) <= 500.0, m_mul['math_fft_peaks']
assert 1.25 <= m_mul['ch1_ext_stats']['crest_factor'] <= 1.60, m_mul['ch1_ext_stats']
m_deriv = nb_target('auto', 'scope', '--rate', '200000', '--samples', '512', '--loopback', '--math', 'deriv_ch1')
assert 24.0 <= m_deriv['math_stats']['vpp'] <= 39.0, m_deriv['math_stats']
nb_target('auto', 'awg', '--ch', '0', '--wave', 'square', '--freq', '2500', '--vpp', '2.0')
m_int = nb_target('auto', 'scope', '--rate', '200000', '--samples', '400', '--loopback',
                  '--math', 'integ_ch1', '--stats')
assert 0.90 <= m_int['ch1_ext_stats']['crest_factor'] <= 1.15, m_int['ch1_ext_stats']
assert 1.48 <= m_int['math_stats']['crest_factor'] <= 1.98, m_int['math_stats']
print(f'  Math Mode & Physics over IPv6: CH1*CH2 2xFFT={m_mul[\"math_fft_peaks\"][0][\"freq_hz\"]:.0f}Hz '
      f'dV/dt={m_deriv[\"math_stats\"][\"vpp\"]:.1f}V/ms int(sq)CF={m_int[\"math_stats\"][\"crest_factor\"]:.2f} PASSED!')

print('=== [5/6] Sustained 10-Frame Ethernet Scope Burst Throughput Check ===')
t_start = time.monotonic()
for _ in range(10):
    fr = nb('scope', '--rate', '200000', '--samples', '512', '--loopback')
    assert fr['frame_id'] >= 1 and fr['internal_loopback'] is True
elapsed = time.monotonic() - t_start
print(f'  10 full 512-sample dual-channel scope CLI round-trips in {elapsed:.2f}s ({10.0/elapsed:.1f} fps via CLI!)')

print('=== [6/6] Restore Default 1 kHz / 2 kHz Waveforms & 100 kSPS Internal Loopback ===')
nb_target('auto', 'awg', '--ch', '0', '--wave', 'sine', '--freq', '1000', '--vpp', '2.0')
nb_target('auto', 'awg', '--ch', '1', '--wave', 'triangle', '--freq', '2000', '--vpp', '1.0')
nb_target('auto', 'scope', '--rate', '100000', '--samples', '256', '--loopback')
print('ALL 6 DUAL-STACK IPv6 + IPv4 ETHERNET STAGES PASSED ON PHYSICAL CH32H417QEU6!')
PY"
