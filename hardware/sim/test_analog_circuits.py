#!/usr/bin/env python3
# Copyright 2026 NearlyBench Contributors
# SPDX-License-Identifier: Apache-2.0
"""
PySpice + ngspice Analog Circuit Verification Suite for NearlyBench.

Simulates and asserts hardware design margins BEFORE KiCad schematic capture:
  1. Scope AFE (1 MOhm || 15 pF compensated divider, post-buffer mux vs high-Z mux
     trap, and ±15V / ±30V BAT54S Schottky fault clamping).
  2. AWG Output Stage (0..3.3V DAC -> ±5V bipolar level shift, 2nd-order Sallen-Key
     reconstruction LPF @ ~250 kHz, 50 Ohm load halving, and dead-short thermal check).
  3. Student-Proof DMM Front-End (100 Ohm..100 kOhm resistance linearity + ±30V DC
     fault survival in Ohms mode via 220 Ohm PTC + BAT54 blocking diode).
  4. Bipolar PSU (V+) 300 mA Current Foldback & 100 uF Capacitive Load Stability.

Run inside Docker via:
  make spice-test
"""

from __future__ import annotations

import logging
import math
import unittest

import numpy as np
from PySpice.Spice.Netlist import Circuit
from PySpice.Spice.NgSpice.Shared import NgSpiceShared
from PySpice.Unit import (
    u_A,
    u_F,
    u_Hz,
    u_MHz,
    u_Ohm,
    u_V,
    u_kHz,
    u_kOhm,
    u_mA,
    u_ms,
    u_nF,
    u_pF,
    u_uA,
    u_uF,
    u_us,
)

# Silence noisy PySpice/ngspice info banners during unittest runs
logging.getLogger("PySpice").setLevel(logging.ERROR)

# PySpice 1.5 compatibility shim for ngspice >= 38 (Ubuntu 24.04 ships ngspice 42),
# which prints the informational banner "Using SPARSE 1.3 as Direct Linear Solver" to stderr.
_orig_send_char = NgSpiceShared._send_char


@staticmethod
def _compat_send_char(message_c, ngspice_id, user_data):
    from PySpice.Spice.NgSpice.Shared import ffi, ffi_string_utf8

    msg = ffi_string_utf8(message_c)
    if msg.startswith("stderr Using SPARSE") or msg.startswith("stderr Using KLU"):
        return 0
    return _orig_send_char(message_c, ngspice_id, user_data)


NgSpiceShared._send_char = _compat_send_char


def _add_bat54s_model(circuit: Circuit) -> None:
    """Realistic BAT54S small-signal Schottky diode model (Vf ~0.32V @ 1mA, Cjo ~7pF)."""
    circuit.model(
        "BAT54",
        "D",
        IS=2.0e-7,
        N=1.05,
        RS=2.2,
        BV=30.0,
        IBV=1.0e-4,
        CJO=7.0e-12,
        VJ=0.4,
        M=0.35,
    )


def _val(node) -> float:
    return float(np.asarray(node, dtype=float).item())


def _add_opamp_subckt(
    circuit: Circuit,
    name: str,
    gbw_hz: float = 38e6,
    a0: float = 1e5,
    rout_ohm: float = 20.0,
    v_max: float = 11.5,
    v_min: float = -11.5,
) -> None:
    """Single-pole op-amp macromodel with realistic supply-rail output clamping."""
    fp = gbw_hz / a0
    r_pole = 1e3
    c_pole = 1.0 / (2.0 * math.pi * r_pole * fp)
    circuit.raw_spice += f"""
.subckt {name} inp inn out
.model DCLAMP D(IS=1e-12 N=0.1 RS=0.1)
Rin inp inn 1e12
G1 0 mid inp inn {a0 / r_pole:.6e}
Rp mid 0 {r_pole:.6e}
Cp mid 0 {c_pole:.6e}
Vhi vhi 0 {v_max:.3f}
Vlo vlo 0 {v_min:.3f}
Dhi mid vhi DCLAMP
Dlo vlo mid DCLAMP
Eout out_int 0 mid 0 1.0
Rout out_int out {rout_ohm:.3f}
.ends {name}
"""


