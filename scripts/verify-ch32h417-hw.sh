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
# Wait for 100M Ethernet PHY auto-negotiation + IPv6 DAD settle before polled UART RPC
sleep 2.8

echo "=== [2/6] Live pw_rpc SystemService.GetDeviceInfo & Ping ==="
run_in_docker "python3 - << 'PY'
import json, subprocess

def nb(*args):
    last_err = None
    for _ in range(2):
        try:
            out = subprocess.check_output(
                ['/workspace/host/rust/target/debug/nb', '--rpc', 'serial://${SERIAL_DEV}@${SERIAL_BAUD}', *args],
                text=True,
            )
            return json.loads(out)
        except subprocess.CalledProcessError as e:
            last_err = e
    raise last_err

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

print('=== [4/6] Built-In Self-Test (11-Check Silicon BIST) & Live Self-Calibration ===')
cal = nb('cal')
print(f'  Self-Cal: valid={cal[\"valid\"]} crc={cal[\"crc32\"]:#010x} '
      f'ch1=(gain={cal[\"ch1_gain_corr\"]:.4f}, off={cal[\"ch1_offset_v\"]:+.4f}V) '
      f'ch2=(gain={cal[\"ch2_gain_corr\"]:.4f}, off={cal[\"ch2_offset_v\"]:+.4f}V) '
      f'dmm_gain={cal[\"dmm_v_gain_corr\"]:.4f}')
assert cal['valid'] is True and cal['crc32'] != 0, cal
assert 0.90 <= cal['ch1_gain_corr'] <= 1.10 and abs(cal['ch1_offset_v']) <= 0.15, cal
assert 0.90 <= cal['ch2_gain_corr'] <= 1.10 and abs(cal['ch2_offset_v']) <= 0.15, cal

bist = nb('bist')
print(f'  BIST all_passed={bist[\"all_passed\"]} checks={len(bist[\"checks\"])} ({bist[\"duration_ms\"]} ms)')
for c in bist['checks']:
    print(f'    - {c[\"name\"]}: passed={c[\"passed\"]} meas={c[\"measured\"]:.4f}{c[\"unit\"]} exp={c[\"expected\"]}')
assert bist['all_passed'] is True, bist
assert len(bist['checks']) >= 11, bist
bist_names = {c['name']: c['passed'] for c in bist['checks']}
for k in ('dio_pupd_ok', 'dio_walking_bridge_ok', 'ext_probe_pins_ok'):
    assert bist_names.get(k) is True, f'Missing/failed GPIO BIST check {k}: {bist}'

print('=== [5/6] Multi-Waveform Hardware Loopback + FFT Harmonic & External Probe Tests ===')
def peak_near(peaks, target_hz, tol_hz=500.0):
    matches = [p for p in peaks if abs(p['freq_hz'] - target_hz) <= tol_hz]
    return max(matches, key=lambda p: p['magnitude_v']) if matches else None

# 5a. Sine (CH1 2.5 kHz) + Square (CH2 2.5 kHz) -> verify pure fundamental vs odd 3rd harmonic (~-9.5 dB)
awg1 = nb('awg', '--ch', '0', '--wave', 'sine', '--freq', '2500', '--vpp', '2.4')
awg2 = nb('awg', '--ch', '1', '--wave', 'square', '--freq', '2500', '--vpp', '2.0')
assert awg1['ok'] and awg2['ok'], (awg1, awg2)
sc1 = nb('scope', '--rate', '200000', '--samples', '512', '--fft', '--loopback')
assert sc1['internal_loopback'] is True, sc1
ch1, ch2 = sc1['ch1_stats'], sc1['ch2_stats']
p1, p2 = sc1['ch1_fft_peaks'], sc1['ch2_fft_peaks']
print(f'  Sine/Square 200kSPS: CH1={ch1[\"freq_hz\"]:.1f}Hz {ch1[\"vpp_v\"]:.3f}Vpp (FFT#1={p1[0][\"freq_hz\"]:.0f}Hz {p1[0][\"magnitude_dbv\"]:.1f}dBV), '
      f'CH2={ch2[\"freq_hz\"]:.1f}Hz {ch2[\"vpp_v\"]:.3f}Vpp (FFT#1={p2[0][\"freq_hz\"]:.0f}Hz, #2={p2[1][\"freq_hz\"]:.0f}Hz)')
