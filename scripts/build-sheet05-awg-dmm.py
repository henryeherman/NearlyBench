#!/usr/bin/env python3
"""Capture Page 6 (05_awg_and_dmm.kicad_sch) for NearlyBench Rev1.

Sections on A3 Landscape:
  1. Dual Arbitrary Waveform Generator (AWG1/AWG2):
     AWG_DAC1/2 (PA4/PA5) -> 2-pole ~240 kHz LPF + 3.00x bipolar level shift (centered at V_MID 1.650V)
     -> U501 LMH6643MA (+-5.0V rails, within 10V rec / 12.8V abs max!) -> 50R >=1W (2512) -> J501/J502 BNC
  2. Low-Noise +-5.0V AWG Analog Rails (+5V_ANA via FB501, -5V_ANA via U502 L79L05 from -12V_ANA)
     & Bipolar-Safe AWG1/AWG2 Loopback Attenuators (47k/10k -> V_MID -> AWG1_LOOP/AWG2_LOOP)
  3. Student-Proof +-30V Bipolar DMM Front-End (J503/J504 4mm bananas, 2x 1.0M/100k -> V_MID divider,
     BAT54S ADC clamp, AO3401A VREF_2V5 Ohms excitation, BAV99 75V block+neg clamp, 220R PTC, Q502 CAL tap)
  4. 3-Decade Golden DMM Calibration Resistors (100R, 10.00k, 100k 0.1% 25ppm -> U403 8:1 Cal Mux)
"""

from __future__ import annotations

import sys
import uuid
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from kicad_sch_lib import SheetBuilder, snap

ROOT = Path(__file__).resolve().parents[1]
PROJ_DIR = ROOT / "hardware" / "kicad" / "nearlybench_rev1"

FP_R0402 = "Resistor_SMD:R_0402_1005Metric"
FP_R0603 = "Resistor_SMD:R_0603_1608Metric"
FP_R2512 = "Resistor_SMD:R_2512_6332Metric"
FP_C0402 = "Capacitor_SMD:C_0402_1005Metric"
FP_C0603 = "Capacitor_SMD:C_0603_1608Metric"
FP_FB0603 = "Inductor_SMD:L_0603_1608Metric"
FP_SOT23 = "Package_TO_SOT_SMD:SOT-23"
FP_SOT89 = "Package_TO_SOT_SMD:SOT-89-3"
FP_BNC = "Connector_Coaxial:BNC_Amphenol_B6252HB-NPP3G-50_Horizontal"
FP_BANANA = "Connector:Banana_Jack_1Pin"


def uid(key: str) -> str:
    return str(uuid.uuid5(uuid.NAMESPACE_URL, f"https://nearlybench.org/rev1/{key}"))


