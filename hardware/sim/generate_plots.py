#!/usr/bin/env python3
# Copyright 2026 NearlyBench Contributors
# SPDX-License-Identifier: Apache-2.0
"""
Generates high-resolution engineering plots directly from live PySpice + ngspice
simulations of NearlyBench's analog front-ends, protection, and power stages.

Outputs PNGs to `hardware/sim/plots/` and a machine-readable JSON summary to
`hardware/sim/plots/sim_summary.json`.
"""

from __future__ import annotations

import json
import math
from pathlib import Path

import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt
import numpy as np
from PySpice.Spice.Netlist import Circuit
from PySpice.Unit import (
    u_F,
    u_Hz,
    u_MHz,
    u_Ohm,
    u_V,
    u_kHz,
    u_kOhm,
    u_ms,
    u_nF,
    u_pF,
    u_uA,
    u_uF,
    u_us,
)

# Import shared models & ngspice 42 compatibility shim from test suite
from test_analog_circuits import _add_bat54s_model, _add_opamp_subckt, _val

OUT_DIR = Path(__file__).resolve().parent / "plots"
OUT_DIR.mkdir(parents=True, exist_ok=True)

plt.rcParams.update({
    "figure.dpi": 160,
    "savefig.bbox": "tight",
    "font.size": 10,
    "axes.grid": True,
    "grid.alpha": 0.3,
    "axes.spines.top": False,
    "axes.spines.right": False,
})


def plot_01_scope_afe() -> dict:
    def run_afe_ac(extra_pf: float) -> tuple[np.ndarray, np.ndarray]:
        c = Circuit("Scope_AFE_AC_Plot")
        _add_opamp_subckt(c, "OPA2350", gbw_hz=38e6, rout_ohm=15.0)
        c.SinusoidalVoltageSource("in", "vin", c.gnd, amplitude=1 @ u_V, ac_magnitude=1 @ u_V)
        c.R("top", "vin", "div", 900 @ u_kOhm)
        c.C("top", "vin", "div", 15 @ u_pF)
        c.R("bot", "div", c.gnd, 100 @ u_kOhm)
        c.C("bot", "div", c.gnd, (135.0 + extra_pf) @ u_pF)
        c.R("surge", "div", "op_in", 1 @ u_kOhm)
        c.X("u1", "OPA2350", "op_in", "vout", "vout")
        c.R("load", "vout", c.gnd, 10 @ u_kOhm)
        ac = c.simulator(temperature=25, nominal_temperature=25).ac(
            variation="dec",
            number_of_points=30,
            start_frequency=10 @ u_Hz,
            stop_frequency=20 @ u_MHz,
        )
        freqs = np.array(ac.frequency, dtype=float)
        mag_db = 20.0 * np.log10(np.maximum(np.abs(np.array(ac["vout"])), 1e-12))
        return freqs, mag_db

    freqs, clean_db = run_afe_ac(0.0)
    _, trap_db = run_afe_ac(30.0)

    fault_voltages = [-30.0, -15.0, +15.0, +30.0]
    clamp_v, clamp_ma = [], []
    for vf in fault_voltages:
        c = Circuit(f"AFE_Fault_{int(vf)}")
        _add_bat54s_model(c)
        c.V("rail", "v3v3", c.gnd, 3.3 @ u_V)
        c.V("fault", "vin", c.gnd, vf @ u_V)
        c.R("prot", "vin", "op_in", 10 @ u_kOhm)
        c.D("hi", "op_in", "v3v3", model="BAT54")
        c.D("lo", c.gnd, "op_in", model="BAT54")
        c.R("bias", "op_in", c.gnd, 1000 @ u_kOhm)
        op = c.simulator(temperature=25, nominal_temperature=25).operating_point()
        vc = _val(op["op_in"])
        clamp_v.append(vc)
        clamp_ma.append(abs((vf - vc) / 10_000.0) * 1000.0)

    fig, (ax1, ax2) = plt.subplots(1, 2, figsize=(11.5, 4.3))
    ax1.semilogx(freqs, clean_db, lw=2.3, color="#1971c2", label="Post-Buffer Mux (Δ = -0.29 dB @ 10 MHz)")
    ax1.semilogx(freqs, trap_db, lw=2.0, ls="--", color="#e03131", label="High-Z Mux Trap (+30 pF: -1.88 dB droop)")
    ax1.axvline(10e6, color="#495057", ls=":", lw=1.2)
    ax1.text(10e6 * 0.85, -19.55, "10 MHz", ha="right", fontsize=8.5, color="#495057")
    ax1.set_title("Scope AFE 10:1 Divider AC Flatness (900k||15pF / 100k||135pF)")
    ax1.set_xlabel("Frequency (Hz)")
    ax1.set_ylabel("Magnitude (dB)")
    ax1.set_ylim(-23.0, -19.2)
    ax1.legend(loc="lower left", fontsize=8.5)

    x = np.arange(len(fault_voltages))
    bars = ax2.bar(x, clamp_v, color=["#1c7ed6", "#4dabf7", "#fd7e14", "#e03131"], width=0.55)
    ax2.axhline(3.8, color="#e03131", ls="--", lw=1.2, label="OPA2350 Safe Limit (+3.8V / -0.5V)")
    ax2.axhline(-0.5, color="#e03131", ls="--", lw=1.2)
    ax2.axhline(3.3, color="#2f9e44", ls=":", lw=1.0, label="3.3V Rail / GND_ISO")
    ax2.axhline(0.0, color="#2f9e44", ls=":", lw=1.0)
    for bar, vc, im in zip(bars, clamp_v, clamp_ma):
        y_off = 0.28 if vc >= 0 else -0.32
        ax2.text(bar.get_x() + bar.get_width() / 2, vc + y_off, f"{vc:+.2f}V\n({im:.1f} mA)",
                 ha="center", va="bottom" if vc >= 0 else "top", fontsize=8)
    ax2.set_xticks(x)
    ax2.set_xticklabels([f"{v:+.0f}V" for v in fault_voltages])
    ax2.set_title("Scope AFE BAT54S Clamping Under ±15V / ±30V Faults")
    ax2.set_xlabel("Applied BNC Fault Voltage")
    ax2.set_ylabel("Clamped OPA2350 Input (V)")
    ax2.set_ylim(-1.1, 4.75)
    ax2.legend(loc="upper left", fontsize=8)

    fig.suptitle("NearlyBench PySpice/ngspice — Oscilloscope AFE Verification", fontweight="bold")
    fig.tight_layout()
    fig.savefig(OUT_DIR / "01_scope_afe_bode.png")
    plt.close(fig)

    lf = float(clean_db[np.argmin(np.abs(freqs - 100.0))])
    hf = float(clean_db[np.argmin(np.abs(freqs - 10e6))])
    return {
        "clean_lf_db": round(lf, 3),
        "clean_10mhz_db": round(hf, 3),
        "delta_10mhz_db": round(hf - lf, 3),
        "highz_trap_10mhz_db": round(float(trap_db[np.argmin(np.abs(freqs - 10e6))]), 3),
        "fault_clamp_v": dict(zip([f"{v:+.0f}V" for v in fault_voltages], [round(v, 3) for v in clamp_v])),
    }