assert 2350.0 <= ch1['freq_hz'] <= 2650.0 and 2.15 <= ch1['vpp_v'] <= 2.65, ch1
assert abs(p1[0]['freq_hz'] - 2500.0) <= 450.0, p1
# Pure sine: 2nd strongest local peak must be at least 20 dB below fundamental
assert (p1[0]['magnitude_dbv'] - p1[1]['magnitude_dbv']) > 20.0, f'Sine THD too high: {p1}'

assert 2350.0 <= ch2['freq_hz'] <= 2650.0 and 1.80 <= ch2['vpp_v'] <= 2.25, ch2
sq_f1 = peak_near(p2, 2500.0)
sq_f3 = peak_near(p2, 7500.0)
assert sq_f1 is not None and sq_f3 is not None, f'Square missing f1/3*f1 harmonics: {p2}'
sq_rel3 = sq_f3['magnitude_dbv'] - sq_f1['magnitude_dbv']
print(f'    Square 3rd harmonic rel level: {sq_rel3:.2f} dB (ideal -9.54 dB)')
assert -13.0 <= sq_rel3 <= -6.5, f'Square 3rd harmonic out of spec: {sq_rel3:.2f} dB ({p2})'

# 5b. Triangle (CH1 2.5 kHz) + Ramp/Sawtooth (CH2 2.5 kHz) -> verify weak 3rd (~-19 dB) vs strong 2nd even (~-6 dB)
nb('awg', '--ch', '0', '--wave', 'triangle', '--freq', '2500', '--vpp', '2.0')
nb('awg', '--ch', '1', '--wave', 'ramp', '--freq', '2500', '--vpp', '2.0')
sc2 = nb('scope', '--rate', '200000', '--samples', '512', '--fft', '--loopback')
tri_p, ramp_p = sc2['ch1_fft_peaks'], sc2['ch2_fft_peaks']
tri_f1 = peak_near(tri_p, 2500.0)
tri_f3 = peak_near(tri_p, 7500.0)
ramp_f1 = peak_near(ramp_p, 2500.0)
ramp_f2 = peak_near(ramp_p, 5000.0)
assert tri_f1 is not None and ramp_f1 is not None and ramp_f2 is not None, (tri_p, ramp_p)
ramp_rel2 = ramp_f2['magnitude_dbv'] - ramp_f1['magnitude_dbv']
tri_rel3 = (tri_f3['magnitude_dbv'] - tri_f1['magnitude_dbv']) if tri_f3 else -30.0
print(f'  Tri/Ramp 200kSPS: Tri 3rd={tri_rel3:.2f} dB (ideal -19.1 dB), Ramp 2nd={ramp_rel2:.2f} dB (ideal -6.02 dB)')
assert tri_rel3 <= -14.0, f'Triangle 3rd harmonic too large: {tri_rel3:.2f} dB ({tri_p})'
assert -9.5 <= ramp_rel2 <= -3.0, f'Ramp 2nd even harmonic out of spec: {ramp_rel2:.2f} dB ({ramp_p})'

# 5c. External Probe mode (internal_loopback=False -> PA6/PA7 on J10, disconnected from PA4/PA5)
ext = nb('scope', '--rate', '200000', '--samples', '256')
print(f'  External Probe (PA6/PA7): loopback={ext[\"internal_loopback\"]} CH1={ext[\"ch1_stats\"][\"vpp_v\"]:.3f}Vpp, CH2={ext[\"ch2_stats\"][\"vpp_v\"]:.3f}Vpp')
assert ext['internal_loopback'] is False, ext
assert ext['ch1_stats']['vpp_v'] < 0.8 and ext['ch2_stats']['vpp_v'] < 0.8, ext

# 5d. 20 MSPS HSADC burst (PC0) & zero-glitch DC flatness at 100 kSPS
hs = nb('scope', '--rate', '20000000', '--samples', '256', '--loopback')
print(f'  HSADC Burst: rate={hs[\"sample_rate_hz\"]}Hz frame_id={hs[\"frame_id\"]} '
      f'ch1_vmean={hs[\"ch1_stats\"][\"vmean_v\"]:.3f}V vpp={hs[\"ch1_stats\"][\"vpp_v\"]:.3f}V')
assert hs['sample_rate_hz'] == 20000000, hs
assert hs['ch1_stats']['vpp_v'] < 0.12, f'HSADC startup/settling transient too large: {hs[\"ch1_stats\"]}'