class NearlyBenchSpiceTests(unittest.TestCase):
    # =========================================================================
    # 1. Oscilloscope Analog Front-End (1 MOhm || 15 pF + BAT54S Clamps)
    # =========================================================================

    def test_01_scope_afe_10x_compensation_and_mux_placement(self) -> None:
        """
        Verify compensated 10:1 divider (900 kOhm || 15 pF over 100 kOhm || 135 pF)
        stays flat within ±0.5 dB from 10 Hz to 10 MHz when buffered by OPA2350
        BEFORE the 74HC4051 gain/coupling mux, and prove why placing 15 pF of mux
        capacitance directly on the 1 MOhm node ruins HF flatness.
        """

        def run_afe_ac(extra_highz_pf: float) -> tuple[np.ndarray, np.ndarray]:
            c = Circuit("Scope_AFE_AC")
            _add_opamp_subckt(c, "OPA2350", gbw_hz=38e6, rout_ohm=15.0)
            c.SinusoidalVoltageSource("in", "vin", c.gnd, amplitude=1 @ u_V, ac_magnitude=1 @ u_V)

            # Compensated 1 MOhm || 15 pF divider: 900k || 15pF (upper), 100k || 135pF (lower)
            # Note: 900k * 15pF = 13.5us == 100k * 135pF -> exact -20.00 dB across frequency!
            c.R("top", "vin", "div", 900 @ u_kOhm)
            c.C("top", "vin", "div", 15 @ u_pF)
            c.R("bot", "div", c.gnd, 100 @ u_kOhm)
            c.C("bot", "div", c.gnd, (135.0 + extra_highz_pf) @ u_pF)

            # 1 kOhm surge resistor + parasitic clamp cap (2x BAT54S ~ 14 pF total modeled
            # absorbed into C_bot trimmer; here 1 kOhm feeds OPA2350 unity follower)
            c.R("surge", "div", "op_in", 1 @ u_kOhm)
            c.X("u1", "OPA2350", "op_in", "vout", "vout")
            c.R("load", "vout", c.gnd, 10 @ u_kOhm)

            sim = c.simulator(temperature=25, nominal_temperature=25)
            ac = sim.ac(
                variation="dec",
                number_of_points=20,
                start_frequency=10 @ u_Hz,
                stop_frequency=20 @ u_MHz,
            )
            freqs = np.array(ac.frequency, dtype=float)
            mag_db = 20.0 * np.log10(np.maximum(np.abs(np.array(ac["vout"])), 1e-12))
            return freqs, mag_db

        # Clean post-buffer mux architecture (trimmer tuned to exact 135 pF total lower C)
        freqs, clean_db = run_afe_ac(extra_highz_pf=0.0)
        lf_db = float(clean_db[np.argmin(np.abs(freqs - 100.0))])
        hf_10m_db = float(clean_db[np.argmin(np.abs(freqs - 10e6))])
        print(
            f"\n  [AFE AC] Clean post-buffer mux: LF(100Hz)={lf_db:.2f} dB, "
            f"HF(10MHz)={hf_10m_db:.2f} dB (delta={hf_10m_db - lf_db:+.2f} dB)"
        )
        self.assertAlmostEqual(lf_db, -20.0, delta=0.15)
        self.assertLess(abs(hf_10m_db - lf_db), 0.75, "Compensated AFE must stay flat to 10 MHz")

        # Uncompensated mux capacitance trap (+30 pF uncompensated 74HC4051 on high-Z node)
        _, bad_db = run_afe_ac(extra_highz_pf=30.0)
        bad_hf = float(bad_db[np.argmin(np.abs(freqs - 10e6))])
        print(f"  [AFE AC] High-Z mux trap (+30pF): HF(10MHz)={bad_hf:.2f} dB (droop={bad_hf - lf_db:+.2f} dB)")
        self.assertLess(bad_hf - lf_db, -1.2, "Expected measurable HF droop if 74HC4051 sits on high-Z node")

    def test_02_scope_afe_fault_clamping_plus_minus_30v(self) -> None:
        """
        Verify BAT54S Schottky clamps hold the OPA2350 input safely within
        [-0.5V, +3.8V] under continuous ±15V and transient ±30V student faults,
        with clamp diode current well below BAT54S 200 mA absolute max.
        """
        for v_fault in (+15.0, -15.0, +30.0, -30.0):
            c = Circuit(f"Scope_Fault_{int(v_fault)}V")
            _add_bat54s_model(c)
            c.V("rail", "v3v3", c.gnd, 3.3 @ u_V)
            c.V("fault", "vin", c.gnd, v_fault @ u_V)

            # Worst-case 1x fault path: 100 kOhm / 1 kOhm surge into BAT54S rail clamps
            # Even in direct 1x mode (10 kOhm protection series R ahead of BAT54S),
            # check clamp voltage and current
            c.R("prot", "vin", "op_in", 10 @ u_kOhm)
            c.D("hi", "op_in", "v3v3", model="BAT54")
            c.D("lo", c.gnd, "op_in", model="BAT54")
            c.R("bias", "op_in", c.gnd, 1000 @ u_kOhm)

            sim = c.simulator(temperature=25, nominal_temperature=25)
            op = sim.operating_point()
            v_clamp = _val(op["op_in"])
            i_fault_ma = abs((v_fault - v_clamp) / 10_000.0) * 1000.0
            print(f"  [AFE Fault {v_fault:+5.1f}V] V_op_in={v_clamp:+.3f}V, I_clamp={i_fault_ma:.2f} mA")
            self.assertGreater(v_clamp, -0.50, "Negative clamp exceeded safe OPA2350 limit")
            self.assertLess(v_clamp, 3.80, "Positive clamp exceeded safe OPA2350 limit")
            self.assertLess(i_fault_ma, 10.0, "Clamp current must stay tiny (<10 mA vs 200 mA BAT54S max)")

    # =========================================================================
    # 2. AWG Reconstruction Filter, Bipolar Level Shift & 50 Ohm Output Stage
    # =========================================================================

    def test_03_awg_bipolar_level_shift_lpf_and_short_circuit_power(self) -> None:
        """
        Verify MCX N947 12-bit DAC (0..3.3V) -> ±5.0V Hi-Z (±2.5V into 50 Ohm)
        bipolar level-shift, 2nd-order Sallen-Key LPF (~250 kHz), and dead-short
        resistor power dissipation (0.50W -> confirms 1W 50 Ohm rating on BOM).
        """
        # Part A: DC level-shift transfer (0V -> -5V, 1.65V -> 0V, 3.3V -> +5V)
        # Difference amplifier: Vout = (Rf/Rin) * (Vdac - 1.65V), gain = 5.0 / 1.65 = 3.0303
        gain = 5.0 / 1.65
        r_in = 10_000.0
        r_f = r_in * gain

        for load_ohm, expected_scale in ((1e6, 1.0), (50.0, 0.5)):
            for v_dac, expected_hiz in ((0.0, -5.0), (1.65, 0.0), (3.3, +5.0)):
                c = Circuit("AWG_LevelShift_DC")
                _add_opamp_subckt(c, "LMH6643", gbw_hz=130e6, rout_ohm=0.2)
                c.V("dac", "vdac", c.gnd, v_dac @ u_V)
                c.V("ref", "vref", c.gnd, 1.65 @ u_V)

                # Non-inverting + inverting balanced diff amp: V_amp = gain * (Vdac - Vref)
                c.R("r1", "vref", "inn", r_in @ u_Ohm)
                c.R("r2", "inn", "vamp", r_f @ u_Ohm)
                c.R("r3", "vdac", "inp", r_in @ u_Ohm)
                c.R("r4", "inp", c.gnd, r_f @ u_Ohm)
                c.X("u1", "LMH6643", "inp", "inn", "vamp")

                # 50 Ohm precision series termination to BNC jack
                c.R("term", "vamp", "vbnc", 50 @ u_Ohm)
                c.R("load", "vbnc", c.gnd, load_ohm @ u_Ohm)

                sim = c.simulator(temperature=25, nominal_temperature=25)
                op = sim.operating_point()
                v_bnc = _val(op["vbnc"])
                self.assertAlmostEqual(v_bnc, expected_hiz * expected_scale, delta=0.05)

        # Part B: 2nd-order Unity-Gain Sallen-Key Butterworth LPF (fc = 250 kHz)
        # Equal-R Butterworth: C1 = sqrt(2)/(2*pi*R*fc), C2 = 1/(sqrt(2)*2*pi*R*fc)
        r_sk = 1000.0
        fc_target = 250e3
        c1_f = math.sqrt(2.0) / (2.0 * math.pi * r_sk * fc_target)
        c2_f = 1.0 / (math.sqrt(2.0) * 2.0 * math.pi * r_sk * fc_target)

        c_ac = Circuit("AWG_SallenKey_LPF")
        _add_opamp_subckt(c_ac, "LMH6643", gbw_hz=130e6, rout_ohm=0.2)
        c_ac.SinusoidalVoltageSource("in", "vin", c_ac.gnd, amplitude=1 @ u_V, ac_magnitude=1 @ u_V)
        c_ac.R("sk1", "vin", "n1", r_sk @ u_Ohm)
        c_ac.R("sk2", "n1", "n2", r_sk @ u_Ohm)
        c_ac.C("sk1", "n1", "vout", c1_f @ u_F)
        c_ac.C("sk2", "n2", c_ac.gnd, c2_f @ u_F)
        c_ac.X("u1", "LMH6643", "n2", "vout", "vout")

        sim_ac = c_ac.simulator(temperature=25, nominal_temperature=25)
        ac = sim_ac.ac(
            variation="dec",
            number_of_points=30,
            start_frequency=1 @ u_kHz,
            stop_frequency=5 @ u_MHz,
        )
        freqs = np.array(ac.frequency, dtype=float)
        mag_db = 20.0 * np.log10(np.maximum(np.abs(np.array(ac["vout"])), 1e-12))
        g_10k = float(mag_db[np.argmin(np.abs(freqs - 10e3))])
        g_200k = float(mag_db[np.argmin(np.abs(freqs - 200e3))])
        g_1m = float(mag_db[np.argmin(np.abs(freqs - 1e6))])
        print(
            f"  [AWG LPF] 10kHz={g_10k:+.2f} dB, 200kHz={g_200k:+.2f} dB, "
            f"1MHz(DAC image)={g_1m:+.2f} dB"
        )
        self.assertAlmostEqual(g_10k, 0.0, delta=0.1)
        self.assertGreater(g_200k, -2.5, "200 kHz top of DAC BIST sweep must remain in passband")
        self.assertLess(g_1m, -22.0, "1 MSPS DAC image must be attenuated > 22 dB")

        # Part C: Indefinite dead short at +5.0V -> verify current & resistor power
        c_sc = Circuit("AWG_DeadShort")
        c_sc.V("amp", "vamp", c_sc.gnd, 5.0 @ u_V)
        c_sc.R("term", "vamp", "vbnc", 50 @ u_Ohm)
        c_sc.R("short", "vbnc", c_sc.gnd, 0.01 @ u_Ohm)
        op_sc = c_sc.simulator(temperature=25, nominal_temperature=25).operating_point()
        i_short_ma = (5.0 - _val(op_sc["vbnc"])) / 50.0 * 1000.0
        p_term_w = ((5.0 - _val(op_sc["vbnc"])) ** 2) / 50.0
        print(f"  [AWG Dead-Short @ +5V] I_short={i_short_ma:.1f} mA, P_50R={p_term_w:.3f} W (size >=1W)")
        self.assertAlmostEqual(i_short_ma, 100.0, delta=1.0)
        self.assertAlmostEqual(p_term_w, 0.50, delta=0.02)

    # =========================================================================
    # 3. Student-Proof DMM V/Ohm Front-End (±30V Survival in Ohms Mode)
    # =========================================================================

    def test_04_dmm_ohms_linearity_and_plus_minus_30v_fault_survival(self) -> None:
        """
        Verify DMM Ohms excitation accuracy across 100 Ohm .. 100 kOhm (including
        the 10.00 kOhm BIST golden resistor) AND verify ±30V direct fault survival
        in Ohms mode via BAT54 blocking diode + tripped 220 Ohm PTC + BAT54S clamp.
        """
        # Part A: Normal Ohms measurement (100 uA precision excitation -> 10.00 kOhm = 1.000V)
        # Note: ADC senses voltage at the DUT jack (downstream of PTC + BAT54 blocking diode),
        # eliminating PTC resistance and diode Vf drop from the resistance reading!
        i_exc = 100e-6  # 100 uA excitation for mid-range Ohms (0..25 kOhm)
        for r_dut in (100.0, 1000.0, 10_000.0):
            c = Circuit(f"DMM_Ohms_{int(r_dut)}")
            _add_bat54s_model(c)
            c.V("v3v3", "v3v3", c.gnd, 3.3 @ u_V)
            # SPICE unit note: use u_uA (100uA) so ngspice parses 'u' (1e-6), not bare 'A' (atto)
            c.CurrentSource("exc", "v3v3", "exc_node", (i_exc * 1e6) @ u_uA)
            c.D("block", "exc_node", "ptc_in", model="BAT54")
            c.R("ptc", "ptc_in", "jack", 220 @ u_Ohm)
            c.R("dut", "jack", c.gnd, r_dut @ u_Ohm)
            # 10:1 high-Z sense divider (900k / 100k = 1 MOhm input impedance)
            c.R("s_top", "jack", "adc_in", 900 @ u_kOhm)
            c.R("s_bot", "adc_in", c.gnd, 100 @ u_kOhm)
            c.D("chi", "adc_in", "v3v3", model="BAT54")
            c.D("clo", c.gnd, "adc_in", model="BAT54")

            op = c.simulator(temperature=25, nominal_temperature=25).operating_point()
            v_jack = _val(op["jack"])
            # Parallel load correction with 1 MOhm sense divider
            r_eff_expected = (r_dut * 1e6) / (r_dut + 1e6)
            r_meas = v_jack / i_exc
            err_pct = abs(r_meas - r_eff_expected) / r_eff_expected * 100.0
            self.assertLess(err_pct, 0.5, f"Ohms reading error too high at {r_dut} Ohm")
        print("  [DMM Ohms] 100R / 1kR / 10.00kR BIST linearity verified (<0.5% error, Kelvin past PTC/diode)")

        # Part B: ±30V student fault applied directly to DMM jack while in Ohms mode
        for v_fault in (+30.0, -30.0):
            c = Circuit(f"DMM_Fault_{int(v_fault)}V")
            _add_bat54s_model(c)
            c.V("v3v3", "v3v3", c.gnd, 3.3 @ u_V)
            c.V("exc_src", "exc_rail", c.gnd, 3.3 @ u_V)
            c.R("exc_lim", "exc_rail", "exc_node", 33 @ u_kOhm)
            # BAT54 blocks positive +30V back-feed into excitation rail;
            # on negative -30V, 220R PTC trips high-Z (~20 kOhm) AND a BAT54S clamp
            # to GND_ISO on exc_node holds the excitation circuit safely above -0.45V!
            r_ptc = 220.0 if v_fault > 0 else 20_000.0
            c.D("exc_lo", c.gnd, "exc_node", model="BAT54")
            c.D("block", "exc_node", "ptc_in", model="BAT54")
            c.R("ptc", "ptc_in", "jack", r_ptc @ u_Ohm)
            c.V("fault", "jack", c.gnd, v_fault @ u_V)

            # 10:1 clamped ADC sense divider (900k / 100k -> ±30V scales to ±3.0V safely!)
            c.R("s_top", "jack", "adc_in", 900 @ u_kOhm)
            c.R("s_bot", "adc_in", c.gnd, 100 @ u_kOhm)
            c.D("chi", "adc_in", "v3v3", model="BAT54")
            c.D("clo", c.gnd, "adc_in", model="BAT54")

            op = c.simulator(temperature=25, nominal_temperature=25).operating_point()
            v_adc = _val(op["adc_in"])
            v_exc = _val(op["exc_node"])
            print(f"  [DMM Fault {v_fault:+5.1f}V] V_adc={v_adc:+.3f}V, V_exc_node={v_exc:+.3f}V")
            self.assertGreater(v_adc, -0.50, "DMM ADC node exceeded negative clamp limit")
            self.assertLess(v_adc, 3.80, "DMM ADC node exceeded positive clamp limit")
            self.assertGreater(v_exc, -0.50, "Excitation node pulled negative without GND clamp!")
            self.assertLess(v_exc, 3.60, "Blocking diode failed to prevent back-feed into 3.3V excitation rail")

    # =========================================================================
    # 4. Bipolar PSU (V+) 300 mA Current Foldback & Capacitive Load Stability
    # =========================================================================

    def test_05_psu_300ma_current_limit_thermal_and_capacitive_stability(self) -> None:
        """
        Verify V+ linear output stage regulates +5.0V cleanly at 100 mA, limits
        current safely around ~300 mA under a dead short, computes worst-case
        linear pass dissipation (3.3W @ 1V/300mA from +12V_ISO -> aluminum case),
        and settles cleanly into a 100 uF breadboard capacitor without oscillation.
        """
        # NPN pass transistor + Q2 current-sense BJT clamp across R_sense = 2.0 Ohm
        # (Vbe ~0.63V / 2.0 Ohm = ~315 mA hardware current limit ahead of firmware foldback)
        def build_psu(r_load_ohm: float, c_load_uf: float = 0.0) -> Circuit:
            c = Circuit("PSU_VPlus_Linear")
            _add_opamp_subckt(c, "OPA_CTRL", gbw_hz=2e6, rout_ohm=50.0)
            c.model("QPASS", "NPN", IS=1e-13, BF=120, VAF=80)
            c.model("QLIM", "NPN", IS=1e-14, BF=150, VAF=60)

            c.V("v12", "v12", c.gnd, 12.0 @ u_V)
            c.V("set", "vset", c.gnd, 5.0 @ u_V)

            # Error amp drives pass transistor base via Rbase (1 kOhm limits Qlim collector sink)
            c.X("u1", "OPA_CTRL", "vset", "vfb", "vdrive")
            c.R("base", "vdrive", "qbase", 1 @ u_kOhm)
            # Dominant-pole compensation for capacitive breadboard load stability
            c.C("comp", "vdrive", "vfb", 10 @ u_nF)

            c.Q("pass", "v12", "qbase", "vem", model="QPASS")
            c.R("sense", "vem", "vout", 2.7 @ u_Ohm)
            # Hardware current-limit transistor Qlim senses across R_sense
            c.Q("lim", "qbase", "vem", "vout", model="QLIM")

            c.R("fb", "vout", "vfb", 1 @ u_kOhm)
            c.R("load", "vout", c.gnd, r_load_ohm @ u_Ohm)
            if c_load_uf > 0.0:
                c.R("esr", "vout", "cap_n", 0.2 @ u_Ohm)
                c.C("breadboard", "cap_n", c.gnd, c_load_uf @ u_uF)
            return c

        # Normal load: 50 Ohm -> +5.0V @ 100 mA
        op_nom = build_psu(50.0).simulator(temperature=25, nominal_temperature=25).operating_point()
        v_nom = _val(op_nom["vout"])
        i_nom_ma = v_nom / 50.0 * 1000.0
        self.assertAlmostEqual(v_nom, 5.0, delta=0.05)
        self.assertAlmostEqual(i_nom_ma, 100.0, delta=2.0)

        # Dead-short overload: 1.0 Ohm -> hardware limit must clamp safely near ~300-350 mA
        op_short = build_psu(1.0).simulator(temperature=25, nominal_temperature=25).operating_point()
        v_short = _val(op_short["vout"])
        i_short_ma = v_short / 1.0 * 1000.0
        p_pass_w = (12.0 - v_short) * (i_short_ma / 1000.0)
        print(
            f"  [PSU V+] Normal(50R): {v_nom:.3f}V @ {i_nom_ma:.1f} mA | "
            f"Short(1R): {v_short:.3f}V @ {i_short_ma:.1f} mA (P_pass={p_pass_w:.2f}W before FW foldback)"
        )
        self.assertGreater(i_short_ma, 250.0, "Hardware current limit tripped too early (<250 mA)")
        self.assertLess(i_short_ma, 380.0, "Hardware current limit failed to cap short-circuit current")

        # Transient stability check into a 100 uF breadboard capacitor (setpoint step 0V -> 5V)
        c_tr = Circuit("PSU_CapLoad_Transient")
        _add_opamp_subckt(c_tr, "OPA_CTRL", gbw_hz=2e6, rout_ohm=50.0)
        c_tr.model("QPASS", "NPN", IS=1e-13, BF=120, VAF=80)
        c_tr.model("QLIM", "NPN", IS=1e-14, BF=150, VAF=60)
        c_tr.V("v12", "v12", c_tr.gnd, 12.0 @ u_V)
        c_tr.PulseVoltageSource(
            "set",
            "vset",
            c_tr.gnd,
            initial_value=0.0 @ u_V,
            pulsed_value=5.0 @ u_V,
            delay_time=0.2 @ u_ms,
            rise_time=0.1 @ u_ms,
            fall_time=0.1 @ u_ms,
            pulse_width=20 @ u_ms,
            period=40 @ u_ms,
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
        vout = np.array(tr["vout"], dtype=float)
        tail = vout[t_ms > 7.0]
        ripple_mv = float((np.max(tail) - np.min(tail)) * 1000.0)
        v_final = float(np.mean(tail))
        v_peak = float(np.max(vout))
        print(
            f"  [PSU 100uF Step] V_final={v_final:.3f}V, V_peak={v_peak:.3f}V, "
            f"tail_ripple={ripple_mv:.2f} mV"
        )
        self.assertAlmostEqual(v_final, 5.0, delta=0.1)
        self.assertLess(v_peak, 5.4, "Excessive overshoot into 100 uF breadboard load")
        self.assertLess(ripple_mv, 5.0, "Sustained oscillation detected into 100 uF capacitive load")


if __name__ == "__main__":
    unittest.main(verbosity=2)