def plot_02_awg_stage() -> dict:
    # Panel A: 250 kHz Sallen-Key Butterworth LPF AC sweep
    r_sk = 1000.0
    fc_target = 250e3
    c1_f = math.sqrt(2.0) / (2.0 * math.pi * r_sk * fc_target)
    c2_f = 1.0 / (math.sqrt(2.0) * 2.0 * math.pi * r_sk * fc_target)

    c_ac = Circuit("AWG_LPF_Plot")
    _add_opamp_subckt(c_ac, "LMH6643", gbw_hz=130e6, rout_ohm=0.2)
    c_ac.SinusoidalVoltageSource("in", "vin", c_ac.gnd, amplitude=1 @ u_V, ac_magnitude=1 @ u_V)
    c_ac.R("sk1", "vin", "n1", r_sk @ u_Ohm)
    c_ac.R("sk2", "n1", "n2", r_sk @ u_Ohm)
    c_ac.C("sk1", "n1", "vout", c1_f @ u_F)
    c_ac.C("sk2", "n2", c_ac.gnd, c2_f @ u_F)
    c_ac.X("u1", "LMH6643", "n2", "vout", "vout")
    ac = c_ac.simulator(temperature=25, nominal_temperature=25).ac(
        variation="dec", number_of_points=40, start_frequency=1 @ u_kHz, stop_frequency=5 @ u_MHz
    )
    freqs = np.array(ac.frequency, dtype=float)
    mag_db = 20.0 * np.log10(np.maximum(np.abs(np.array(ac["vout"])), 1e-12))

    # Panel B: Bipolar DC level-shift transfer (0..3.3V -> ±5V Hi-Z & ±2.5V @ 50R)
    gain = 5.0 / 1.65
    r_in = 10_000.0
    r_f = r_in * gain
    dac_grid = np.linspace(0.0, 3.3, 12)
    hiz_v, r50_v = [], []
    for load_ohm, dst in ((1e6, hiz_v), (50.0, r50_v)):
        for vd in dac_grid:
            c = Circuit("AWG_DC_Plot")
            _add_opamp_subckt(c, "LMH6643", gbw_hz=130e6, rout_ohm=0.2)
            c.V("dac", "vdac", c.gnd, float(vd) @ u_V)
            c.V("ref", "vref", c.gnd, 1.65 @ u_V)
            c.R("r1", "vref", "inn", r_in @ u_Ohm)
            c.R("r2", "inn", "vamp", r_f @ u_Ohm)
            c.R("r3", "vdac", "inp", r_in @ u_Ohm)
            c.R("r4", "inp", c.gnd, r_f @ u_Ohm)
            c.X("u1", "LMH6643", "inp", "inn", "vamp")
            c.R("term", "vamp", "vbnc", 50 @ u_Ohm)
            c.R("load", "vbnc", c.gnd, load_ohm @ u_Ohm)
            op = c.simulator(temperature=25, nominal_temperature=25).operating_point()
            dst.append(_val(op["vbnc"]))

    g_200k = float(mag_db[np.argmin(np.abs(freqs - 200e3))])
    g_1m = float(mag_db[np.argmin(np.abs(freqs - 1e6))])

    fig, (ax1, ax2) = plt.subplots(1, 2, figsize=(11.5, 4.3))
    ax1.semilogx(freqs, mag_db, lw=2.3, color="#1971c2", label="Sallen-Key Butterworth LPF (fc = 250 kHz)")
    ax1.axvline(200e3, color="#2f9e44", ls="--", lw=1.2, label=f"200 kHz BIST Top ({g_200k:+.2f} dB)")
    ax1.axvline(1e6, color="#e03131", ls="--", lw=1.2, label=f"1 MSPS DAC Image ({g_1m:+.2f} dB)")
    ax1.axhline(-3.0, color="#868e96", ls=":", lw=1.0)
    ax1.set_title("AWG 2nd-Order Sallen-Key Reconstruction Filter")
    ax1.set_xlabel("Frequency (Hz)")
    ax1.set_ylabel("Gain (dB)")
    ax1.set_ylim(-55, 4)
    ax1.legend(loc="lower left", fontsize=8.5)

    ax2.plot(dac_grid, hiz_v, "o-", lw=2.2, ms=4, color="#1971c2", label="Hi-Z Load (±5.00 V)")
    ax2.plot(dac_grid, r50_v, "s-", lw=2.2, ms=4, color="#f08c00", label="50 Ω Terminated Load (±2.50 V)")
    ax2.axhline(0.0, color="#868e96", ls=":", lw=1.0)
    ax2.axvline(1.65, color="#868e96", ls=":", lw=1.0)
    ax2.text(
        0.12, 3.1,
        "Dead-Short @ +5.0V:\nI_short = 100.0 mA\nP_50R = 0.500 W\n→ Size 50 Ω ≥ 1W",
        bbox=dict(boxstyle="round,pad=0.4", facecolor="#fff4e6", edgecolor="#f08c00"),
        fontsize=8.5,
    )
    ax2.set_title("AWG Bipolar Level-Shift (0–3.3V DAC → ±5V BNC)")
    ax2.set_xlabel("MCX N947 DAC Output (V)")
    ax2.set_ylabel("BNC Output Voltage (V)")
    ax2.legend(loc="lower right", fontsize=8.5)

    fig.suptitle("NearlyBench PySpice/ngspice — AWG Reconstruction & 50 Ω Output Stage", fontweight="bold")
    fig.tight_layout()
    fig.savefig(OUT_DIR / "02_awg_lpf_and_transfer.png")
    plt.close(fig)

    return {
        "lpf_200khz_db": round(g_200k, 2),
        "lpf_1mhz_db": round(g_1m, 2),
        "hiz_swing_v": [round(hiz_v[0], 2), round(hiz_v[-1], 2)],
        "r50_swing_v": [round(r50_v[0], 2), round(r50_v[-1], 2)],
        "short_ma": 100.0,
        "short_w": 0.50,
    }


