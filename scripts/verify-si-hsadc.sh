#!/usr/bin/env bash
# Copyright 2026 NearlyBench Contributors
# SPDX-License-Identifier: Apache-2.0
#
# SI-01 Signal Integrity Stress Test for CH32H417 20 MSPS HSADC0 (PC0) vs. 100M Ethernet PHY.
# Runs N consecutive 20 MSPS bursts using Scope Math (`deriv_ch1` glitch detector + `lpf_ch1`
# noise-floor comparison) and reports rolling Min/Mean/Max/StdDev across all bursts.
#
# Usage:
#   make verify-si-hsadc                         # 30 bursts over IPv6 Link-Local (diagnostic report)
#   SI_BURSTS=50 SI_STRICT=1 make verify-si-hsadc # Strict Rev1 / low-Z bench pass/fail gate
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

SI_TARGET="${SI_TARGET:-auto}"
SI_BURSTS="${SI_BURSTS:-30}"
SI_STRICT="${SI_STRICT:-0}"
SI_MAX_VPP="${SI_MAX_VPP:-0.025}"
SI_MAX_DERIV="${SI_MAX_DERIV:-400.0}"

if [[ ! -x "$ROOT_DIR/host/rust/target/debug/nb" ]]; then
  ./scripts/docker-run.sh 'cd /workspace/host/rust && cargo build -p nearlybench-cli'
fi

DOCKER_EXTRA_ARGS="--network host" ./scripts/docker-run.sh "python3 - <<'PY'
import json, math, statistics, subprocess, sys

target = '${SI_TARGET}'
bursts = int('${SI_BURSTS}')
strict = '${SI_STRICT}' == '1'
max_vpp_gate = float('${SI_MAX_VPP}')
max_deriv_gate = float('${SI_MAX_DERIV}')

def nb(*args):
    out = subprocess.check_output(
        ['/workspace/host/rust/target/debug/nb', '--rpc', target, *args],
        text=True,
    )
    return json.loads(out)

info = nb('info')
print(f'=== SI-01 HSADC0 (PC0) 20 MSPS Signal Integrity Stress Test ({bursts} bursts) ===')
print(f'  Target: {target} | Board: {info[\"board_name\"]} ({info[\"mcu_name\"]})')

vpps = []
ac_rmss = []
deriv_vpps = []
glitch_bursts = []

for i in range(1, bursts + 1):
    d = nb('scope', '--rate', '20000000', '--samples', '256', '--math', 'deriv_ch1', '--stats')
    ch1 = d['ch1_ext_stats']
    dv = d['math_stats']
    vpp = ch1['vpp']
    ac_rms = ch1['ac_rms']
    dv_vpp = dv['vpp']
    vpps.append(vpp)
    ac_rmss.append(ac_rms)
    deriv_vpps.append(dv_vpp)
    if vpp > max_vpp_gate or dv_vpp > max_deriv_gate:
        glitch_bursts.append((i, vpp, ac_rms, dv_vpp))

# One LPF comparison burst to separate wideband HF noise from slow drift
lpf = nb('scope', '--rate', '20000000', '--samples', '256', '--math', 'lpf_ch1', '--stats')
raw_ac = lpf['ch1_ext_stats']['ac_rms']
lpf_ac = lpf['math_stats']['ac_rms']

def fmt_stats(vals):
    sd = statistics.stdev(vals) if len(vals) > 1 else 0.0
    return f'min={min(vals):.4f} mean={statistics.mean(vals):.4f} max={max(vals):.4f} sigma={sd:.4f}'

print(f'  Vpp (V)         : {fmt_stats(vpps)}')
print(f'  AC-RMS (V)      : {fmt_stats(ac_rmss)}')
print(f'  dV/dt Vpp (V/ms): {fmt_stats(deriv_vpps)}')
print(f'  LPF Noise Check : raw_ac_rms={raw_ac:.5f} V -> lpf_ac_rms={lpf_ac:.5f} V')
print(f'  Bursts above gate (Vpp>{max_vpp_gate}V or dV/dt>{max_deriv_gate}V/ms): {len(glitch_bursts)}/{bursts}')
for (idx, vpp, ac_rms, dv_vpp) in glitch_bursts[:10]:
    print(f'    - burst #{idx:02d}: Vpp={vpp:.4f} V, AC-RMS={ac_rms:.4f} V, dV/dt={dv_vpp:.1f} V/ms')

if not glitch_bursts:
    print('  VERDICT: CLEAN (< 25 mVpp & low dV/dt across all bursts — SI-01 mitigated / quiet!)')
else:
    print('  VERDICT: EMI BURSTS DETECTED (expected if PC0/P2 is floating on nanoCH32H417; '
          're-test with PA4->100ohm->PC0 or Rev1 AFE + dedicated 3.3VA LDO)')
    if strict:
        sys.exit(1)
PY"
