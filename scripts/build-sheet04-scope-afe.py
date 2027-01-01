#!/usr/bin/env python3
"""Capture Page 5 (04_scope_afe_and_bist_mux.kicad_sch) for NearlyBench Rev1.

Sections on A3 Landscape:
  1. Dual Scope Input AFE (J401 CH1_BNC, J402 CH2_BNC -> 900k||15pF / 100k||120pF
     compensated 1MOhm +-15V dividers -> 1k surge + BAT54S clamps -> U401 OPA2350UA
     high-Z unity buffers -> ADC1/ADC2 charge-bucket RC + CH1_BUF/CH2_BUF Rev2 taps)
  2. Post-Buffer Scope / HSADC0 (20 MSPS) Coupling & Source Mux (U402 74HC4051D)
     — strictly on low-Z output side of OPA2350 (verified flat 10Hz-10MHz in PySpice!)
  3. Precision 2.500V Reference (U404 REF3025AIDBZR), Buffered 1.65V V_MID Rail Splitter
     (U405 LMV321 dual-feedback cap-load driver, <1mOhm DC / <0.2Ohm HF) & PA8 Step Tap
  4. 8:1 Zero-Wire BIST & Self-Calibration Mux (U403 74HC4051D)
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
FP_C0402 = "Capacitor_SMD:C_0402_1005Metric"
FP_C0603 = "Capacitor_SMD:C_0603_1608Metric"
FP_SOT23 = "Package_TO_SOT_SMD:SOT-23"
FP_SOT23_5 = "Package_TO_SOT_SMD:SOT-23-5"
FP_BNC = "Connector_Coaxial:BNC_Amphenol_B6252HB-NPP3G-50_Horizontal"


def uid(key: str) -> str:
    return str(uuid.uuid5(uuid.NAMESPACE_URL, f"https://nearlybench.org/rev1/{key}"))


def build_sheet04() -> None:
    sb = SheetBuilder(
        slug="04_scope_afe_and_bist_mux",
        title="04 - Dual Scope AFE (OPA2350), REF3025 & 8:1 BIST/Cal Mux",
        page_num=5,
        root_uuid=uid("root"),
        sheet_box_uuid=uid("sheet_box:04_scope_afe_and_bist_mux"),
        comment1="1M||15pF +-15V AFE -> OPA2350 -> Post-Buf 74HC4051 | REF3025 + LMV321 V_MID",
        comment2="Page 5 of 9 — SPICE-verified -20dB (10Hz-10MHz); SI-01 3V3_ANA domain",
    )

    # =========================================================================
    # SECTION 1: Dual Scope AFE (CH1 & CH2 BNC -> Compensated 10:1 Divider -> BAT54S -> OPA2350)
    # =========================================================================
    sb.section_box(17.78, 17.78, 226.06, 177.80, "1. DUAL SCOPE AFE: +-15V 1M||15pF DIVIDERS, BAT54S CLAMPS & OPA2350UA BUFFERS")
    sb.note("SPICE-verified: 900k||15pF (upper) + 100k||120pF+15pF_clamp (lower) -> -20.00 dB flat to 10 MHz.", 20.32, 24.5, size=1.12)
    sb.note("Centered at buffered V_MID (1.650V) so +-15V maps into 0.15V..3.15V with zero CH1<->CH2 DC crosstalk.", 20.32, 29.0, size=1.12)

    def add_scope_front_end(
        y_sig: float, j_ref: str, j_val: str,
        rt_ref: str, ct_ref: str, rb_ref: str, cb_ref: str,
        rs_ref: str, d_ref: str, out_net: str,
    ) -> None:
        # BNC connector mirror="y": pin 1 (In) at RIGHT (+5.08, 0), pin 2 (Ext) at BOTTOM (0, +5.08)
        bnc = sb.place("Connector:Conn_Coaxial", j_ref, j_val, 30.48, y_sig,
                       mirror="y", fp=FP_BNC, ref_offset=(0.0, -5.5), val_offset=(0.0, -8.2))
        sb.gnd(bnc.pin("2"), dy=2.54)

        # Upper compensated leg: R_top (900k 0.1%) || C_top (15pF C0G)
        in_x = 45.72
        div_x = 76.20
        sb.wire(bnc.pin("1"), (in_x, y_sig))
        rt = sb.place("Device:R", rt_ref, "900k 0.1%", 60.96, y_sig, rot=90,
                      fp=FP_R0603, lcsc="C23261", ref_offset=(0.0, -2.8), val_offset=(0.0, 2.8))
        sb.wire((in_x, y_sig), rt.pin("1"))
        sb.wire(rt.pin("2"), (div_x, y_sig))

        ct = sb.place("Device:C", ct_ref, "15pF C0G", 60.96, snap(y_sig - 10.16), rot=90,
                      fp=FP_C0402, lcsc="C1548", ref_offset=(0.0, -3.2), val_offset=(0.0, 3.2))
        sb.wire_path([(in_x, y_sig), (in_x, snap(y_sig - 10.16)), ct.pin("1")])
        sb.junction((in_x, y_sig))
        sb.wire_path([ct.pin("2"), (div_x, snap(y_sig - 10.16)), (div_x, y_sig)])
        sb.junction((div_x, y_sig))

        # Lower compensated leg: R_bot (100k 0.1%) || C_bot (120pF C0G) -> V_MID (1.65V)
        rb = sb.place("Device:R", rb_ref, "100k 0.1%", div_x, snap(y_sig + 12.70),
                      fp=FP_R0603, lcsc="C25803", ref_offset=(-7.5, -1.2), val_offset=(-7.5, 1.2))
        sb.wire((div_x, y_sig), rb.pin("1"))
        cb = sb.place("Device:C", cb_ref, "120pF C0G", snap(div_x + 12.70), snap(y_sig + 12.70),
                      fp=FP_C0402, lcsc="C1547", ref_offset=(8.5, -1.2), val_offset=(8.5, 1.2))
        sb.wire_path([(div_x, y_sig), (cb.x, y_sig), cb.pin("1")])
        sb.junction((cb.x, y_sig))
        bot_y = snap(y_sig + 20.32)
        sb.wire_path([rb.pin("2"), (div_x, bot_y), (cb.x, bot_y), cb.pin("2")])
        sb.junction((div_x, bot_y))
        sb.glabel("V_MID", (div_x, bot_y), angle=180, dx=-5.08)

        # 1k surge resistor -> op_in + BAT54S Schottky clamp (A->GND, K->3V3_ANA, COM->op_in)
        rs = sb.place("Device:R", rs_ref, "1k", 104.14, y_sig, rot=90,
                      fp=FP_R0402, lcsc="C11702", ref_offset=(0.0, -2.8), val_offset=(0.0, 2.8))
        sb.wire((cb.x, y_sig), rs.pin("1"))
        op_x = 121.92
        sb.wire(rs.pin("2"), (139.70, y_sig))
        sb.glabel(out_net, (139.70, y_sig), angle=0)

        # BAT54S rot=90, mirror="y": pin 2 (K) TOP, pin 1 (A) BOTTOM, pin 3 (COM) LEFT
        d_cl = sb.place("Diode:BAT54S", d_ref, "BAT54S", snap(op_x + 5.08), y_sig,
                        rot=90, mirror="y", fp=FP_SOT23, lcsc="C7420333",
                        ref_offset=(6.5, -3.5), val_offset=(6.5, -1.0))
        sb.wire((op_x, y_sig), d_cl.pin("3"))
        sb.junction((op_x, y_sig))
        sb.glabel("3V3_ANA", d_cl.pin("2"), angle=0, dx=5.08)
        sb.gnd(d_cl.pin("1"), dy=2.54)

    add_scope_front_end(
        53.34, "J401", "CH1_BNC",
        "R401", "C401", "R402", "C402", "R403", "D401", "CH1_OP_IN",
    )
    add_scope_front_end(
        111.76, "J402", "CH2_BNC",
        "R404", "C403", "R405", "C404", "R406", "D402", "CH2_OP_IN",
    )

    # U401 OPA2350UA Dual Unity Buffer (x=185.42, y=83.82)
    u401 = sb.place("nearlybench_lcsc:OPA2350UA_2K5", "U401", "OPA2350UA",
                    185.42, 83.82, lcsc="C55904",
                    ref_offset=(0.0, -7.5), val_offset=(0.0, 17.5))

    # Power U401 from 3V3_ANA (pin 8) & GND (pin 4)
    p401_vp = u401.pin("8")
    sb.glabel("3V3_ANA", p401_vp, angle=0, dx=10.16)
    p401_vm = u401.pin("4")
    sb.wire(p401_vm, (snap(p401_vm[0] - 5.08), p401_vm[1]))
    sb.gnd((snap(p401_vm[0] - 5.08), p401_vm[1]), dy=7.62)

    # Clean dedicated local 100nF decoupling for U401 right above it (zero overlap!)
    c405 = sb.place("Device:C", "C405", "100nF", 205.74, 58.42,
                    fp=FP_C0402, lcsc="C1525", ref_offset=(6.5, -1.2), val_offset=(6.5, 1.2))
    sb.glabel("3V3_ANA", c405.pin("1"), angle=180, dx=-5.08)
    sb.gnd(c405.pin("2"), dy=2.54)

    # Channel A unity follower: +IN/A <- CH1_OP_IN; OUT/A tied to -IN/A -> CH1_BUF
    sb.glabel("CH1_OP_IN", u401.pin("3"), angle=180, dx=-10.16)
    p1_out, p1_inn = u401.pin("1"), u401.pin("2")
    fb1_x = snap(p1_out[0] - 5.08)
    sb.wire_path([p1_out, (fb1_x, p1_out[1]), (fb1_x, p1_inn[1]), p1_inn])
    sb.junction((fb1_x, p1_out[1]))
    sb.glabel("CH1_BUF", (fb1_x, p1_out[1]), angle=180, dx=-5.08)

    # Channel B unity follower: +IN/B <- CH2_OP_IN; OUT/B tied to -IN/B -> CH2_BUF
    sb.glabel("CH2_OP_IN", u401.pin("5"), angle=0, dx=10.16)
    p2_out, p2_inn = u401.pin("7"), u401.pin("6")
    fb2_x = snap(p2_out[0] + 5.08)
    sb.wire_path([p2_out, (fb2_x, p2_out[1]), (fb2_x, p2_inn[1]), p2_inn])
    sb.junction((fb2_x, p2_out[1]))
    sb.glabel("CH2_BUF", (fb2_x, p2_out[1]), angle=0, dx=5.08)

    # Direct Dual-Channel ADC1/ADC2 Charge-Bucket RC Anti-Aliasing Filters
    sb.note("Simultaneous 12-bit ADC1/ADC2 Charge-Bucket RC (<3mm from U1 PA6/PA7):", 20.32, 144.78, size=1.15, bold=True)
    for ax, in_n, out_n, r_ref, c_ref in [
        (45.72, "CH1_BUF", "SCOPE_ADC1", "R407", "C406"),
        (134.62, "CH2_BUF", "SCOPE_ADC2", "R408", "C407"),
    ]:
        rr = sb.place("Device:R", r_ref, "33R", snap(ax + 15.24), 154.94, rot=90,
                      fp=FP_R0402, lcsc="C25104", ref_offset=(0.0, -2.6), val_offset=(0.0, 2.6))
        sb.glabel(in_n, rr.pin("1"), angle=180, dx=-5.08)
        sb.wire(rr.pin("2"), (snap(ax + 38.10), 154.94))
        sb.glabel(out_n, (snap(ax + 38.10), 154.94), angle=0)
        cc = sb.place("Device:C", c_ref, "68pF C0G", snap(ax + 27.94), 165.10,
                      fp=FP_C0402, lcsc="C1576", ref_offset=(8.0, -1.2), val_offset=(8.0, 1.2))
        sb.wire((cc.x, 154.94), cc.pin("1"))
        sb.junction((cc.x, 154.94))
        sb.gnd(cc.pin("2"), dy=2.54)

    # =========================================================================
    # SECTION 2: Post-Buffer Coupling & 20 MSPS HSADC0 Mux (U402 74HC4051D)
    # =========================================================================
    sb.section_box(231.14, 17.78, 401.32, 137.16, "2. POST-BUFFER COUPLING & 20 MSPS HSADC0 MUX (U402 74HC4051D)")
    sb.note("Mux sits strictly on LOW-Z output of OPA2350 -> zero loading of 1M||15pF probe node.", 233.68, 24.5, size=1.12)

    # AC Coupling RC stages for CH1_AC & CH2_AC (100nF + 100k bias to V_MID -> fc = 16 Hz)
    for ay, in_n, out_n, c_ref, r_ref in [
        (38.10, "CH1_BUF", "CH1_AC", "C408", "R409"),
        (55.88, "CH2_BUF", "CH2_AC", "C409", "R410"),
    ]:
        cc = sb.place("Device:C", c_ref, "100nF", 266.70, ay, rot=90,
                      fp=FP_C0402, lcsc="C1525", ref_offset=(0.0, -3.2), val_offset=(0.0, 3.2))
        sb.glabel(in_n, cc.pin("1"), angle=180, dx=-5.08)
        sb.wire(cc.pin("2"), (292.10, ay))
        sb.glabel(out_n, (292.10, ay), angle=0)
        rr = sb.place("Device:R", r_ref, "100k", 281.94, snap(ay + 7.62),
                      fp=FP_R0402, lcsc="C25741", ref_offset=(4.8, -1.2), val_offset=(4.8, 1.2))
        sb.wire((rr.x, ay), rr.pin("1"))
        sb.junction((rr.x, ay))
        sb.glabel("V_MID", rr.pin("2"), angle=0, dx=2.54)

    # U402 74HC4051D Post-Buffer HSADC0 Input Mux (shifted right so left fanout + RC have plenty of room!)
    u402 = sb.place("nearlybench_lcsc:74HC4051D,653", "U402", "74HC4051D",
                    342.90, 99.06, lcsc="C9386",
                    ref_offset=(0.0, -13.0), val_offset=(0.0, 13.0))
    # Right pins: 16=VCC, 15=Y2, 14=Y1, 13=Y0, 12=Y3, 11=S0, 10=S1, 9=S2
    sb.glabel("3V3_ANA", u402.pin("16"), angle=0, dx=10.16)
    sb.glabel("CH2_BUF", u402.pin("15"), angle=0, dx=10.16)
    sb.glabel("CH1_AC", u402.pin("14"), angle=0, dx=10.16)
    sb.glabel("CH1_BUF", u402.pin("13"), angle=0, dx=10.16)
    sb.glabel("CH2_AC", u402.pin("12"), angle=0, dx=10.16)
    sb.glabel("AFE_CH1_SEL0", u402.pin("11"), angle=0, dx=10.16)
    sb.glabel("AFE_CH1_SEL1", u402.pin("10"), angle=0, dx=10.16)
    sb.glabel("AFE_CH2_SEL0", u402.pin("9"), angle=0, dx=10.16)

    # Clean left-side fanout on U402 so Z (pin 3) exits straight left with ZERO label overlap!
    # Pin 1 (Y4=CAL_BUS) routes UP then LEFT
    p402_1 = u402.pin("1")
    sb.wire_path([p402_1, (snap(p402_1[0] - 5.08), p402_1[1]),
                  (snap(p402_1[0] - 5.08), snap(p402_1[1] - 10.16)),
                  (snap(p402_1[0] - 12.70), snap(p402_1[1] - 10.16))])
    sb.glabel("CAL_BUS", (snap(p402_1[0] - 12.70), snap(p402_1[1] - 10.16)), angle=180)

    # Pin 2 (Y6=AWG2_LOOP) routes UP slightly then LEFT
    p402_2 = u402.pin("2")
    sb.wire_path([p402_2, (snap(p402_2[0] - 10.16), p402_2[1]),
                  (snap(p402_2[0] - 10.16), snap(p402_2[1] - 5.08)),
                  (snap(p402_2[0] - 15.24), snap(p402_2[1] - 5.08))])
    sb.glabel("AWG2_LOOP", (snap(p402_2[0] - 15.24), snap(p402_2[1] - 5.08)), angle=180)

    # Pin 4 (Y7=V_MID) routes DOWN slightly then LEFT
    p402_4 = u402.pin("4")
    sb.wire_path([p402_4, (snap(p402_4[0] - 15.24), p402_4[1]),
                  (snap(p402_4[0] - 15.24), snap(p402_4[1] + 5.08)),
                  (snap(p402_4[0] - 20.32), snap(p402_4[1] + 5.08))])
    sb.glabel("V_MID", (snap(p402_4[0] - 20.32), snap(p402_4[1] + 5.08)), angle=180)

    # Pin 5 (Y5=AWG1_LOOP) routes DOWN then LEFT
    p402_5 = u402.pin("5")
    sb.wire_path([p402_5, (snap(p402_5[0] - 10.16), p402_5[1]),
                  (snap(p402_5[0] - 10.16), snap(p402_5[1] + 10.16)),
                  (snap(p402_5[0] - 20.32), snap(p402_5[1] + 10.16))])
    sb.glabel("AWG1_LOOP", (snap(p402_5[0] - 20.32), snap(p402_5[1] + 10.16)), angle=180)

    # Tie E# (6), VEE (7), GND (8) cleanly to GND
    g402_x = snap(u402.pin("6")[0] - 5.08)
    for gp in ("6", "7", "8"):
        p = u402.pin(gp)
        sb.wire(p, (g402_x, p[1]))
        if gp == "7":
            sb.junction((g402_x, p[1]))
    sb.wire((g402_x, u402.pin("6")[1]), (g402_x, u402.pin("8")[1]))
    sb.gnd((g402_x, u402.pin("8")[1]), dy=5.08)

    # Z output (pin 3) exits straight LEFT completely clear -> 22R + 47pF C0G -> SCOPE_HSADC0!
    z402 = u402.pin("3")
    r411 = sb.place("Device:R", "R411", "22R", 294.64, z402[1], rot=90,
                    fp=FP_R0402, lcsc="C25092", ref_offset=(0.0, -2.6), val_offset=(0.0, 2.6))
    sb.wire(z402, r411.pin("2"))
    sb.wire(r411.pin("1"), (269.24, z402[1]))
    sb.glabel("SCOPE_HSADC0", (269.24, z402[1]), angle=180)
    c410 = sb.place("Device:C", "C410", "47pF C0G", 279.40, snap(z402[1] + 12.70),
                    fp=FP_C0402, lcsc="C1567", ref_offset=(-8.5, -1.2), val_offset=(-8.5, 1.2))
    sb.wire((c410.x, z402[1]), c410.pin("1"))
    sb.junction((c410.x, z402[1]))
    sb.gnd(c410.pin("2"), dy=2.54)

    # Local 100nF decoupling for U402
    c411 = sb.place("Device:C", "C411", "100nF", 381.00, 48.26, fp=FP_C0402, lcsc="C1525",
                    ref_offset=(6.5, -1.2), val_offset=(6.5, 1.2))
    sb.glabel("3V3_ANA", c411.pin("1"), angle=180, dx=-5.08)
    sb.gnd(c411.pin("2"), dy=2.54)

    # =========================================================================
    # SECTION 3: Precision 2.500V Ref (U404), Buffered V_MID (U405 LMV321) & PA8 Step
    # =========================================================================
    sb.section_box(17.78, 182.88, 226.06, 281.94, "3. GOLDEN 2.500V REF (REF3025), BUFFERED V_MID (1.650V) & PA8 FAST-EDGE STEP")

    # 3A: U404 REF3025AIDBZR (2.500V 0.2% golden voltage standard)
    u404 = sb.place("nearlybench_lcsc:REF3025AIDBZR", "U404", "REF3025 2.500V",
                    53.34, 203.20, lcsc="C11334",
                    ref_offset=(0.0, -7.5), val_offset=(0.0, 7.5))
    sb.glabel("3V3_ANA", u404.pin("1"), angle=180, dx=-7.62)
    c412 = sb.place("Device:C", "C412", "100nF", snap(u404.pin("1")[0] - 5.08), 215.90,
                    fp=FP_C0402, lcsc="C1525", ref_offset=(-6.8, -1.2), val_offset=(-6.8, 1.2))
    sb.wire((c412.x, u404.pin("1")[1]), c412.pin("1"))
    sb.junction((c412.x, u404.pin("1")[1]))
    sb.gnd(c412.pin("2"), dy=2.54)

    sb.wire(u404.pin("3"), (snap(u404.pin("3")[0] + 2.54), u404.pin("3")[1]))
    sb.gnd((snap(u404.pin("3")[0] + 2.54), u404.pin("3")[1]), dy=7.62)

    p_ref_out = u404.pin("2")
    sb.wire(p_ref_out, (96.52, p_ref_out[1]))
    sb.glabel("VREF_2V5", (96.52, p_ref_out[1]), angle=0)
    # PWR_FLAG satisfies ERC for EasyEDA REF3025 OUT pin marked power_in
    sb.pwr_flag((73.66, p_ref_out[1]), dy=-5.08)
    sb.junction((73.66, p_ref_out[1]))
    c413 = sb.place("Device:C", "C413", "1uF", 73.66, 215.90, fp=FP_C0402, lcsc="C52923",
                    ref_offset=(5.5, -1.2), val_offset=(5.5, 1.2))
    sb.wire((c413.x, p_ref_out[1]), c413.pin("1"))
    sb.junction((c413.x, p_ref_out[1]))
    sb.gnd(c413.pin("2"), dy=2.54)
    c414 = sb.place("Device:C", "C414", "100nF", 88.90, 215.90, fp=FP_C0402, lcsc="C1525",
                    ref_offset=(6.5, -1.2), val_offset=(6.5, 1.2))
    sb.wire((c414.x, p_ref_out[1]), c414.pin("1"))
    sb.junction((c414.x, p_ref_out[1]))
    sb.gnd(c414.pin("2"), dy=2.54)

    # 3B: Buffered V_MID (1.650V) Rail Splitter — U405 LMV321 (C7972 Basic, $0.06)
    # Dual-feedback cap-load driver (R417=47R iso, R418=10k DC fb, C420=100nF AC fb, C415=10uF || C416=100nF):
    #   R_fb*C_fb (1000us) > 2*R_iso*C_load (940us) -> unconditionally stable (>70 deg PM),
    #   <1 mOhm DC output impedance (zero CH1<->CH2 DC crosstalk at +-15V) & <0.2 Ohm @ 10 MHz!
    vm_div_x = 127.00
    u405 = sb.place("Amplifier_Operational:LMV321", "U405", "LMV321",
                    157.48, 213.36, fp=FP_SOT23_5, lcsc="C7972",
                    ref_offset=(5.5, -8.5), val_offset=(5.5, -5.8))
    # LMV321 pins: 1=(+IN) at (cx-7.62, cy-2.54), 3=(-IN) at (cx-7.62, cy+2.54),
    # 4=(OUT) at (cx+7.62, cy), 5=(V+) at (cx-2.54, cy-7.62), 2=(V-) at (cx-2.54, cy+7.62)
    p405_inp = u405.pin("1")
    p405_inn = u405.pin("3")
    p405_out = u405.pin("4")
    p405_vp = u405.pin("5")
    p405_vm = u405.pin("2")

    # 10k / 10k 0.1% divider -> +IN (p405_inp) + 100nF noise filter C418
    r415 = sb.place("Device:R", "R415", "10k 0.1%", vm_div_x, snap(p405_inp[1] - 10.16),
                    fp=FP_R0402, lcsc="C25744", ref_offset=(-7.5, -1.2), val_offset=(-7.5, 1.2))
    sb.glabel("3V3_ANA", r415.pin("1"), angle=180, dx=-2.54)
    sb.wire(r415.pin("2"), (vm_div_x, p405_inp[1]))
    r416 = sb.place("Device:R", "R416", "10k 0.1%", vm_div_x, snap(p405_inp[1] + 10.16),
                    fp=FP_R0402, lcsc="C25744", ref_offset=(-7.5, -1.2), val_offset=(-7.5, 1.2))
    sb.wire((vm_div_x, p405_inp[1]), r416.pin("1"))
    sb.junction((vm_div_x, p405_inp[1]))
    sb.gnd(r416.pin("2"), dy=2.54)
    sb.wire((vm_div_x, p405_inp[1]), p405_inp)

    c418 = sb.place("Device:C", "C418", "100nF", snap(vm_div_x + 12.70), snap(p405_inp[1] + 10.16),
                    fp=FP_C0402, lcsc="C1525", ref_offset=(6.5, -1.2), val_offset=(6.5, 1.2))
    sb.wire((c418.x, p405_inp[1]), c418.pin("1"))
    sb.junction((c418.x, p405_inp[1]))
    sb.gnd(c418.pin("2"), dy=2.54)

    # Power U405 (3V3_ANA + GND) + local 100nF C419
    sb.wire(p405_vp, (p405_vp[0], snap(p405_vp[1] - 5.08)))
    sb.glabel("3V3_ANA", (p405_vp[0], snap(p405_vp[1] - 5.08)), angle=180, dx=-2.54)
    sb.gnd(p405_vm, dy=2.54)

    # Dual-feedback cap-load driver: OUT -> R417 (47R) -> V_MID (C415 10uF || C416 100nF)
    r417 = sb.place("Device:R", "R417", "47R", 177.80, p405_out[1], rot=90,
                    fp=FP_R0402, lcsc="C25118", ref_offset=(0.0, -2.6), val_offset=(0.0, 2.6))
    sb.wire(p405_out, r417.pin("1"))
    vmid_node_x = 190.50
    sb.wire(r417.pin("2"), (213.36, p405_out[1]))
    sb.glabel("V_MID", (213.36, p405_out[1]), angle=0)

    # AC feedback C420 (100nF) directly from OUT to -IN (cleanly below U405 GND!)
    fb_y1 = 236.22
    fb_y2 = 246.38
    inn_x = snap(p405_inn[0] - 2.54)
    out_tap_x = snap(p405_out[0] + 2.54)
    sb.wire_path([p405_inn, (inn_x, p405_inn[1]), (inn_x, fb_y1)])
    c420 = sb.place("Device:C", "C420", "100nF", 160.02, fb_y1, rot=90,
                    fp=FP_C0402, lcsc="C1525", ref_offset=(0.0, -3.0), val_offset=(0.0, 3.0))
    sb.wire((inn_x, fb_y1), c420.pin("1"))
    sb.wire_path([c420.pin("2"), (out_tap_x, fb_y1), (out_tap_x, p405_out[1])])
    sb.junction((out_tap_x, p405_out[1]))

    # DC feedback R418 (10k) from V_MID (after 47R!) back to -IN
    r418 = sb.place("Device:R", "R418", "10k", 170.18, fb_y2, rot=90,
                    fp=FP_R0402, lcsc="C25744", ref_offset=(0.0, -2.6), val_offset=(0.0, 2.6))
    sb.wire_path([(inn_x, fb_y1), (inn_x, fb_y2), r418.pin("1")])
    sb.junction((inn_x, fb_y1))
    sb.wire_path([r418.pin("2"), (vmid_node_x, fb_y2), (vmid_node_x, p405_out[1])])
    sb.junction((vmid_node_x, p405_out[1]))

    # V_MID bulk HF bypasses (10uF || 100nF)
    c415 = sb.place("Device:C", "C415", "10uF", 198.12, 228.60, fp=FP_C0603, lcsc="C19702",
                    ref_offset=(5.8, -1.2), val_offset=(5.8, 1.2))
    sb.wire((c415.x, p405_out[1]), c415.pin("1"))
    sb.junction((c415.x, p405_out[1]))
    sb.gnd(c415.pin("2"), dy=2.54)
    c416 = sb.place("Device:C", "C416", "100nF", 210.82, 228.60, fp=FP_C0402, lcsc="C1525",
                    ref_offset=(6.5, -1.2), val_offset=(6.5, 1.2))
    sb.wire((c416.x, p405_out[1]), c416.pin("1"))
    sb.junction((c416.x, p405_out[1]))
    sb.gnd(c416.pin("2"), dy=2.54)

    # Local 100nF decoupling for U405
    c419 = sb.place("Device:C", "C419", "100nF", 182.88, 198.12, fp=FP_C0402, lcsc="C1525",
                    ref_offset=(6.5, -1.2), val_offset=(6.5, 1.2))
    sb.glabel("3V3_ANA", c419.pin("1"), angle=180, dx=-5.08)
    sb.gnd(c419.pin("2"), dy=2.54)

    # 3C: PA8 (TIM1_CH1) Fast-Edge CMOS Step Injection Divider (~1.0Vpp into 8:1 Cal Mux Y7)
    sb.note("PA8 Fast-Edge Step Injection (Idle LOW outside BIST; verifies 10x comp & HSADC settling):", 20.32, 251.46, size=1.12, bold=True)
    r412 = sb.place("Device:R", "R412", "2.2k", 63.50, 261.62, rot=90, fp=FP_R0402, lcsc="C25879",
                    ref_offset=(0.0, -2.6), val_offset=(0.0, 2.6))
    sb.glabel("BIST_STEP_PWM", r412.pin("1"), angle=180, dx=-7.62)
    sb.wire(r412.pin("2"), (96.52, 261.62))
    sb.glabel("BIST_STEP_1V", (96.52, 261.62), angle=0)
    r413 = sb.place("Device:R", "R413", "1k", 81.28, 270.51, fp=FP_R0402, lcsc="C11702",
                    ref_offset=(4.2, -1.2), val_offset=(4.2, 1.2))
    sb.wire((81.28, 261.62), r413.pin("1"))
    sb.junction((81.28, 261.62))
    sb.gnd(r413.pin("2"), dy=2.54)
    sb.note("3.3V * (1k / 3.2k) = 1.03 Vpp fast edge -> U403 Y7 -> CAL_BUS.", 119.38, 261.62, size=1.12)

    # =========================================================================
    # SECTION 4: 8:1 Zero-Wire BIST & Self-Calibration Mux (U403 74HC4051D)
    # =========================================================================
    sb.section_box(231.14, 142.24, 401.32, 243.84, "4. 8:1 ZERO-WIRE BIST & SELF-CALIBRATION MUX (U403 74HC4051D)")
    sb.note("Routes GND, 2.500V REF, 3-decade DMM cal R's, AWG1, PSU tap & PA8 step onto CAL_BUS.", 233.68, 149.0, size=1.10)

    u403 = sb.place("nearlybench_lcsc:74HC4051D,653", "U403", "74HC4051D",
                    317.50, 190.50, lcsc="C9386",
                    ref_offset=(0.0, -13.0), val_offset=(0.0, 13.0))

    # Right pins: 16=VCC, 15=Y2(100R), 14=Y1(2.500V), 13=Y0(GND), 12=Y3(10k), 11=S0, 10=S1, 9=S2
    sb.glabel("3V3_ANA", u403.pin("16"), angle=0, dx=10.16)
    sb.glabel("CAL_R_100R", u403.pin("15"), angle=0, dx=10.16)
    sb.glabel("VREF_2V5", u403.pin("14"), angle=0, dx=10.16)
    # Y0 = GND (zero-offset calibration standard)
    sb.wire(u403.pin("13"), (snap(u403.pin("13")[0] + 5.08), u403.pin("13")[1]))
    sb._pwr_idx += 1
    sb.place("power:GND", f"#PWR05{sb._pwr_idx:02d}", "GND",
             snap(u403.pin("13")[0] + 5.08), u403.pin("13")[1],
             rot=90, fp="", hide_ref=True, hide_val=True)
    sb.glabel("CAL_R_10K", u403.pin("12"), angle=0, dx=10.16)
    sb.glabel("CAL_MUX_S0", u403.pin("11"), angle=0, dx=10.16)
    sb.glabel("CAL_MUX_S1", u403.pin("10"), angle=0, dx=10.16)
    sb.glabel("CAL_MUX_S2", u403.pin("9"), angle=0, dx=10.16)

    # Left pins: 1=Y4(100k), 2=Y6(PSU tap), 3=Z(CAL_BUS), 4=Y7(PA8 step), 5=Y5(AWG1), 6=E#, 7=VEE, 8=GND
    sb.glabel("CAL_R_100K", u403.pin("1"), angle=180, dx=-10.16)
    sb.glabel("PSU_SENSE_TAP", u403.pin("2"), angle=180, dx=-10.16)
    sb.glabel("CAL_BUS", u403.pin("3"), angle=180, dx=-20.32)
    sb.glabel("BIST_STEP_1V", u403.pin("4"), angle=180, dx=-10.16)
    sb.glabel("AWG1_LOOP", u403.pin("5"), angle=180, dx=-10.16)

    g403_x = snap(u403.pin("6")[0] - 5.08)
    for gp in ("6", "7", "8"):
        p = u403.pin(gp)
        sb.wire(p, (g403_x, p[1]))
        if gp == "7":
            sb.junction((g403_x, p[1]))
    sb.wire((g403_x, u403.pin("6")[1]), (g403_x, u403.pin("8")[1]))
    sb.gnd((g403_x, u403.pin("8")[1]), dy=5.08)

    # Local 100nF decoupling for U403 + legend
    c417 = sb.place("Device:C", "C417", "100nF", 381.00, 177.80, fp=FP_C0402, lcsc="C1525",
                    ref_offset=(6.5, -1.2), val_offset=(6.5, 1.2))
    sb.glabel("3V3_ANA", c417.pin("1"), angle=180, dx=-5.08)
    sb.gnd(c417.pin("2"), dy=2.54)

    sb.note("Y0=GND | Y1=2.500V | Y2=100R | Y3=10.00k | Y4=100k | Y5=AWG1 | Y6=PSU | Y7=PA8 Step", 233.68, 232.00, size=1.08)
    sb.note("CAL_BUS feeds both U402 (Scope/HSADC0 BIST) & Page 6 (DMM 3-decade Ohm cal).", 233.68, 237.50, size=1.08)

    out_path = PROJ_DIR / "04_scope_afe_and_bist_mux.kicad_sch"
    sb.write(out_path)
    print(f"Wrote Page 5 (04_scope_afe_and_bist_mux): {out_path}")


if __name__ == "__main__":
    build_sheet04()