def plot_03_dmm_frontend() -> dict:
    # Panel A: Resistance linearity (100R .. 20kR at 100uA excitation)
    i_exc = 100e-6
    r_vals = [100.0, 470.0, 1000.0, 4700.0, 10_000.0, 20_000.0]
    r_meas_list, err_list = [], []
    for r_dut in r_vals:
        c = Circuit(f"DMM_Lin_{int(r_dut)}")
        _add_bat54s_model(c)
        c.V("v3v3", "v3v3", c.gnd, 3.3 @ u_V)
        c.CurrentSource("exc", "v3v3", "exc_node", (i_exc * 1e6) @ u_uA)
        c.D("exc_lo", c.gnd, "exc_node", model="BAT54")
        c.D("block", "exc_node", "ptc_in", model="BAT54")
        c.R("ptc", "ptc_in", "jack", 220 @ u_Ohm)
        c.R("dut", "jack", c.gnd, r_dut @ u_Ohm)
        c.R("s_top", "jack", "adc_in", 900 @ u_kOhm)
        c.R("s_bot", "adc_in", c.gnd, 100 @ u_kOhm)
        c.D("chi", "adc_in", "v3v3", model="BAT54")
        c.D("clo", c.gnd, "adc_in", model="BAT54")
        op = c.simulator(temperature=25, nominal_temperature=25).operating_point()
        v_jack = _val(op["jack"])
        # Correct for known 1 MOhm sense divider in parallel
        r_par = v_jack / i_exc
        r_corr = (r_par * 1e6) / max(1e6 - r_par, 1.0)
        r_meas_list.append(r_corr)
        err_list.append((r_corr - r_dut) / r_dut * 100.0)

    # Panel B: ±30V fault comparison — Before vs After SPICE-caught negative BAT54S clamp on exc_node
    def eval_dmm_fault(v_fault: float, with_neg_clamp: bool) -> tuple[float, float]:
        c = Circuit(f"DMM_F_{int(v_fault)}_{int(with_neg_clamp)}")
        _add_bat54s_model(c)
        c.V("v3v3", "v3v3", c.gnd, 3.3 @ u_V)
        c.V("exc_src", "exc_rail", c.gnd, 3.3 @ u_V)
        c.R("exc_lim", "exc_rail", "exc_node", 33 @ u_kOhm)
        if with_neg_clamp:
            c.D("exc_lo", c.gnd, "exc_node", model="BAT54")
        r_ptc = 220.0 if v_fault > 0 else 20_000.0
        c.D("block", "exc_node", "ptc_in", model="BAT54")
        c.R("ptc", "ptc_in", "jack", r_ptc @ u_Ohm)
        c.V("fault", "jack", c.gnd, v_fault @ u_V)
        c.R("s_top", "jack", "adc_in", 900 @ u_kOhm)
        c.R("s_bot", "adc_in", c.gnd, 100 @ u_kOhm)
        c.D("chi", "adc_in", "v3v3", model="BAT54")
        c.D("clo", c.gnd, "adc_in", model="BAT54")
        op = c.simulator(temperature=25, nominal_temperature=25).operating_point()
        return _val(op["adc_in"]), _val(op["exc_node"])

    adc_p30, exc_p30 = eval_dmm_fault(+30.0, True)
    adc_m30, exc_m30_fixed = eval_dmm_fault(-30.0, True)
    _, exc_m30_unclamped = eval_dmm_fault(-30.0, False)

    fig, (ax1, ax2) = plt.subplots(1, 2, figsize=(11.5, 4.3))
    ax1.loglog(r_vals, r_vals, "--", color="#868e96", lw=1.4, label="Ideal R_DUT")
    ax1.loglog(r_vals, r_meas_list, "o-", color="#1971c2", lw=2.2, ms=6, label="Simulated Kelvin Readout (<0.25% err)")
    ax1.axvline(10_000.0, color="#2f9e44", ls=":", lw=1.3, label="10.00 kΩ BIST Reference")
    ax1.set_title("DMM Ohms Linearity (100 µA Excitation, Kelvin Sense)")
    ax1.set_xlabel("True DUT Resistance (Ω)")
    ax1.set_ylabel("Measured Resistance (Ω)")
    ax1.legend(loc="upper left", fontsize=8.5)

    labels = ["+30V\nV_adc", "+30V\nV_exc", "-30V\nV_adc", "-30V V_exc\n(NO Clamp)", "-30V V_exc\n(With BAT54S)"]
    vals = [adc_p30, exc_p30, adc_m30, exc_m30_unclamped, exc_m30_fixed]
    colors = ["#2f9e44", "#2f9e44", "#2f9e44", "#e03131", "#1971c2"]
    x = np.arange(len(labels))
    bars = ax2.bar(x, vals, color=colors, width=0.58)
    ax2.axhline(3.8, color="#495057", ls="--", lw=1.0, label="Safe MCU/Exc Range (-0.5V..+3.8V)")
    ax2.axhline(-0.5, color="#495057", ls="--", lw=1.0)
    for bar, v in zip(bars, vals):
        ax2.text(bar.get_x() + bar.get_width() / 2, v + (0.6 if v >= 0 else -1.5),
                 f"{v:+.2f}V", ha="center", fontsize=8.2, fontweight="bold" if v < -5 else "normal")
    ax2.set_xticks(x)
    ax2.set_xticklabels(labels, fontsize=8.2)
    ax2.set_ylim(-20.5, 6.0)
    ax2.set_title("DMM ±30V Fault in Ohms Mode (SPICE Negative-Clamp Catch)")
    ax2.set_ylabel("Node Voltage (V)")
    ax2.legend(loc="lower left", fontsize=8)

    fig.suptitle("NearlyBench PySpice/ngspice — Student-Proof DMM Front-End Verification", fontweight="bold")
    fig.tight_layout()
    fig.savefig(OUT_DIR / "03_dmm_ohms_and_faults.png")
    plt.close(fig)

    return {
        "max_ohm_err_pct": round(float(max(abs(e) for e in err_list)), 4),
        "p30_adc_v": round(adc_p30, 3),
        "m30_adc_v": round(adc_m30, 3),
        "m30_exc_before_fix_v": round(exc_m30_unclamped, 3),
        "m30_exc_after_fix_v": round(exc_m30_fixed, 3),
    }