def build_sheet05() -> None:
    sb = SheetBuilder(
        slug="05_awg_and_dmm",
        title="05 - Dual AWG (LMH6643 +-5V) & Student-Proof +-30V DMM",
        page_num=6,
        root_uuid=uid("root"),
        sheet_box_uuid=uid("sheet_box:05_awg_and_dmm"),
        comment1="AWG1/2: 2-pole LPF + 3.00x (+-4.95V) -> 50R 1W | DMM: +-30V BAV99/PTC + 3-Dec Cal",
        comment2="Page 6 of 9 — LMH6643 strictly +-5V (10V rec, 12.8V max); SPICE-verified",
    )

    # =========================================================================
    # SECTION 1: Dual AWG (AWG1 & AWG2 -> U501 LMH6643MA -> 50R 1W -> BNCs)
    # =========================================================================
    sb.section_box(17.78, 17.78, 264.16, 162.56, "1. DUAL AWG: 2-POLE 240 kHz LPF, +-4.95V LEVEL SHIFT (LMH6643MA) & 50R 1W OUTPUTS")
    sb.note("Transfer: V_amp = 3.00 * (V_DAC - 1.650V) -> +-4.95V Hi-Z (+-2.4V into 50R). 2-pole Bessel-like LPF (~240kHz, -24dB @ 1MHz).", 20.32, 24.5, size=1.08)

    def add_awg_channel(
        y_base: float,
        dac_net: str,
        inp_net: str,
        inn_net: str,
        amp_net: str,
        bnc_net: str,
        j_ref: str,
        j_val: str,
        refs: dict[str, str],
    ) -> None:
        # Input RC Pole 1: DAC -> R_a (2.0k 0.1%) -> C_a (220pF C0G to GND) -> R_b (8.06k 0.1%) -> +IN
        # Plus R_g (30.0k 0.1%) || C_g (15pF C0G) from +IN to GND
        y_p = y_base
        ra = sb.place("Device:R", refs["ra"], "2.0k 0.1%", 45.72, y_p, rot=90,
                      fp=FP_R0402, lcsc="C25871", ref_offset=(0.0, -2.6), val_offset=(0.0, 2.6))
        sb.glabel(dac_net, ra.pin("1"), angle=180, dx=-5.08)

        n1_x = 58.42
        sb.wire(ra.pin("2"), (n1_x, y_p))
        ca = sb.place("Device:C", refs["ca"], "220pF C0G", n1_x, snap(y_p + 10.16),
                      fp=FP_C0402, lcsc="C1555", ref_offset=(8.0, -1.2), val_offset=(8.0, 1.2))
        sb.wire((n1_x, y_p), ca.pin("1"))
        sb.junction((n1_x, y_p))
        sb.gnd(ca.pin("2"), dy=2.54)

        rb = sb.place("Device:R", refs["rb"], "8.06k 0.1%", 73.66, y_p, rot=90,
                      fp=FP_R0402, lcsc="C25949", ref_offset=(0.0, -2.6), val_offset=(0.0, 2.6))
        sb.wire((n1_x, y_p), rb.pin("1"))

        inp_x = 88.90
        sb.wire(rb.pin("2"), (116.84, y_p))
        sb.glabel(inp_net, (116.84, y_p), angle=0)

        rg = sb.place("Device:R", refs["rg"], "30.0k 0.1%", inp_x, snap(y_p + 10.16),
                      fp=FP_R0402, lcsc="C25774", ref_offset=(-7.5, -1.2), val_offset=(-7.5, 1.2))
        sb.wire((inp_x, y_p), rg.pin("1"))
        sb.junction((inp_x, y_p))
        sb.gnd(rg.pin("2"), dy=2.54)

        cg = sb.place("Device:C", refs["cg"], "15pF C0G", snap(inp_x + 12.70), snap(y_p + 10.16),
                      fp=FP_C0402, lcsc="C1548", ref_offset=(7.5, -1.2), val_offset=(7.5, 1.2))
        sb.wire((cg.x, y_p), cg.pin("1"))
        sb.junction((cg.x, y_p))
        sb.gnd(cg.pin("2"), dy=2.54)

        # Inverting feedback network: V_MID -> R_ref (10.0k 0.1%) -> -IN -> [R_f (30.0k 0.1%) || C_f (15pF C0G)] -> AMP_OUT
        y_n = snap(y_base + 27.94)
        rref = sb.place("Device:R", refs["rref"], "10.0k 0.1%", 45.72, y_n, rot=90,
                        fp=FP_R0402, lcsc="C25744", ref_offset=(0.0, -2.6), val_offset=(0.0, 2.6))
        sb.glabel("V_MID", rref.pin("1"), angle=180, dx=-5.08)

        inn_x = 60.96
        sb.wire(rref.pin("2"), (inn_x, y_n))
        sb.wire((inn_x, y_n), (inn_x, snap(y_n + 5.08)))
        sb.glabel(inn_net, (inn_x, snap(y_n + 5.08)), angle=180, dx=-5.08)
        sb.junction((inn_x, y_n))

        rf = sb.place("Device:R", refs["rf"], "30.0k 0.1%", 78.74, y_n, rot=90,
                      fp=FP_R0402, lcsc="C25774", ref_offset=(0.0, -2.6), val_offset=(0.0, 2.6))
        sb.wire((inn_x, y_n), rf.pin("1"))

        amp_x = 96.52
        sb.wire(rf.pin("2"), (amp_x, y_n))
        sb.glabel(amp_net, (amp_x, y_n), angle=0, dx=5.08)

        cf = sb.place("Device:C", refs["cf"], "15pF C0G", 78.74, snap(y_n + 10.16), rot=90,
                      fp=FP_C0402, lcsc="C1548", ref_offset=(0.0, -3.0), val_offset=(0.0, 3.0))
        sb.wire_path([(inn_x, y_n), (inn_x, snap(y_n + 10.16)), cf.pin("1")])
        sb.wire_path([cf.pin("2"), (amp_x, snap(y_n + 10.16)), (amp_x, y_n)])
        sb.junction((amp_x, y_n))

        # 50R >=1W (2512) student-fault-tolerant output termination -> BNC jack
        # Placed cleanly on right half of Section 1
        y_out = snap(y_base + 5.08)
        r50 = sb.place("Device:R", refs["r50"], "50R 1W 2512", 205.74, y_out, rot=90,
                       fp=FP_R2512, lcsc="C25457", ref_offset=(0.0, -2.8), val_offset=(0.0, 2.8))
        sb.glabel(amp_net, r50.pin("1"), angle=180, dx=-5.08)

        tap_x = 223.52
        sb.wire(r50.pin("2"), (tap_x, y_out))
        sb.wire((tap_x, y_out), (tap_x, snap(y_out - 7.62)))
        sb.glabel(bnc_net, (tap_x, snap(y_out - 7.62)), angle=180, dx=-5.08)
        sb.junction((tap_x, y_out))

        # BNC connector: pin 1 (In) at LEFT (-5.08, 0), pin 2 (Ext) at BOTTOM (0, +5.08)
        bnc = sb.place("Connector:Conn_Coaxial", j_ref, j_val, 241.30, y_out,
                       fp=FP_BNC, ref_offset=(0.0, -5.5), val_offset=(0.0, -8.2))
        sb.wire((tap_x, y_out), bnc.pin("1"))
        sb.gnd(bnc.pin("2"), dy=2.54)

    add_awg_channel(
        40.64, "AWG_DAC1", "AWG1_INP", "AWG1_INN", "AWG1_AMP", "AWG1_BNC",
        "J501", "AWG1_BNC",
        {"ra": "R501", "ca": "C501", "rb": "R502", "rg": "R503", "cg": "C502",
         "rref": "R504", "rf": "R505", "cf": "C503", "r50": "R511"},
    )
    add_awg_channel(
        104.14, "AWG_DAC2", "AWG2_INP", "AWG2_INN", "AWG2_AMP", "AWG2_BNC",
        "J502", "AWG2_BNC",
        {"ra": "R506", "ca": "C504", "rb": "R507", "rg": "R508", "cg": "C505",
         "rref": "R509", "rf": "R510", "cf": "C506", "r50": "R512"},
    )

    # U501 LMH6643MA Dual 130MHz +-75mA Line Driver (x=154.94, y=83.82)
    # Left: 1=OUTA, 2=-INA, 3=+INA, 4=V- | Right: 8=V+, 7=OUTB, 6=-INB, 5=+INB
    u501 = sb.place("nearlybench_lcsc:LMH6643MAX_NOPB", "U501", "LMH6643MA",
                    154.94, 83.82, lcsc="C44880",
                    ref_offset=(0.0, -9.0), val_offset=(0.0, 9.0))
    sb.glabel("AWG1_AMP", u501.pin("1"), angle=180, dx=-7.62)
    sb.glabel("AWG1_INN", u501.pin("2"), angle=180, dx=-7.62)
    sb.glabel("AWG1_INP", u501.pin("3"), angle=180, dx=-7.62)
    sb.glabel("-5V_ANA", u501.pin("4"), angle=180, dx=-7.62)

    sb.glabel("+5V_ANA", u501.pin("8"), angle=0, dx=7.62)
    sb.glabel("AWG2_AMP", u501.pin("7"), angle=0, dx=7.62)
    sb.glabel("AWG2_INN", u501.pin("6"), angle=0, dx=7.62)
    sb.glabel("AWG2_INP", u501.pin("5"), angle=0, dx=7.62)

    # Local +-5V_ANA decoupling for U501 cleanly at right-center of Section 1
    c515 = sb.place("Device:C", "C515", "100nF", 215.90, 81.28, fp=FP_C0402, lcsc="C1525",
                    ref_offset=(6.5, -1.2), val_offset=(6.5, 1.2))
    sb.glabel("+5V_ANA", c515.pin("1"), angle=180, dx=-5.08)
    sb.gnd(c515.pin("2"), dy=2.54)

    c516 = sb.place("Device:C", "C516", "100nF", 246.38, 81.28, fp=FP_C0402, lcsc="C1525",
                    ref_offset=(6.5, -1.2), val_offset=(6.5, 1.2))
    sb.glabel("-5V_ANA", c516.pin("1"), angle=180, dx=-5.08)
    sb.gnd(c516.pin("2"), dy=2.54)

    # =========================================================================
    # SECTION 2: Low-Noise +-5.0V AWG Rails & Bipolar-Safe Loopback Taps
    # =========================================================================
    sb.section_box(269.24, 17.78, 401.32, 162.56, "2. +-5.0V AWG RAILS (LMH6643 SAFE) & BIST LOOPBACK TAPS")
    sb.note("LMH6643 abs max = 12.8V total (10V rec) -> MUST run on +-5V, NEVER +-12V!", 271.78, 24.5, size=1.06, bold=True)

    # +5V_ANA via BLM18PG121SN1 ferrite bead from 5V_DIG
    fb501 = sb.place("Device:FerriteBead", "FB501", "BLM18PG121SN1", 312.42, 40.64, rot=90,
                     fp=FP_FB0603, lcsc="C1002", ref_offset=(0.0, -3.0), val_offset=(0.0, 3.0))
    sb.glabel("5V_DIG", fb501.pin("1"), angle=180, dx=-7.62)
    sb.wire(fb501.pin("2"), (368.30, 40.64))
    sb.glabel("+5V_ANA", (368.30, 40.64), angle=0)
    sb.pwr_flag((335.28, 40.64), dy=-5.08)
    sb.junction((335.28, 40.64))
    c510 = sb.place("Device:C", "C510", "10uF", 342.90, 50.80, fp=FP_C0603, lcsc="C19702",
                    ref_offset=(6.0, -1.2), val_offset=(6.0, 1.2))
    sb.wire((c510.x, 40.64), c510.pin("1"))
    sb.junction((c510.x, 40.64))
    sb.gnd(c510.pin("2"), dy=2.54)
    c511 = sb.place("Device:C", "C511", "100nF", 358.14, 50.80, fp=FP_C0402, lcsc="C1525",
                    ref_offset=(6.5, -1.2), val_offset=(6.5, 1.2))
    sb.wire((c511.x, 40.64), c511.pin("1"))
    sb.junction((c511.x, 40.64))
    sb.gnd(c511.pin("2"), dy=2.54)

    # -5V_ANA linear post-regulator (U502 L79L05_SOT89, C75498, $0.05) from -12V_ANA
    # Pins: 2=VI (-7.62, 0), 1=GND (0, -7.62 sheet), 3=VO (+7.62, 0)
    u502 = sb.place("Regulator_Linear:L79L05_SOT89", "U502", "L79L05 (-5V)",
                    327.66, 83.82, fp=FP_SOT89, lcsc="C75498",
                    ref_offset=(0.0, 7.0), val_offset=(0.0, 10.0))
    sb.wire(u502.pin("2"), (294.64, 83.82))
    sb.glabel("-12V_ANA", (294.64, 83.82), angle=180)
    c512 = sb.place("Device:C", "C512", "10uF 25V", 307.34, 93.98, fp=FP_C0603, lcsc="C96446",
                    ref_offset=(-8.5, -1.2), val_offset=(-8.5, 1.2))
    sb.wire((c512.x, 83.82), c512.pin("1"))
    sb.junction((c512.x, 83.82))
    sb.gnd(c512.pin("2"), dy=2.54)

    # Pin 1 (GND) exits TOP -> route up-right and drop to GND flag cleanly
    p502_g = u502.pin("1")
    sb.wire_path([p502_g, (p502_g[0], snap(p502_g[1] - 2.54)), (snap(p502_g[0] + 10.16), snap(p502_g[1] - 2.54))])
    sb.gnd((snap(p502_g[0] + 10.16), snap(p502_g[1] - 2.54)), dy=2.54)

    sb.wire(u502.pin("3"), (368.30, 83.82))
    sb.glabel("-5V_ANA", (368.30, 83.82), angle=0)
    c513 = sb.place("Device:C", "C513", "10uF", 345.44, 93.98, fp=FP_C0603, lcsc="C19702",
                    ref_offset=(6.0, -1.2), val_offset=(6.0, 1.2))
    sb.wire((c513.x, 83.82), c513.pin("1"))
    sb.junction((c513.x, 83.82))
    sb.gnd(c513.pin("2"), dy=2.54)
    c514 = sb.place("Device:C", "C514", "100nF", 360.68, 93.98, fp=FP_C0402, lcsc="C1525",
                    ref_offset=(6.5, -1.2), val_offset=(6.5, 1.2))
    sb.wire((c514.x, 83.82), c514.pin("1"))
    sb.junction((c514.x, 83.82))
    sb.gnd(c514.pin("2"), dy=2.54)

    # Bipolar-Safe AWG1/AWG2 Loopback Attenuators (47k / 10k -> V_MID)
    # Maps +-4.95V BNC swing -> +0.49V..+2.23V (100% safe for 3.3V 74HC4051 U402/U403!)
    sb.note("Bipolar-Safe Loopback Taps (+-5V -> +0.48V..+2.24V for 3.3V 74HC4051):", 271.78, 114.30, size=1.06, bold=True)
    for ly, src_n, dst_n, rs_ref, rm_ref in [
        (124.46, "AWG1_BNC", "AWG1_LOOP", "R513", "R514"),
        (144.78, "AWG2_BNC", "AWG2_LOOP", "R515", "R516"),
    ]:
        rs = sb.place("Device:R", rs_ref, "47k 0.1%", 314.96, ly, rot=90,
                      fp=FP_R0402, lcsc="C25792", ref_offset=(0.0, -2.6), val_offset=(0.0, 2.6))
        sb.glabel(src_n, rs.pin("1"), angle=180, dx=-5.08)
        sb.wire(rs.pin("2"), (353.06, ly))
        sb.glabel(dst_n, (353.06, ly), angle=0)
        rm = sb.place("Device:R", rm_ref, "10.0k 0.1%", 337.82, snap(ly + 7.62),
                      fp=FP_R0402, lcsc="C25744", ref_offset=(-7.5, -1.2), val_offset=(-7.5, 1.2))
        sb.wire((rm.x, ly), rm.pin("1"))
        sb.junction((rm.x, ly))
        sb.glabel("V_MID", rm.pin("2"), angle=0, dx=5.08)

    # =========================================================================
    # SECTION 3: Student-Proof +-30V Bipolar DMM Front-End
    # =========================================================================
    sb.section_box(17.78, 167.64, 264.16, 281.94, "3. STUDENT-PROOF +-30V BIPOLAR DMM FRONT-END (2.1M DIVIDER, BAV99 & 220R PTC)")
    sb.note("Volts mode: 2x 1.0M / 100k -> V_MID maps +-30V -> +0.143V..+3.000V. Ohms mode: VREF_2V5 (2.500V) via 10k, BAV99 75V & 220R PTC.", 20.32, 174.5, size=1.06)

    # Front-panel 4mm Shrouded Banana Jacks: J503 (DMM_IN) & J504 (DMM_COM)
    # Conn_01x01_Socket: pin 1 at (-5.08, 0) -> mirror="y" puts pin 1 at (+5.08, 0) RIGHT!
    j503 = sb.place("Connector:Conn_01x01_Socket", "J503", "DMM_IN (4mm)", 33.02, 195.58,
                    mirror="y", fp=FP_BANANA, ref_offset=(0.0, -4.5), val_offset=(0.0, 5.0))
    j504 = sb.place("Connector:Conn_01x01_Socket", "J504", "DMM_COM (4mm)", 33.02, 223.52,
                    mirror="y", fp=FP_BANANA, ref_offset=(0.0, -4.5), val_offset=(0.0, 5.0))
    sb.wire(j504.pin("1"), (43.18, 223.52))
    sb.gnd((43.18, 223.52), dy=2.54)

    # 3A: +-30V Bipolar Voltage Sense Divider (2x 1.0M 0.1% 0603 in series -> 100k 0.1% to V_MID)
    y_dmm = 195.58
    dmm_in_x = 50.80
    sb.wire(j503.pin("1"), (dmm_in_x, y_dmm))

    r520 = sb.place("Device:R", "R520", "1.0M 0.1%", 68.58, y_dmm, rot=90,
                    fp=FP_R0603, lcsc="C22935", ref_offset=(0.0, -2.8), val_offset=(0.0, 2.8))
    sb.wire((dmm_in_x, y_dmm), r520.pin("1"))
    r521 = sb.place("Device:R", "R521", "1.0M 0.1%", 91.44, y_dmm, rot=90,
                    fp=FP_R0603, lcsc="C22935", ref_offset=(0.0, -2.8), val_offset=(0.0, 2.8))
    sb.wire(r520.pin("2"), r521.pin("1"))

    dmm_div_x = 114.30
    sb.wire(r521.pin("2"), (dmm_div_x, y_dmm))
    r522 = sb.place("Device:R", "R522", "100k 0.1%", dmm_div_x, snap(y_dmm + 10.16),
                    fp=FP_R0603, lcsc="C25803", ref_offset=(-7.5, -1.2), val_offset=(-7.5, 1.2))
    sb.wire((dmm_div_x, y_dmm), r522.pin("1"))
    sb.junction((dmm_div_x, y_dmm))
    sb.glabel("V_MID", r522.pin("2"), angle=180, dx=-5.08)

    # 1k surge + BAT54S clamp (3V3_ANA / GND) + 100nF filter -> DMM_ADC (PA3)
    r523 = sb.place("Device:R", "R523", "1k", 134.62, y_dmm, rot=90,
                    fp=FP_R0402, lcsc="C11702", ref_offset=(0.0, -2.6), val_offset=(0.0, 2.6))
    sb.wire((dmm_div_x, y_dmm), r523.pin("1"))

    cl_x = 152.40
    sb.wire(r523.pin("2"), (226.06, y_dmm))
    sb.glabel("DMM_ADC", (226.06, y_dmm), angle=0)

    d501 = sb.place("Diode:BAT54S", "D501", "BAT54S", snap(cl_x + 5.08), y_dmm,
                    rot=90, mirror="y", fp=FP_SOT23, lcsc="C7420333",
                    ref_offset=(6.5, -3.5), val_offset=(6.5, -1.0))
    sb.wire((cl_x, y_dmm), d501.pin("3"))
    sb.junction((cl_x, y_dmm))
    sb.glabel("3V3_ANA", d501.pin("2"), angle=0, dx=5.08)
    sb.gnd(d501.pin("1"), dy=2.54)

    c520 = sb.place("Device:C", "C520", "100nF", 198.12, snap(y_dmm + 10.16),
                    fp=FP_C0402, lcsc="C1525", ref_offset=(6.5, -1.2), val_offset=(6.5, 1.2))
    sb.wire((c520.x, y_dmm), c520.pin("1"))
    sb.junction((c520.x, y_dmm))
    sb.gnd(c520.pin("2"), dy=2.54)

    # 3B: Student-Proof Ohms Excitation Path (bottom half of Section 3)
    # VREF_2V5 -> Q501 (AO3401A, gate=DMM_OHM_EN_N + 100k PU to 3V3_ANA) -> R525 (10.00k 0.1%)
    # -> DMM_EXC_NODE -> D502 (BAV99: 1=A->GND, 3=COM=EXC, 2=K->PTC) -> F501 (220R PTC) -> DMM_IN!
    # Plus Q502 (2N7002, gate=DMM_CAL_EN) taps DMM_EXC_NODE -> CAL_BUS (isolated during +-30V & Scope BIST!)
    y_exc = 248.92
    # AO3401A with rot=90, mirror="y": S at LEFT (cx-5.08, cy-2.54), D at RIGHT (cx+5.08, cy-2.54), G at BOTTOM (cx, cy+5.08)
    q501 = sb.place("Transistor_FET:AO3401A", "Q501", "AO3401A", 78.74, snap(y_exc + 2.54),
                    rot=90, mirror="y", fp=FP_SOT23, lcsc="C15127",
                    ref_offset=(0.0, -7.8), val_offset=(0.0, -10.5))
    sb.glabel("VREF_2V5", q501.pin("2"), angle=180, dx=-7.62)

    # Gate of Q501 (DMM_OHM_EN_N, active LOW; 100k PU to 3V3_ANA guarantees OFF at reset)
    p501_g = q501.pin("1")
    sb.wire(p501_g, (p501_g[0], snap(p501_g[1] + 5.08)))
    sb.wire((p501_g[0], snap(p501_g[1] + 5.08)), (60.96, snap(p501_g[1] + 5.08)))
    sb.glabel("DMM_OHM_EN_N", (60.96, snap(p501_g[1] + 5.08)), angle=180)
    r524 = sb.place("Device:R", "R524", "100k", 93.98, snap(p501_g[1] + 5.08), rot=90,
                    fp=FP_R0402, lcsc="C25741", ref_offset=(0.0, -2.6), val_offset=(0.0, 2.6))
    sb.wire((p501_g[0], snap(p501_g[1] + 5.08)), r524.pin("1"))
    sb.junction((p501_g[0], snap(p501_g[1] + 5.08)))
    sb.glabel("3V3_ANA", r524.pin("2"), angle=0, dx=2.54)

    # Precision 10.00k 0.1% Ohms excitation resistor
    r525 = sb.place("Device:R", "R525", "10.00k 0.1%", 109.22, y_exc, rot=90,
                    fp=FP_R0402, lcsc="C25744", ref_offset=(0.0, -2.8), val_offset=(0.0, 2.8))
    sb.wire(q501.pin("3"), r525.pin("1"))

    exc_x = 132.08
    sb.wire(r525.pin("2"), (exc_x, y_exc))

    # D502 BAV99 (75V dual series diode):
    # Pin 1 (A1, left) -> GND (negative -30V clamp!)
    # Pin 3 (COM, bottom) -> DMM_EXC_NODE
    # Pin 2 (K2, right) -> DMM_PTC_IN (+30V blocking diode!)
    d502 = sb.place("Diode:BAV99", "D502", "BAV99 (100V)", 147.32, 236.22,
                    fp=FP_SOT23, lcsc="C7023149", ref_offset=(0.0, -4.5), val_offset=(0.0, -7.2))
    sb.wire(d502.pin("1"), (snap(d502.pin("1")[0] - 5.08), d502.pin("1")[1]))
    sb.gnd((snap(d502.pin("1")[0] - 5.08), d502.pin("1")[1]), dy=2.54)
    sb.wire_path([(exc_x, y_exc), (d502.pin("3")[0], y_exc), d502.pin("3")])
    sb.junction((exc_x, y_exc))

    # F501 220R 0603 Resettable PTC Polyfuse -> routes cleanly back to J503 (DMM_IN)!
    f501 = sb.place("Device:Polyfuse", "F501", "220R PTC 0603", 177.80, 236.22, rot=90,
                    fp=FP_R0603, lcsc="C268001", ref_offset=(0.0, -3.2), val_offset=(0.0, 3.2))
    sb.wire(d502.pin("2"), f501.pin("1"))
    # Connect F501 output to DMM_IN via clean bus underneath voltage divider
    sb.wire_path([f501.pin("2"), (193.04, 236.22), (193.04, 223.52), (50.80, 223.52), (dmm_in_x, y_dmm)])
    sb.junction((dmm_in_x, y_dmm))

    # Q502 2N7002 Zero-Wire Cal Switch (connects DMM_EXC_NODE -> CAL_BUS ONLY when DMM_CAL_EN = HIGH!)
    # 2N7002 rot=90: D at LEFT (cx-5.08, cy-2.54), S at RIGHT (cx+5.08, cy-2.54), G at BOTTOM (cx, cy+5.08)
    q502 = sb.place("Transistor_FET:2N7002", "Q502", "2N7002", 185.42, snap(261.62 + 2.54), rot=90,
                    fp=FP_SOT23, lcsc="C8545", ref_offset=(0.0, -7.8), val_offset=(0.0, -10.5))
    sb.wire_path([(exc_x, y_exc), (exc_x, 261.62), q502.pin("3")])
    sb.glabel("CAL_BUS", q502.pin("2"), angle=0, dx=10.16)

    p502_gate = q502.pin("1")
    sb.wire(p502_gate, (p502_gate[0], snap(p502_gate[1] + 5.08)))
    sb.wire((p502_gate[0], snap(p502_gate[1] + 5.08)), (165.10, snap(p502_gate[1] + 5.08)))
    sb.glabel("DMM_CAL_EN", (165.10, snap(p502_gate[1] + 5.08)), angle=180)
    r526 = sb.place("Device:R", "R526", "100k", 203.20, snap(p502_gate[1] + 5.08), rot=90,
                    fp=FP_R0402, lcsc="C25741", ref_offset=(0.0, -2.6), val_offset=(0.0, 2.6))
    sb.wire((p502_gate[0], snap(p502_gate[1] + 5.08)), r526.pin("1"))
    sb.junction((p502_gate[0], snap(p502_gate[1] + 5.08)))
    sb.wire(r526.pin("2"), (213.36, snap(p502_gate[1] + 5.08)))
    sb.gnd((213.36, snap(p502_gate[1] + 5.08)), dy=2.54)

    # =========================================================================
    # SECTION 4: 3-Decade Golden DMM Calibration Resistors (0.1% 25ppm)
    # =========================================================================
    sb.section_box(269.24, 167.64, 401.32, 243.84, "4. 3-DECADE GOLDEN DMM CAL RESISTORS (0.1% 25ppm)")
    sb.note("Switched onto CAL_BUS via U403 (Page 5) for zero-wire 3-decade Ohm cal:", 271.78, 174.5, size=1.06)

    for rx, net_n, r_ref, r_val, lcsc_c, desc in [
        (294.64, "CAL_R_100R", "R530", "100R 0.1%", "C22775", "PTC/Mux Ron"),
        (335.28, "CAL_R_10K",  "R531", "10.00k 0.1%", "C25744", "Mid-range slope"),
        (375.92, "CAL_R_100K", "R532", "100k 0.1%", "C25803", "Leakage check"),
    ]:
        rr = sb.place("Device:R", r_ref, r_val, rx, 203.20,
                      fp=FP_R0603, lcsc=lcsc_c, ref_offset=(9.5, -1.2), val_offset=(9.5, 1.2))
        sb.wire(rr.pin("1"), (rx, 190.50))
        sb.glabel(net_n, (rx, 190.50), angle=90)
        sb.gnd(rr.pin("2"), dy=5.08)
        sb.note(desc, snap(rx - 10.16), 226.06, size=1.05)

    sb.note("Zero-wire DMM Cal: DMM_OHM_EN_N=0, DMM_CAL_EN=1 -> U402 reads CAL_BUS directly!", 271.78, 236.22, size=1.04)

    out_path = PROJ_DIR / "05_awg_and_dmm.kicad_sch"
    sb.write(out_path)
    print(f"Wrote Page 6 (05_awg_and_dmm): {out_path}")


if __name__ == "__main__":
    build_sheet05()