nb('awg', '--ch', '0', '--wave', 'dc', '--offset', '0.5')
nb('awg', '--ch', '1', '--wave', 'dc', '--offset', '-0.5')
dc = nb('scope', '--rate', '100000', '--samples', '256', '--loopback')
print(f'  DC Flatness 100kSPS: CH1={dc[\"ch1_stats\"][\"vmean_v\"]:.3f}V ({dc[\"ch1_stats\"][\"vpp_v\"]:.4f}Vpp), '
      f'CH2={dc[\"ch2_stats\"][\"vmean_v\"]:.3f}V ({dc[\"ch2_stats\"][\"vpp_v\"]:.4f}Vpp)')
assert dc['ch1_stats']['vpp_v'] < 0.05, dc['ch1_stats']
assert dc['ch2_stats']['vpp_v'] < 0.05, dc['ch2_stats']

# 5e. Hardware Trigger Modes (Rising, Falling, CH2 Source, Auto Fallback, Normal Wait, Single)
nb('awg', '--ch', '0', '--wave', 'sine', '--freq', '2500', '--vpp', '2.4')
nb('awg', '--ch', '1', '--wave', 'square', '--freq', '2500', '--vpp', '2.0')
tr_rise = nb('scope', '--rate', '200000', '--samples', '256', '--loopback',
             '--trig-mode', 'normal', '--trig-edge', 'rising', '--trig-src', 'ch1',
             '--trig-level', '0.0', '--pre-trig', '25', '--samples-out')
assert tr_rise['triggered'] is True and tr_rise['trigger_index'] == 64, tr_rise
assert tr_rise['ch1_volts'][66] > tr_rise['ch1_volts'][62], 'Rising trigger slope mismatch'

tr_fall = nb('scope', '--rate', '200000', '--samples', '256', '--loopback',
             '--trig-mode', 'normal', '--trig-edge', 'falling', '--trig-src', 'ch1',
             '--trig-level', '0.0', '--pre-trig', '25', '--samples-out')
assert tr_fall['triggered'] is True and tr_fall['trigger_index'] == 64, tr_fall
assert tr_fall['ch1_volts'][66] < tr_fall['ch1_volts'][62], 'Falling trigger slope mismatch'

tr_ch2 = nb('scope', '--rate', '200000', '--samples', '256', '--loopback',
            '--trig-mode', 'normal', '--trig-edge', 'rising', '--trig-src', 'ch2',
            '--trig-level', '0.0', '--pre-trig', '25', '--samples-out')
assert tr_ch2['triggered'] is True and tr_ch2['ch2_volts'][66] > tr_ch2['ch2_volts'][62], tr_ch2

tr_auto_miss = nb('scope', '--rate', '200000', '--samples', '256', '--loopback',
                  '--trig-mode', 'auto', '--trig-edge', 'rising', '--trig-level', '1.55')
assert tr_auto_miss['triggered'] is False and tr_auto_miss['num_samples'] == 256, tr_auto_miss

tr_norm_miss = nb('scope', '--rate', '200000', '--samples', '256', '--loopback',
                  '--trig-mode', 'normal', '--trig-edge', 'rising', '--trig-level', '1.55')
assert tr_norm_miss['triggered'] is False and tr_norm_miss['num_samples'] == 0, tr_norm_miss

tr_single = nb('scope', '--rate', '200000', '--samples', '256', '--loopback',
               '--trig-mode', 'single', '--trig-edge', 'rising', '--trig-level', '0.0')
assert tr_single['triggered'] is True and tr_single['num_samples'] == 256, tr_single
print('  Hardware Trigger Modes: Rising/Falling/CH2/Auto-Fallback/Normal-Wait/Single PASSED!')

# 5f. Oscilloscope Math Mode, Calculus Cross-Checks & Glitch/Noise Tests on Real Silicon
nb('awg', '--ch', '0', '--wave', 'sine', '--freq', '2500', '--vpp', '2.0')
nb('awg', '--ch', '1', '--wave', 'sine', '--freq', '2500', '--vpp', '2.0')
m_mul = nb('scope', '--rate', '200000', '--samples', '512', '--loopback',
           '--math', 'mul', '--math-scale', '2.0', '--math-unit', 'W', '--fft', '--stats')
