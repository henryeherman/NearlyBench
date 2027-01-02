#!/usr/bin/env python3
"""Capture Page 2 (01_power_pd_and_rails.kicad_sch) for NearlyBench Rev1.

Sections on A3 Landscape:
  1. J3 Power-Only 16P USB-C PD Sink (PB3/PB4), SMBJ24CA TVS & AO3401A RC Soft-Start
  2. USB1 VBUS Reverse-Blocking ORing (Zero Host Back-Feed) & 11:1 VBUS ADC Sense (PC4/PC5)
  3. 5V_DIG Buck Regulator (U101 MP2315GJ-Z, 5.28V pre-Schottky)
  4. 3V3_DIG Buck Regulator (U102 MP2315GJ-Z, 3.33V logic rail)
  5. Ultra-Low-Noise 3V3_ANA LDO (U103 LP5907MFX-3.3 + Ferrite Bead — SI-01 mitigation)
  6. Switchable VREF_OUT LDO (U104 TLV75801PDBVR: 1.8V / 3.3V / 5.0V / 0V I_off BIST)
"""

from __future__ import annotations

import sys
import uuid
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from kicad_sch_lib import SheetBuilder, snap

ROOT = Path(__file__).resolve().parents[1]
PROJ_DIR = ROOT / "hardware" / "kicad" / "nearlybench_rev1"

# Standard verified footprints (KiCad 9 IPC-7351)
FP_R0402 = "Resistor_SMD:R_0402_1005Metric"
FP_C0402 = "Capacitor_SMD:C_0402_1005Metric"
FP_C0603 = "Capacitor_SMD:C_0603_1608Metric"
FP_C0805 = "Capacitor_SMD:C_0805_2012Metric"
FP_C1206 = "Capacitor_SMD:C_1206_3216Metric"
FP_FB0603 = "Inductor_SMD:L_0603_1608Metric"
FP_IND_PWR = "Inductor_SMD:L_Bourns_SRN6045TA"
FP_SMB = "Diode_SMD:D_SMB"
FP_SMA = "Diode_SMD:D_SMA"
FP_SOD123 = "Diode_SMD:D_SOD-123"
FP_SOD323 = "Diode_SMD:D_SOD-323"
FP_SOT23 = "Package_TO_SOT_SMD:SOT-23"


def uid(key: str) -> str:
    return str(uuid.uuid5(uuid.NAMESPACE_URL, f"https://nearlybench.org/rev1/{key}"))