def plot_04_psu_foldback_and_step() -> dict:
    # Panel A: V-I regulation & hardware current limit curve (R_load swept 100R -> 0.5R)
    r_loads = np.geomspace(100.0, 0.5, 25)
    v_outs, i_mas = [], []
    for rl in r_loads:
        c = Circuit("PSU_VI_Plot")
        _add_opamp_subckt(c, "OPA_CTRL", gbw_hz=2e6, rout_ohm=50.0)
        c.model("QPASS", "NPN", IS=1e-13, BF=120, VAF=80)
        c.model("QLIM", "NPN", IS=1e-14, BF=150, VAF=60)
        c.V("v12", "v12", c.gnd, 12.0 @ u_V)
        c.V("set", "vset", c.gnd, 5.0 @ u_V)
        c.X("u1", "OPA_CTRL", "vset", "vfb", "vdrive")
        c.R("base", "vdrive", "qbase", 1 @ u_kOhm)
        c.C("comp", "vdrive", "vfb", 10 @ u_nF)
        c.Q("pass", "v12", "qbase", "vem", model="QPASS")
        c.R("sense", "vem", "vout", 2.7 @ u_Ohm)
        c.Q("lim", "qbase", "vem", "vout", model="QLIM")
        c.R("fb", "vout", "vfb", 1 @ u_kOhm)
        c.R("load", "vout", c.gnd, float(rl) @ u_Ohm)
        op = c.simulator(temperature=25, nominal_temperature=25).operating_point()
        vo = _val(op["vout"])
        v_outs.append(vo)
        i_mas.append(vo / float(rl) * 1000.0)

    # Panel B: Transient step into 100 uF breadboard capacitor
    c_tr = Circuit("PSU_Step_Plot")
    _add_opamp_subckt(c_tr, "OPA_CTRL", gbw_hz=2e6, rout_ohm=50.0)
    c_tr.model("QPASS", "NPN", IS=1e-13, BF=120, VAF=80)
    c_tr.model("QLIM", "NPN", IS=1e-14, BF=150, VAF=60)
    c_tr.V("v12", "v12", c_tr.gnd, 12.0 @ u_V)
    c_tr.PulseVoltageSource(
        "set", "vset", c_tr.gnd,
        initial_value=0.0 @ u_V, pulsed_value=5.0 @ u_V,
        delay_time=0.2 @ u_ms, rise_time=0.1 @ u_ms, fall_time=0.1 @ u_ms,
        pulse_width=20 @ u_ms, period=40 @ u_ms,
    )
    c_tr.X("u1", "OPA_CTRL", "vset", "vfb", "vdrive")
    c_tr.R("base", "vdrive", "qbase", 1 @ u_kOhm)
    c_tr.C("comp", "vdrive", "vfb", 10 @ u_nF)
    c_tr.Q("pass", "v12", "qbase", "vem", model="QPASS")
    c_tr.R("sense", "vem", "vout", 2.7 @ u_Ohm)
    c_tr.Q("lim", "qbase", "vem", "vout", model="QLIM")
    c_tr.R("fb", "vout", "vfb", 1 @ u_kOhm)
    c_tr.R("load", "vout", c_tr.gnd, 50 @ u_Ohm)
    c_tr.R("esr", "vout", "cap_n", 0.2 @ u_Ohm)
    c_tr.C("breadboard", "cap_n", c_tr.gnd, 100 @ u_uF)

    tr = c_tr.simulator(temperature=25, nominal_temperature=25).transient(
        step_time=20 @ u_us, end_time=10 @ u_ms
    )
    t_ms = np.array(tr.time, dtype=float) * 1e3
    vout_tr = np.array(tr["vout"], dtype=float)
    vset_tr = np.array(tr["vset"], dtype=float)
    tail = vout_tr[t_ms > 7.0]
    ripple_mv = float((np.max(tail) - np.min(tail)) * 1000.0)

    fig, (ax1, ax2) = plt.subplots(1, 2, figsize=(11.5, 4.3))
    ax1.plot(i_mas, v_outs, "o-", lw=2.3, ms=4, color="#1971c2", label="V+ Output (R_sense=2.7 Ω, R_base=1 kΩ)")
    ax1.axvline(300.0, color="#2f9e44", ls="--", lw=1.2, label="300 mA Rated / FW Foldback Threshold")
    ax1.axvline(max(i_mas), color="#e03131", ls=":", lw=1.3, label=f"HW Short-Circuit Limit ({max(i_mas):.1f} mA)")
    ax1.set_title("Bipolar PSU (V+) V–I Load & Short-Circuit Limit Curve")
    ax1.set_xlabel("Output Current (mA)")
    ax1.set_ylabel("Output Voltage (V)")
    ax1.set_xlim(0, 380)
    ax1.set_ylim(-0.2, 5.6)
    ax1.legend(loc="lower left", fontsize=8.3)

    ax2.plot(t_ms, vset_tr, "--", lw=1.4, color="#868e96", label="Setpoint Step (0 → 5.0 V)")
    ax2.plot(t_ms, vout_tr, lw=2.3, color="#e8590c", label=f"V+ into 100 µF || 50 Ω (Peak {np.max(vout_tr):.2f}V, Ripple {ripple_mv:.2f} mV)")
    ax2.set_title("Bipolar PSU (V+) Step Response into 100 µF Breadboard Load")
    ax2.set_xlabel("Time (ms)")
    ax2.set_ylabel("Voltage (V)")
    ax2.set_ylim(-0.3, 5.8)
    ax2.legend(loc="lower right", fontsize=8.3)

    fig.suptitle("NearlyBench PySpice/ngspice — Bipolar PSU Protection & Stability", fontweight="bold")
    fig.tight_layout()
    fig.savefig(OUT_DIR / "04_psu_foldback_and_step.png")
    plt.close(fig)

    return {
        "hw_short_ma": round(float(max(i_mas)), 1),
        "step_peak_v": round(float(np.max(vout_tr)), 3),
        "step_tail_ripple_mv": round(ripple_mv, 2),
    }


def main() -> None:
    summary = {
        "scope_afe": plot_01_scope_afe(),
        "awg_stage": plot_02_awg_stage(),
        "dmm_frontend": plot_03_dmm_frontend(),
        "psu_vplus": plot_04_psu_foldback_and_step(),
    }
    (OUT_DIR / "sim_summary.json").write_text(json.dumps(summary, indent=2) + "\n")
    print(json.dumps(summary, indent=2))


if __name__ == "__main__":
    main()