assert m_mul['math_op'] == 'multiply' and m_mul['math_stats']['unit'] == 'W', m_mul
assert 1.5 <= m_mul['math_stats']['vpp'] <= 2.6, m_mul['math_stats']
assert abs(m_mul['math_fft_peaks'][0]['freq_hz'] - 5000.0) <= 500.0, m_mul['math_fft_peaks']
assert 1.25 <= m_mul['ch1_ext_stats']['crest_factor'] <= 1.60, m_mul['ch1_ext_stats']
assert 43.0 <= m_mul['ch1_ext_stats']['duty_cycle_pct'] <= 57.0, m_mul['ch1_ext_stats']

# Derivative timing accuracy check: d/dt(1.0*sin(2*pi*2.5kHz*t)) -> Vpp = 2*2*pi*2.5 = 31.42 V/ms
m_deriv = nb('scope', '--rate', '200000', '--samples', '512', '--loopback', '--math', 'deriv_ch1')
assert 24.0 <= m_deriv['math_stats']['vpp'] <= 39.0, m_deriv['math_stats']

# Square crest factor (~1.00) + Square -> Triangle integral duality (CF ~= sqrt(3) = 1.732)
# 400 samples @ 200 kSPS = exact 2.000 ms (5 full cycles of 2500 Hz -> zero window-mean tilt!)
nb('awg', '--ch', '0', '--wave', 'square', '--freq', '2500', '--vpp', '2.0')
m_int = nb('scope', '--rate', '200000', '--samples', '400', '--loopback',
           '--math', 'integ_ch1', '--fft', '--stats')
assert 0.90 <= m_int['ch1_ext_stats']['crest_factor'] <= 1.15, m_int['ch1_ext_stats']
assert 1.48 <= m_int['math_stats']['crest_factor'] <= 1.98, m_int['math_stats']
int_f1, int_f3 = peak_near(m_int['math_fft_peaks'], 2500.0), peak_near(m_int['math_fft_peaks'], 7500.0)
assert int_f1 and int_f3 and -25.0 <= (int_f3['magnitude_dbv'] - int_f1['magnitude_dbv']) <= -14.0, m_int['math_fft_peaks']

# Inter-channel DC match (|CH1 - CH2|) + zero-glitch DC derivative + LPF noise check
nb('awg', '--ch', '0', '--wave', 'dc', '--vpp', '0.0', '--offset', '0.5')
nb('awg', '--ch', '1', '--wave', 'dc', '--vpp', '0.0', '--offset', '0.5')
m_abs = nb('scope', '--rate', '100000', '--samples', '256', '--loopback', '--math', 'abs_diff')
assert m_abs['math_stats']['max'] < 0.08, m_abs['math_stats']
m_dglitch = nb('scope', '--rate', '100000', '--samples', '256', '--loopback', '--math', 'deriv_ch1')
assert m_dglitch['math_stats']['vpp'] < 2.0, m_dglitch['math_stats']
m_lpf = nb('scope', '--rate', '100000', '--samples', '256', '--loopback', '--math', 'lpf_ch1', '--stats')
assert m_lpf['math_stats']['ac_rms'] <= m_lpf['ch1_ext_stats']['ac_rms'] + 0.002, m_lpf

# Differential DC offset shift check (CH1 sine - CH2 DC)
nb('awg', '--ch', '0', '--wave', 'sine', '--freq', '2500', '--vpp', '2.0')
m_sub = nb('scope', '--rate', '200000', '--samples', '256', '--loopback', '--math', 'sub')
assert -0.65 <= m_sub['math_stats']['mean'] <= -0.35 and 1.75 <= m_sub['math_stats']['vpp'] <= 2.25, m_sub['math_stats']
print(f'  Math Mode & Physics Tests: CH1*CH2 2xFFT={m_mul[\"math_fft_peaks\"][0][\"freq_hz\"]:.0f}Hz '
      f'dV/dt={m_deriv[\"math_stats\"][\"vpp\"]:.1f}V/ms int(sq)CF={m_int[\"math_stats\"][\"crest_factor\"]:.2f} '
      f'|DC1-DC2|max={m_abs[\"math_stats\"][\"max\"]:.3f}V PASSED!')

# Restore default 1 kHz Sine / 2 kHz Triangle boot tones & 100 kSPS internal loopback
nb('awg', '--ch', '0', '--wave', 'sine', '--freq', '1000', '--vpp', '2.0')
nb('awg', '--ch', '1', '--wave', 'triangle', '--freq', '2000', '--vpp', '1.0')
nb('scope', '--rate', '100000', '--samples', '256', '--loopback')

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