def build_sheet01() -> None:
    sb = SheetBuilder(
        slug="01_power_pd_and_rails",
        title="01 - USB-C PD Sink, Soft-Start & Logic/Analog Power Rails",
        page_num=2,
        root_uuid=uid("root"),
        sheet_box_uuid=uid("sheet_box:01_power_pd_and_rails"),
        comment1="J3 PD (PB3/PB4) + USB1 ORing + 5V/3V3/3V3_ANA (SI-01) + VREF_OUT",
        comment2="Page 2 of 9 — External Class II 30-65W USB-C PD brick user-supplied",
    )

    # =========================================================================
    # SECTION 1: J3 USB-C PD Sink, SMBJ24CA Surge Clamp & AO3401A Soft-Start
    # =========================================================================
    sb.section_box(17.78, 17.78, 203.20, 134.62, "1. J3 POWER-ONLY USB-C PD SINK, SURGE CLAMP & AO3401A RC SOFT-START")
    sb.note("Class II 30W-65W USB-C PD brick on J3 + J11 1.5kV ETH = floating bench operation.", 20.32, 24.5, size=1.15)

    # J3 mirrored horizontally so signal pins exit RIGHT (x=46.99), shield EH pins exit LEFT (x=29.21)
    j3 = sb.place(
        "nearlybench_lcsc:TYPE-C-31-M-12", "J3", "USB-C_PD_16P",
        40.64, 73.66, rot=0, mirror="y", lcsc="C165948",
        ref_offset=(0.0, -17.5), val_offset=(0.0, 17.5),
    )

    # Shield EH pins (1..4) cleanly tied to GND on left
    eh_x = snap(j3.pin("1")[0] - 5.08)
    for ep in ("1", "2", "3", "4"):
        p = j3.pin(ep)
        sb.wire(p, (eh_x, p[1]))
        if ep in ("2", "3"):
            sb.junction((eh_x, p[1]))
    sb.wire((eh_x, j3.pin("4")[1]), (eh_x, j3.pin("1")[1]))
    sb.gnd((eh_x, j3.pin("1")[1]), dy=5.08)

    # J3 GND pins (A1B12 top -> route UP then LEFT to GND; B1A12 bottom -> route DOWN to GND)
    # Never cross VBUS (A4B9 / B4A9)!
    gnd_top = j3.pin("A1B12")
    sb.wire_path([gnd_top, (50.80, gnd_top[1]), (50.80, 50.80), (24.13, 50.80)])
    sb.gnd((24.13, 50.80), dy=5.08)

    gnd_bot = j3.pin("B1A12")
    sb.wire_path([gnd_bot, (50.80, gnd_bot[1]), (50.80, 96.52)])
    sb.gnd((50.80, 96.52), dy=2.54)

    # Explicit no-connect on unused USB 2.0 / SBU pins of power-only J3
    for nc_pin in ("B8", "B7", "A6", "A7", "B6", "A8"):
        sb.no_connect(j3.pin(nc_pin))

    # VBUS_PD_RAW from A4B9 (y=62.23) straight UP at x=53.34 to vbus_y=40.64 (never crosses CC1/CC2!)
    # And B4A9 (y=85.09) cleanly labelled VBUS_PD_RAW via a short stub right-then-down (zero crossing!)
    vbus_y = 40.64
    vb1 = j3.pin("A4B9")
    vb2 = j3.pin("B4A9")
    sb.wire_path([vb1, (53.34, vb1[1]), (53.34, vbus_y), (129.54, vbus_y)])
    sb.glabel("VBUS_PD_RAW", (53.34, vbus_y), angle=180, dx=-5.08)
    sb.wire_path([vb2, (55.88, vb2[1]), (55.88, 114.30), (60.96, 114.30)])
    sb.glabel("VBUS_PD_RAW", (60.96, 114.30), angle=0)

    # CC1 (A5, y=67.31) -> 5.1k Rd R101 + 24V ESD D106 + USB_PD_CC1
    # Place R101 & D106 cleanly spaced right of x=58.42 so zero wire crossings!
    cc1_p = j3.pin("A5")
    sb.wire(cc1_p, (86.36, cc1_p[1]))
    sb.glabel("USB_PD_CC1", (86.36, cc1_p[1]), angle=0)
    r101 = sb.place("Device:R", "R101", "5.1k 1%", 63.50, 76.20, fp=FP_R0402, lcsc="C25905",
                    ref_offset=(3.5, -1.2), val_offset=(3.5, 1.2))
    sb.wire((63.50, cc1_p[1]), r101.pin("1"))
    sb.junction((63.50, cc1_p[1]))
    sb.gnd(r101.pin("2"), dy=2.54)
    # Device:D_TVS with rot=270 has pin 1 at TOP (y-3.81) and pin 2 at BOTTOM (y+3.81)!
    d106 = sb.place("Device:D_TVS", "D106", "24V_ESD", 78.74, 76.20, rot=270, fp=FP_SOD323, lcsc="C383211",
                    ref_offset=(3.8, -1.2), val_offset=(3.8, 1.2))
    sb.wire((78.74, cc1_p[1]), d106.pin("1"))
    sb.junction((78.74, cc1_p[1]))
    sb.gnd(d106.pin("2"), dy=2.54)

    # CC2 (B5, y=82.55) -> route down-right to y=91.44 so zero overlap with B4A9 (y=85.09)!
    cc2_p = j3.pin("B5")
    cc2_y = 91.44
    sb.wire_path([cc2_p, (58.42, cc2_p[1]), (58.42, cc2_y), (86.36, cc2_y)])
    sb.glabel("USB_PD_CC2", (86.36, cc2_y), angle=0)
    r102 = sb.place("Device:R", "R102", "5.1k 1%", 63.50, 101.60, fp=FP_R0402, lcsc="C25905",
                    ref_offset=(3.5, -1.2), val_offset=(3.5, 1.2))
    sb.wire((63.50, cc2_y), r102.pin("1"))
    sb.junction((63.50, cc2_y))
    sb.gnd(r102.pin("2"), dy=2.54)
    d107 = sb.place("Device:D_TVS", "D107", "24V_ESD", 78.74, 101.60, rot=270, fp=FP_SOD323, lcsc="C383211",
                    ref_offset=(3.8, -1.2), val_offset=(3.8, 1.2))
    sb.wire((78.74, cc2_y), d107.pin("1"))
    sb.junction((78.74, cc2_y))
    sb.gnd(d107.pin("2"), dy=2.54)

    # D101 SMBJ24CA surge clamp & C101 100nF 50V right at VBUS entry
    d101 = sb.place("Device:D_TVS", "D101", "SMBJ24CA", 71.12, 50.80, rot=270, fp=FP_SMB, lcsc="C19077579",
                    ref_offset=(4.2, -1.2), val_offset=(4.2, 1.2))
    sb.wire((71.12, vbus_y), d101.pin("1"))
    sb.junction((71.12, vbus_y))
    sb.gnd(d101.pin("2"), dy=2.54)

    c101 = sb.place("Device:C", "C101", "100nF 50V", 91.44, 50.80, fp=FP_C0603, lcsc="C1591",
                    ref_offset=(4.2, -1.2), val_offset=(4.2, 1.2))
    sb.wire((91.44, vbus_y), c101.pin("1"))
    sb.junction((91.44, vbus_y))
    sb.gnd(c101.pin("2"), dy=2.54)

    # Q101 AO3401A P-FET Soft-Start Switch (rot=90, mirror="y" => S=LEFT, D=RIGHT, G=BOTTOM)
    q101 = sb.place("Transistor_FET:AO3401A", "Q101", "AO3401A", 134.62, 43.18,
                    rot=90, mirror="y", fp=FP_SOT23, lcsc="C15127",
                    ref_offset=(0.0, -7.2), val_offset=(0.0, -5.0))
    q101_s = q101.pin("S")  # (129.54, 40.64)
    q101_d = q101.pin("D")  # (139.70, 40.64)
    q101_g = q101.pin("G")  # (134.62, 48.26)
    sb.wire((129.54, vbus_y), q101_s)

    # Gate Vgs protection (10V Zener D102 + 100k R103 + 100nF C102 between S and G) + 100k R104 to GND
    tap_x = 109.22
    sb.wire((tap_x, vbus_y), (tap_x, 73.66))
    sb.junction((tap_x, vbus_y))
    sb.wire(q101_g, (q101_g[0], 73.66))

    d102 = sb.place("Device:D_Zener", "D102", "BZT52C10", 121.92, 53.34, rot=0, fp=FP_SOD123, lcsc="C8062",
                    ref_offset=(0.0, -3.2), val_offset=(0.0, 3.2))
    sb.wire((tap_x, 53.34), d102.pin("K"))
    sb.junction((tap_x, 53.34))
    sb.wire(d102.pin("A"), (q101_g[0], 53.34))
    sb.junction((q101_g[0], 53.34))

    r103 = sb.place("Device:R", "R103", "100k", 121.92, 63.50, rot=90, fp=FP_R0402, lcsc="C25741",
                    ref_offset=(0.0, -2.8), val_offset=(0.0, 2.8))
    sb.wire((tap_x, 63.50), r103.pin("1"))
    sb.junction((tap_x, 63.50))
    sb.wire(r103.pin("2"), (q101_g[0], 63.50))
    sb.junction((q101_g[0], 63.50))

    c102 = sb.place("Device:C", "C102", "100nF 50V", 121.92, 73.66, rot=90, fp=FP_C0603, lcsc="C1591",
                    ref_offset=(0.0, -3.0), val_offset=(0.0, 3.0))
    sb.wire((tap_x, 73.66), c102.pin("1"))
    sb.wire(c102.pin("2"), (q101_g[0], 73.66))
    sb.junction((q101_g[0], 73.66))

    r104 = sb.place("Device:R", "R104", "100k", q101_g[0], 86.36, fp=FP_R0402, lcsc="C25741",
                    ref_offset=(3.5, -1.2), val_offset=(3.5, 1.2))
    sb.wire((q101_g[0], 73.66), r104.pin("1"))
    sb.gnd(r104.pin("2"), dy=2.54)

    # D103 SS34 Schottky blocking diode -> VBUS_MAIN + bulk C105 + PWR_FLAGs
    d103 = sb.place("Device:D_Schottky", "D103", "SS34 40V/3A", 160.02, vbus_y, rot=180, fp=FP_SMA, lcsc="C8678",
                    ref_offset=(0.0, -3.8), val_offset=(0.0, 3.8))
    sb.wire(q101_d, d103.pin("A"))
    sb.wire(d103.pin("K"), (187.96, vbus_y))
    sb.glabel("VBUS_MAIN", (187.96, vbus_y), angle=0)
    sb.pwr_flag((172.72, vbus_y), dy=-5.08)
    sb.junction((172.72, vbus_y))

    c105 = sb.place("Device:C", "C105", "22uF 35V", 180.34, 53.34, fp=FP_C1206, lcsc="C12891",
                    ref_offset=(4.2, -1.2), val_offset=(4.2, 1.2))
    sb.wire((180.34, vbus_y), c105.pin("1"))
    sb.junction((180.34, vbus_y))
    gp105 = sb.gnd(c105.pin("2"), dy=5.08)
    sb.wire((snap(gp105[0] - 12.70), gp105[1]), gp105)
    sb.pwr_flag((snap(gp105[0] - 12.70), gp105[1]), dy=-2.54)
    sb.junction(gp105)

    sb.note("Soft-start: RC ~5ms limits inrush <500mA; D102 clamps Vgs <= 10V at 20V PD.", 104.14, 106.0, size=1.15)
    sb.note("VBUS_MAIN feeds V_PWR buck, -12V inverter, and U101 5V_DIG buck.", 104.14, 111.0, size=1.15)

    # =========================================================================
    # SECTION 2: USB1 VBUS Reverse-Blocking ORing & 11:1 VBUS Sense Dividers
    # =========================================================================
    sb.section_box(208.28, 17.78, 401.32, 134.62, "2. USB1 REVERSE-BLOCKING ORING & 11:1 VBUS ADC SENSE (PC4/PC5)")
    sb.note("Pin 1 Safety Rule: D104/D105 prevent J3 PD from ever back-feeding USB1 host.", 210.82, 24.5, size=1.15)

    d105 = sb.place("Device:D_Schottky", "D105", "SS34 40V/3A", 254.00, 38.10, rot=180, fp=FP_SMA, lcsc="C8678",
                    ref_offset=(0.0, -3.8), val_offset=(0.0, 3.8))
    sb.glabel("VBUS_5V_BUCK", d105.pin("A"), angle=180, dx=-7.62)

    d104 = sb.place("Device:D_Schottky", "D104", "SS34 40V/3A", 254.00, 53.34, rot=180, fp=FP_SMA, lcsc="C8678",
                    ref_offset=(0.0, -3.8), val_offset=(0.0, 3.8))
    sb.glabel("USB1_VBUS_5V", d104.pin("A"), angle=180, dx=-7.62)

    or_x = 271.78
    sb.wire(d105.pin("K"), (309.88, 38.10))
    sb.wire_path([d104.pin("K"), (or_x, 53.34), (or_x, 38.10)])
    sb.junction((or_x, 38.10))
    sb.glabel("5V_DIG", (309.88, 38.10), angle=0)
    sb.pwr_flag((279.40, 38.10), dy=-5.08)
    sb.junction((279.40, 38.10))

    c106 = sb.place("Device:C", "C106", "22uF 10V", 287.02, 50.80, fp=FP_C0805, lcsc="C45783",
                    ref_offset=(4.2, -1.2), val_offset=(4.2, 1.2))
    sb.wire((287.02, 38.10), c106.pin("1"))
    sb.junction((287.02, 38.10))
    sb.gnd(c106.pin("2"), dy=2.54)

    c107 = sb.place("Device:C", "C107", "100nF", 302.26, 50.80, fp=FP_C0402, lcsc="C1525",
                    ref_offset=(4.2, -1.2), val_offset=(4.2, 1.2))
    sb.wire((302.26, 38.10), c107.pin("1"))
    sb.junction((302.26, 38.10))
    sb.gnd(c107.pin("2"), dy=2.54)

    sb.note("U101 outputs 5.28V -> 5V_DIG ~5.0V (reverse-biases D104).", 322.58, 38.10, size=1.15)
    sb.note("If J3 unplugged: USB1 5V -> D104 -> 5V_DIG ~4.65V (Reduced Mode).", 322.58, 44.50, size=1.15)
    sb.note("VBUS_MAIN stays 0V in 5V-only mode (locks out V_PWR & +-12V).", 322.58, 50.90, size=1.15)

    # Bottom: 11:1 VBUS Sense Dividers (20V -> 1.818V, safe to 36V)
    sb.note("11:1 ADC Sense Dividers (20V -> 1.818V, safe to 36V; detects PD tier & cable sag):", 210.82, 73.66, size=1.20, bold=True)

    r105 = sb.place("Device:R", "R105", "100k 1%", 248.92, 86.36, rot=90, fp=FP_R0402, lcsc="C25741",
                    ref_offset=(0.0, -2.8), val_offset=(0.0, 2.8))
    sb.glabel("USB1_VBUS_5V", r105.pin("1"), angle=180, dx=-7.62)
    sb.wire(r105.pin("2"), (287.02, 86.36))
    sb.glabel("VBUS_5V_ADC", (287.02, 86.36), angle=0)
    r106 = sb.place("Device:R", "R106", "10k 1%", 264.16, 99.06, fp=FP_R0402, lcsc="C25744",
                    ref_offset=(3.5, -1.2), val_offset=(3.5, 1.2))
    sb.wire((264.16, 86.36), r106.pin("1"))
    sb.junction((264.16, 86.36))
    sb.gnd(r106.pin("2"), dy=2.54)
    c103 = sb.place("Device:C", "C103", "100nF", 279.40, 99.06, fp=FP_C0402, lcsc="C1525",
                    ref_offset=(4.0, -1.2), val_offset=(4.0, 1.2))
    sb.wire((279.40, 86.36), c103.pin("1"))
    sb.junction((279.40, 86.36))
    sb.gnd(c103.pin("2"), dy=2.54)

    r107 = sb.place("Device:R", "R107", "100k 1%", 337.82, 86.36, rot=90, fp=FP_R0402, lcsc="C25741",
                    ref_offset=(0.0, -2.8), val_offset=(0.0, 2.8))
    sb.glabel("VBUS_PD_RAW", r107.pin("1"), angle=180, dx=-7.62)
    sb.wire(r107.pin("2"), (375.92, 86.36))
    sb.glabel("VBUS_PD_ADC", (375.92, 86.36), angle=0)
    r108 = sb.place("Device:R", "R108", "10k 1%", 353.06, 99.06, fp=FP_R0402, lcsc="C25744",
                    ref_offset=(3.5, -1.2), val_offset=(3.5, 1.2))
    sb.wire((353.06, 86.36), r108.pin("1"))
    sb.junction((353.06, 86.36))
    sb.gnd(r108.pin("2"), dy=2.54)
    c104 = sb.place("Device:C", "C104", "100nF", 368.30, 99.06, fp=FP_C0402, lcsc="C1525",
                    ref_offset=(4.0, -1.2), val_offset=(4.0, 1.2))
    sb.wire((368.30, 86.36), c104.pin("1"))
    sb.junction((368.30, 86.36))
    sb.gnd(c104.pin("2"), dy=2.54)

    # =========================================================================
    # SECTIONS 3 & 4: MP2315GJ-Z Buck Regulators (5V_DIG & 3V3_DIG)
    # =========================================================================
    def add_mp2315_clean(
        x0: float, y0: float, title: str, u_ref: str,
        in_net: str, out_net: str, ind_ref: str, ind_val: str,
        r_top_ref: str, r_top_val: str, r_bot_ref: str, r_bot_val: str,
        r_aam_ref: str, r_en_ref: str,
        c_in1_ref: str, c_in1_val: str, c_in2_ref: str,
        c_vcc_ref: str, c_bst_ref: str,
        c_out1_ref: str, c_out2_ref: str,
        vout_note: str, add_out_pwr_flag: bool = False,
    ) -> None:
        sb.section_box(x0, y0, x0 + 124.46, 276.86, title)
        sb.note(vout_note, x0 + 2.54, y0 + 7.0, size=1.12)

        ux = snap(x0 + 55.88)
        uy = snap(y0 + 55.88)
        u = sb.place("nearlybench_lcsc:MP2315GJ-Z", u_ref, "MP2315GJ-Z", ux, uy,
                     lcsc="C45889", ref_offset=(0.0, -9.5), val_offset=(0.0, 9.5))

        p_aam = u.pin("AAM")
        p_in = u.pin("IN")
        p_sw = u.pin("SW")
        p_gnd = u.pin("GND")
        p_fb = u.pin("FB")
        p_vcc = u.pin("VCC")
        p_en = u.pin("EN/SYNC")
        p_bst = u.pin("BST")

        # IN rail left with cleanly spaced C_in1 & C_in2 (strictly left of SW at p_sw-7.62!)
        in_x = snap(x0 + 15.24)
        sb.wire(p_in, (in_x, p_in[1]))
        sb.glabel(in_net, (in_x, p_in[1]), angle=180)
        cin1 = sb.place("Device:C", c_in1_ref, c_in1_val, snap(x0 + 17.78), snap(p_in[1] + 20.32),
                        fp=FP_C1206 if "35V" in c_in1_val else FP_C0805, lcsc="C12891",
                        ref_offset=(4.2, -1.2), val_offset=(4.2, 1.2))
        sb.wire((cin1.x, p_in[1]), cin1.pin("1"))
        sb.junction((cin1.x, p_in[1]))
        sb.gnd(cin1.pin("2"), dy=2.54)

        cin2 = sb.place("Device:C", c_in2_ref, "100nF", snap(x0 + 30.48), snap(p_in[1] + 20.32),
                        fp=FP_C0603, lcsc="C1591", ref_offset=(4.0, -1.2), val_offset=(4.0, 1.2))
        sb.wire((cin2.x, p_in[1]), cin2.pin("1"))
        sb.junction((cin2.x, p_in[1]))
        sb.gnd(cin2.pin("2"), dy=2.54)

        # AAM -> 100k resistor cleanly above left
        r_aam = sb.place("Device:R", r_aam_ref, "100k", snap(in_x + 7.62), snap(p_aam[1] - 12.70),
                         rot=90, fp=FP_R0402, lcsc="C25741", ref_offset=(0.0, -2.8), val_offset=(0.0, 2.8))
        sb.wire_vh(p_aam, r_aam.pin("2"))
        sb.gnd(r_aam.pin("1"), dy=5.08)

        # GND pin goes right-below IC body (x = p_gnd[0] - 2.54, NEVER touched by SW!)
        gnd_x = snap(p_gnd[0] - 2.54)
        sb.wire(p_gnd, (gnd_x, p_gnd[1]))
        sb.gnd((gnd_x, p_gnd[1]), dy=5.08)

        # SW pin goes left past GND column (x = p_sw[0] - 7.62, strictly right of C_in2!) then down to sw_y
        sw_x = snap(p_sw[0] - 7.62)
        sw_y = snap(uy + 25.40)
        sb.wire_path([p_sw, (sw_x, p_sw[1]), (sw_x, sw_y), (snap(ux + 20.32), sw_y)])

        # BST cap between BST pin and SW node
        c_bst = sb.place("Device:C", c_bst_ref, "100nF", snap(ux + 17.78), snap(uy + 15.24),
                         fp=FP_C0402, lcsc="C1525", ref_offset=(4.0, -1.2), val_offset=(4.0, 1.2))
        sb.wire_hv(p_bst, c_bst.pin("1"))
        sb.wire_vh(c_bst.pin("2"), (c_bst.x, sw_y))
        sb.junction((c_bst.x, sw_y))

        # Inductor horizontal at sw_y
        ind = sb.place("Device:L", ind_ref, ind_val, snap(ux + 27.94), sw_y, rot=90,
                       fp=FP_IND_PWR, lcsc="C167220", ref_offset=(0.0, -3.5), val_offset=(0.0, 3.5))
        sb.wire((snap(ux + 20.32), sw_y), ind.pin("1"))
        out_x = snap(x0 + 109.22)
        sb.wire(ind.pin("2"), (out_x, sw_y))
        sb.glabel(out_net, (out_x, sw_y), angle=0)
        if add_out_pwr_flag:
            sb.pwr_flag((snap(out_x - 2.54), sw_y), dy=-5.08)
            sb.junction((snap(out_x - 2.54), sw_y))

        # Output caps C_out1, C_out2 (15.24mm apart so zero label overlap!)
        co1 = sb.place("Device:C", c_out1_ref, "22uF 10V", snap(ux + 35.56), snap(sw_y + 15.24),
                       fp=FP_C0805, lcsc="C45783", ref_offset=(4.2, -1.2), val_offset=(4.2, 1.2))
        sb.wire((co1.x, sw_y), co1.pin("1"))
        sb.junction((co1.x, sw_y))
        sb.gnd(co1.pin("2"), dy=2.54)

        co2 = sb.place("Device:C", c_out2_ref, "22uF 10V", snap(ux + 50.80), snap(sw_y + 15.24),
                       fp=FP_C0805, lcsc="C45783", ref_offset=(4.2, -1.2), val_offset=(4.2, 1.2))
        sb.wire((co2.x, sw_y), co2.pin("1"))
        sb.junction((co2.x, sw_y))
        sb.gnd(co2.pin("2"), dy=2.54)

        # VCC decoupling cap routed cleanly UP to y0+48.26 (strictly ABOVE EN/SYNC, ZERO crossing!)
        vcc_y = snap(y0 + 48.26)
        c_vcc = sb.place("Device:C", c_vcc_ref, "1uF", snap(ux + 48.26), snap(vcc_y + 5.08),
                         fp=FP_C0402, lcsc="C52923", ref_offset=(3.8, -1.2), val_offset=(3.8, 1.2))
        sb.wire_path([p_vcc, (snap(ux + 25.40), p_vcc[1]), (snap(ux + 25.40), vcc_y), (c_vcc.x, vcc_y), c_vcc.pin("1")])
        sb.gnd(c_vcc.pin("2"), dy=2.54)

        # EN/SYNC routed cleanly DOWN to uy+10.16 (strictly BELOW VCC, NEVER crosses C_vcc!)
        en_y = snap(uy + 10.16)
        r_en = sb.place("Device:R", r_en_ref, "100k", snap(ux + 35.56), en_y,
                        rot=90, fp=FP_R0402, lcsc="C25741", ref_offset=(0.0, -2.8), val_offset=(0.0, 2.8))
        sb.wire_path([p_en, (snap(ux + 25.40), p_en[1]), (snap(ux + 25.40), en_y), r_en.pin("1")])
        sb.glabel(in_net, r_en.pin("2"), angle=0, dx=5.08)

        # FB divider (R_top from out_net, R_bot to GND) above right of IC
        fb_x = snap(ux + 35.56)
        fb_y = snap(y0 + 27.94)
        sb.wire_path([p_fb, (snap(ux + 20.32), p_fb[1]), (snap(ux + 20.32), fb_y), (fb_x, fb_y)])
        r_top = sb.place("Device:R", r_top_ref, r_top_val, snap(fb_x + 7.62), fb_y,
                         rot=90, fp=FP_R0402, lcsc="C25796", ref_offset=(0.0, -2.8), val_offset=(0.0, 2.8))
        sb.wire((fb_x, fb_y), r_top.pin("1"))
        sb.glabel(out_net, r_top.pin("2"), angle=0, dx=5.08)
        r_bot = sb.place("Device:R", r_bot_ref, r_bot_val, fb_x, snap(fb_y + 10.16),
                         fp=FP_R0402, lcsc="C25744", ref_offset=(3.5, -1.2), val_offset=(3.5, 1.2))
        sb.wire((fb_x, fb_y), r_bot.pin("1"))
        sb.junction((fb_x, fb_y))
        sb.gnd(r_bot.pin("2"), dy=2.54)

    add_mp2315_clean(
        17.78, 142.24, "3. 5V_DIG BUCK (U101 MP2315GJ, 5.28V PRE-ORING)",
        "U101", "VBUS_MAIN", "VBUS_5V_BUCK", "L101", "10uH 3A",
        "R109", "56k 1%", "R110", "10k 1%", "R111", "R112",
        "C108", "22uF 35V", "C109", "C110", "C111", "C112", "C113",
        "V_out = 0.80V * (1 + 56k/10k) = 5.28V -> D105 -> 5V_DIG (~5.0V).",
        add_out_pwr_flag=False,
    )

    add_mp2315_clean(
        147.32, 142.24, "4. 3V3_DIG BUCK (U102 MP2315GJ, 3.33V DIGITAL)",
        "U102", "5V_DIG", "3V3_DIG", "L102", "4.7uH 3A",
        "R113", "31.6k 1%", "R114", "10k 1%", "R115", "R116",
        "C114", "10uF 10V", "C115", "C116", "C117", "C118", "C119",
        "V_out = 0.80V * (1 + 31.6k/10k) = 3.328V (active in both PD & 5V USB modes).",
        add_out_pwr_flag=True,
    )

    # =========================================================================
    # SECTION 5: Ultra-Low-Noise 3V3_ANA LDO (U103 LP5907-3.3 — SI-01)
    # =========================================================================
    sb.section_box(276.86, 142.24, 401.32, 187.96, "5. LOW-NOISE 3V3_ANA LDO (LP5907-3.3, SI-01)")
    sb.note("Isolated VDDA/VREFP rail — NEVER short to 3V3_DIG.", 279.40, 149.2, size=1.12)

    fb101 = sb.place("Device:FerriteBead", "FB101", "BLM18PG121", 302.26, 160.02, rot=90,
                     fp=FP_FB0603, lcsc="C14709", ref_offset=(0.0, -3.0), val_offset=(0.0, 3.0))
    sb.glabel("5V_DIG", fb101.pin("1"), angle=180, dx=-5.08)

    u103 = sb.place("nearlybench_lcsc:LP5907MFX-3.3_NOPB", "U103", "LP5907-3.3", 335.28, 162.56,
                    lcsc="C80670", ref_offset=(0.0, -7.5), val_offset=(0.0, 7.5))
    sb.wire(fb101.pin("2"), u103.pin("IN"))
    sb.pwr_flag((317.50, 160.02), dy=-5.08)
    sb.wire_path([(317.50, 160.02), (317.50, u103.pin("EN")[1]), u103.pin("EN")])
    sb.junction((317.50, 160.02))
    c120 = sb.place("Device:C", "C120", "1uF", 309.88, 172.72, fp=FP_C0402, lcsc="C52923",
                    ref_offset=(-4.5, -1.2), val_offset=(-4.5, 1.2))
    sb.wire((309.88, 160.02), c120.pin("1"))
    sb.junction((309.88, 160.02))
    sb.gnd(c120.pin("2"), dy=2.54)
    sb.wire(u103.pin("GND"), (322.58, u103.pin("GND")[1]))
    sb.gnd((322.58, u103.pin("GND")[1]), dy=12.70)
    sb.no_connect(u103.pin("N/C"))

    out3a = u103.pin("OUT")
    sb.wire(out3a, (386.08, out3a[1]))
    sb.glabel("3V3_ANA", (386.08, out3a[1]), angle=0)
    sb.pwr_flag((350.52, out3a[1]), dy=-5.08)
    sb.junction((350.52, out3a[1]))
    for cx, cref, cval, cfp, clcsc in [
        (355.60, "C121", "1uF", FP_C0402, "C52923"),
        (368.30, "C122", "10uF", FP_C0603, "C19702"),
        (381.00, "C123", "100nF", FP_C0402, "C1525"),
    ]:
        cc = sb.place("Device:C", cref, cval, cx, 172.72, fp=cfp, lcsc=clcsc,
                      ref_offset=(3.8, -1.2), val_offset=(3.8, 1.2))
        sb.wire((cx, out3a[1]), cc.pin("1"))
        sb.junction((cx, out3a[1]))
        sb.gnd(cc.pin("2"), dy=2.54)

    # =========================================================================
    # SECTION 6: Switchable VREF_OUT LDO (U104 TLV75801PDBVR: 1.8/3.3/5.0/0V)
    # =========================================================================
    sb.section_box(276.86, 193.04, 401.32, 246.38, "6. SWITCHABLE VREF_OUT (1.8/3.3/5.0V & 0V I_off BIST)")
    sb.note("PF5=0 -> 0.00V active discharge (I_off Hi-Z); PF3/PF4 switch FB divider.", 279.40, 199.8, size=1.10)

    u104 = sb.place("nearlybench_lcsc:TLV75801PDBVR", "U104", "TLV75801P", 312.42, 213.36,
                    lcsc="C2877852", ref_offset=(0.0, -7.5), val_offset=(0.0, 7.5))
    p104_in = u104.pin("IN")
    sb.wire(p104_in, (294.64, p104_in[1]))
    sb.glabel("5V_DIG", (294.64, p104_in[1]), angle=180)
    c124 = sb.place("Device:C", "C124", "1uF", 299.72, 223.52, fp=FP_C0402, lcsc="C52923",
                    ref_offset=(-4.2, -1.2), val_offset=(-4.2, 1.2))
    sb.wire((299.72, p104_in[1]), c124.pin("1"))
    sb.junction((299.72, p104_in[1]))
    sb.gnd(c124.pin("2"), dy=2.54)

    sb.wire(u104.pin("GND"), (302.26, u104.pin("GND")[1]))
    sb.gnd((302.26, u104.pin("GND")[1]), dy=12.70)

    p104_en = u104.pin("EN")
    sb.wire(p104_en, (289.56, p104_en[1]))
    sb.glabel("VREF_EN", (289.56, p104_en[1]), angle=180)
    r121 = sb.place("Device:R", "R121", "100k", 292.10, 228.60, fp=FP_R0402, lcsc="C25741",
                    ref_offset=(-4.8, -1.2), val_offset=(-4.8, 1.2))
    sb.wire((292.10, p104_en[1]), r121.pin("1"))
    sb.junction((292.10, p104_en[1]))
    sb.gnd(r121.pin("2"), dy=2.54)

    p104_out = u104.pin("OUT")
    sb.wire(p104_out, (383.54, p104_out[1]))
    sb.glabel("VREF_OUT", (383.54, p104_out[1]), angle=0)
    sb.pwr_flag((327.66, p104_out[1]), dy=-5.08)
    sb.junction((327.66, p104_out[1]))
    c125 = sb.place("Device:C", "C125", "2.2uF", 335.28, 223.52, fp=FP_C0603, lcsc="C23630",
                    ref_offset=(-4.5, -1.2), val_offset=(-4.5, 1.2))
    sb.wire((335.28, p104_out[1]), c125.pin("1"))
    sb.junction((335.28, p104_out[1]))
    sb.gnd(c125.pin("2"), dy=2.54)

    # FB divider: R117 (100k), R118 (44.2k -> 1.80V), R119+Q103 (36.5k -> 3.30V), R120+Q104 (17.4k -> 4.96V)
    fb104 = u104.pin("FB")
    fb_x = 347.98
    b3_x = 365.76
    b5_x = 386.08
    sb.wire(fb104, (b5_x, fb104[1]))

    r117 = sb.place("Device:R", "R117", "100k 1%", fb_x, 213.36, fp=FP_R0402, lcsc="C25741",
                    ref_offset=(-6.0, -1.0), val_offset=(-6.0, 1.5))
    sb.wire((fb_x, p104_out[1]), r117.pin("1"))
    sb.junction((fb_x, p104_out[1]))
    sb.wire(r117.pin("2"), (fb_x, fb104[1]))
    sb.junction((fb_x, fb104[1]))

    r118 = sb.place("Device:R", "R118", "44.2k 1%", fb_x, 226.06, fp=FP_R0402, lcsc="C25791",
                    ref_offset=(-6.5, -1.0), val_offset=(-6.5, 1.5))
    sb.wire((fb_x, fb104[1]), r118.pin("1"))
    sb.gnd(r118.pin("2"), dy=2.54)

    # 3.30V switch Q103
    r119 = sb.place("Device:R", "R119", "36.5k 1%", b3_x, 218.44, fp=FP_R0402, lcsc="C25782",
                    ref_offset=(-6.0, -1.0), val_offset=(-6.0, 1.5))
    sb.wire((b3_x, fb104[1]), r119.pin("1"))
    sb.junction((b3_x, fb104[1]))
    q103 = sb.place("Transistor_FET:2N7002", "Q103", "2N7002", snap(b3_x - 2.54), 231.14,
                    fp=FP_SOT23, lcsc="C8545", ref_offset=(4.8, -1.2), val_offset=(4.8, 1.2))
    sb.wire(r119.pin("2"), q103.pin("D"))
    sb.gnd(q103.pin("S"), dy=2.54)
    sb.wire_path([q103.pin("G"), (snap(q103.pin("G")[0] - 2.54), q103.pin("G")[1]),
                  (snap(q103.pin("G")[0] - 2.54), 241.30), (345.44, 241.30)])
    sb.glabel("VREF_SEL_3V3", (345.44, 241.30), angle=180)

    # 5.0V switch Q104
    r120 = sb.place("Device:R", "R120", "17.4k 1%", b5_x, 218.44, fp=FP_R0402, lcsc="C25759",
                    ref_offset=(4.2, -1.0), val_offset=(4.2, 1.5))
    sb.wire((b5_x, fb104[1]), r120.pin("1"))
    q104 = sb.place("Transistor_FET:2N7002", "Q104", "2N7002", snap(b5_x - 2.54), 231.14,
                    fp=FP_SOT23, lcsc="C8545", ref_offset=(4.8, -1.2), val_offset=(4.8, 1.2))
    sb.wire(r120.pin("2"), q104.pin("D"))
    sb.gnd(q104.pin("S"), dy=2.54)
    sb.wire_path([q104.pin("G"), (snap(q104.pin("G")[0] - 2.54), q104.pin("G")[1]),
                  (snap(q104.pin("G")[0] - 2.54), 243.84), (373.38, 243.84)])
    sb.glabel("VREF_SEL_5V", (373.38, 243.84), angle=180)

    out_path = PROJ_DIR / "01_power_pd_and_rails.kicad_sch"
    sb.write(out_path)
    print(f"Wrote Page 2 (01_power_pd_and_rails): {out_path}")


if __name__ == "__main__":
    build_sheet01()
