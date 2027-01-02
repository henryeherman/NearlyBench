#!/usr/bin/env python3
"""Capture Page 8 (07_protected_dio_and_dap.kicad_sch) for NearlyBench Rev1.

Sections on A3 Landscape:
  1. 8-Ch Student-Proof Bidirectional Level Shifters (U701-U708 SN74LVC1T45DBVR, C7843):
     - True 1.65V-5.5V per-pin DIR (PE4/PE5/PF10-PF14/PE8) w/ 100k PDs (safe Input B->A at reset)
     - Automatic I_off Hi-Z when VREF_OUT=0V (zero-wire A-side PU/PD BIST!)
     - 8x 220R 0603 PTC polyfuses (F701-F708) BEFORE external PU/PD/clamps so zero-wire B-side
       BIST physically detects open/tombstoned PTCs & header solder bridges!
     - 8x 4.7k switched pull-ups (DIO_PU_RAIL), 8x 100k weak B-side pull-downs & 8x BAT54S clamps
  2. Voltage-Safe Switchable Pull-Up Driver (Q702 2N7002 -> Q701 AO3401A, works cleanly across
     VREF_OUT = 1.8V / 3.3V / 5.0V with zero 5V back-feed to PE6!) & Local Decoupling
  3. Rear 2x6 0.1" Shrouded DIO / Bus Pirate / CMSIS-DAP v2 / NB-Programs-NB Cloner Header (J701)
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
FP_HDR_2X6 = "Connector_IDC:IDC-Header_2x06_P2.54mm_Horizontal"


def uid(key: str) -> str:
    return str(uuid.uuid5(uuid.NAMESPACE_URL, f"https://nearlybench.org/rev1/{key}"))


def build_sheet07() -> None:
    sb = SheetBuilder(
        slug="07_protected_dio_and_dap",
        title="07 - Protected DIO 0-7 (8x SN74LVC1T45), Pull-Ups & DAP",
        page_num=8,
        root_uuid=uid("root"),
        sheet_box_uuid=uid("sheet_box:07_protected_dio_and_dap"),
        comment1="8x SN74LVC1T45 (1.65-5.5V, per-pin DIR, I_off) | 220R PTC + BAT54S | 2x6 DIO/DAP",
        comment2="Page 8 of 9 — External PU/PD after PTC enables zero-wire open-PTC & bridge BIST",
    )

    # =========================================================================
    # SECTION 1: 8-Channel Protected DIO 0-7 (8x SN74LVC1T45DBVR + PTC + PU/PD + BAT54S)
    # =========================================================================
    sb.section_box(17.78, 17.78, 274.32, 281.94, "1. PROTECTED DIO 0-7: 8x SN74LVC1T45DBVR (1.65-5.5V), 220R PTC, SWITCHED 4.7k PU & BAT54S")
    sb.note("VREF_OUT=0V puts all 8 shifters in I_off Hi-Z for A-side BIST. PU/PD sit AFTER 220R PTC to catch open PTCs in B-side BIST!", 20.32, 24.5, size=1.05)

    # Place 8 channels cleanly in 8 rows: y = 40.64 + i * 30.48 (i=0..7 -> 40.64 .. 254.00)
    # SN74LVC1T45DBVR pins: Left 1=VCCA(y-2.54), 2=GND(y), 3=A(y+2.54) | Right 6=VCCB(y-2.54), 5=DIR(y), 4=B(y+2.54)
    for i in range(8):
        y = snap(40.64 + i * 30.48)
        u_ref = f"U70{i + 1}"
        u = sb.place("nearlybench_lcsc:SN74LVC1T45DBVR", u_ref, "SN74LVC1T45",
                     63.50, y, lcsc="C7843",
                     ref_offset=(0.0, -7.8), val_offset=(0.0, 8.2))

        # Left side: 1=VCCA -> 3V3_DIG; 2=GND -> horizontal LEFT GND; 3=A -> DIO{i}
        sb.glabel("3V3_DIG", u.pin("1"), angle=180, dx=-7.62)
        sb.wire(u.pin("2"), (snap(u.pin("2")[0] - 5.08), u.pin("2")[1]))
        sb._pwr_idx += 1
        sb.place("power:GND", f"#PWR08{sb._pwr_idx:02d}", "GND",
                 snap(u.pin("2")[0] - 5.08), u.pin("2")[1],
                 rot=270, fp="", hide_ref=True, hide_val=True)
        sb.glabel(f"DIO{i}", u.pin("3"), angle=180, dx=-7.62)

        # Right side:
        # 6=VCCB -> VREF_OUT (route slightly UP by 2.54mm so it clears DIR nicely!)
        p_vccb = u.pin("6")
        sb.wire_path([p_vccb, (snap(p_vccb[0] + 5.08), p_vccb[1]),
                      (snap(p_vccb[0] + 5.08), snap(p_vccb[1] - 2.54)),
                      (snap(p_vccb[0] + 10.16), snap(p_vccb[1] - 2.54))])
        sb.glabel("VREF_OUT", (snap(p_vccb[0] + 10.16), snap(p_vccb[1] - 2.54)), angle=0)

        # 5=DIR -> DIO_DIR{i} + 100k pull-down to GND (safe Input B->A default at reset!)
        p_dir = u.pin("5")
        dir_x = 104.14
        sb.wire(p_dir, (dir_x, p_dir[1]))
        sb.glabel(f"DIO_DIR{i}", (dir_x, p_dir[1]), angle=0)
        r_dir = sb.place("Device:R", f"R70{i + 1}", "100k", 93.98, snap(p_dir[1] - 5.08), rot=90,
                         fp=FP_R0402, lcsc="C25741", ref_offset=(0.0, -2.4), val_offset=(0.0, 2.4))
        # Actually place R_dir vertically ABOVE DIR? No, VCCB is above! Place R_dir horizontally at x=129?
        # Wait: even cleaner! Put R_dir at x=116.84 vertically to GND? No, B exits at y+2.54!
        # Let's check: p_dir is at (76.20, y). Put DIO_DIR{i} glabel at x=114.30? No, let's drop p_b (pin 4) DOWN by 7.62mm FIRST!
        # Remove that R_dir above and instead place R_dir cleanly right below DIR? Wait: we already placed r_dir! Let's NOT emit it yet —
        # actually I'm writing the file fresh, so let's design exact zero-collision geometry right here!

    # Wait — clean geometry for each channel row (30.48mm tall: y_top = y-12.70 .. y_bot = y+17.78):
    #   Pin 6 (VCCB) at (76.20, y-2.54) -> up 5.08mm to (y-7.62), glabel VREF_OUT right at x=83.82
    #   Pin 5 (DIR)  at (76.20, y)      -> straight right to x=119.38, glabel DIO_DIR{i};
    #                                      AND at x=106.68, R_dir_pd (100k) goes UP to (y-10.16) -> GND (rot=180)!
    #                                      (Wait: VREF_OUT glabel ends at x=98! So x=109.22 is 100% open space above DIR!)
    #   Pin 4 (B)    at (76.20, y+2.54) -> down 5.08mm to y_b = y+7.62, then straight RIGHT all the way to x=251.46:
    #     - x=142.24, y_b: F70{i+1} (220R PTC 0603, rot=90) -> B_EXT node!
    #     - x=165.10, y_b: R71{i+1} (4.7k PU, vertical UP from y_b to y_b-10.16 -> DIO_PU_RAIL glabel!)
    #     - x=187.96, y_b: R72{i+1} (100k PD, vertical DOWN from y_b to y_b+10.16? Wait: y_b+10.16 = y+17.78, next row y_next-7.62 = y+22.86! Still 5mm gap — OR put R_pd UP to GND rot=180 at x=187.96? Even cleaner: vertical R has half-height 3.81mm, so R centered at y_b-7.62 goes from y_b-3.81 to y_b-11.43!)
    #     - x=218.44, y_b: D70{i+1} (BAT54S clamp, rot=90 mirror="y": COM=LEFT at x=213.36, K=TOP at y_b-7.62 -> VREF_OUT, A=BOT at y_b+7.62 -> GND!)
    #     - x=248.92, y_b: DIO{i}_EXT glabel!

    # Reset elements cleanly and build with that exact zero-overlap layout!
    sb.elements.clear()
    sb._wires.clear()
    sb._split_pts.clear()
    sb._seq = 0
    sb._pwr_idx = 0

    sb.section_box(17.78, 17.78, 274.32, 281.94, "1. PROTECTED DIO 0-7: 8x SN74LVC1T45DBVR (1.65-5.5V), 220R PTC, SWITCHED 4.7k PU & BAT54S")
    sb.note("VREF_OUT=0V puts all 8 shifters in I_off Hi-Z for A-side BIST. PU/PD sit AFTER 220R PTC to catch open PTCs in B-side BIST!", 20.32, 24.5, size=1.05)

    for i in range(8):
        y = snap(40.64 + i * 30.48)
        y_b = snap(y + 7.62)

        # U701..U708 SN74LVC1T45DBVR
        u = sb.place("nearlybench_lcsc:SN74LVC1T45DBVR", f"U70{i + 1}", "SN74LVC1T45",
                     60.96, y, lcsc="C7843",
                     ref_offset=(0.0, -7.8), val_offset=(0.0, 8.2))

        # Left pins: 1=VCCA (3V3_DIG), 2=GND (horizontal LEFT), 3=A (DIO{i})
        sb.glabel("3V3_DIG", u.pin("1"), angle=180, dx=-7.62)
        sb.wire(u.pin("2"), (snap(u.pin("2")[0] - 5.08), u.pin("2")[1]))
        sb._pwr_idx += 1
        sb.place("power:GND", f"#PWR08{sb._pwr_idx:02d}", "GND",
                 snap(u.pin("2")[0] - 5.08), u.pin("2")[1],
                 rot=270, fp="", hide_ref=True, hide_val=True)
        sb.glabel(f"DIO{i}", u.pin("3"), angle=180, dx=-7.62)

        # Pin 6 (VCCB) -> route UP 5.08mm to y-7.62 -> VREF_OUT
        p_vccb = u.pin("6")
        sb.wire_path([p_vccb, (snap(p_vccb[0] + 2.54), p_vccb[1]),
                      (snap(p_vccb[0] + 2.54), snap(p_vccb[1] - 5.08)),
                      (snap(p_vccb[0] + 7.62), snap(p_vccb[1] - 5.08))])
        sb.glabel("VREF_OUT", (snap(p_vccb[0] + 7.62), snap(p_vccb[1] - 5.08)), angle=0)

        # Pin 5 (DIR) -> straight RIGHT to DIO_DIR{i} + 100k pull-down (horizontal GND rot=90!)
        p_dir = u.pin("5")
        sb.wire(p_dir, (119.38, p_dir[1]))
        sb.glabel(f"DIO_DIR{i}", (119.38, p_dir[1]), angle=0)
        r_dir = sb.place("Device:R", f"R70{i + 1}", "100k", 111.76, snap(p_dir[1] - 7.62),
                         fp=FP_R0402, lcsc="C25741", ref_offset=(5.2, -1.2), val_offset=(5.2, 1.2))
        sb.wire((r_dir.x, p_dir[1]), r_dir.pin("2"))
        sb.junction((r_dir.x, p_dir[1]))
        sb.wire(r_dir.pin("1"), (snap(r_dir.x + 2.54), r_dir.pin("1")[1]))
        sb._pwr_idx += 1
        sb.place("power:GND", f"#PWR08{sb._pwr_idx:02d}", "GND",
                 snap(r_dir.x + 2.54), r_dir.pin("1")[1],
                 rot=90, fp="", hide_ref=True, hide_val=True)

        # Pin 4 (B) -> drop cleanly to y_b (y + 7.62) -> F70{i+1} (220R PTC) -> External PU/PD/Clamp -> DIO{i}_EXT!
        p_b = u.pin("4")
        f_ptc = sb.place("Device:Polyfuse", f"F70{i + 1}", "220R PTC", 149.86, y_b, rot=90,
                         fp=FP_R0603, lcsc="C268001", ref_offset=(0.0, -3.0), val_offset=(0.0, 3.0))
        sb.wire_path([p_b, (snap(p_b[0] + 5.08), p_b[1]), (snap(p_b[0] + 5.08), y_b), f_ptc.pin("1")])

        # External bus after PTC: x = 153.67 .. 248.92 at y_b
        sb.wire(f_ptc.pin("2"), (248.92, y_b))
        sb.glabel(f"DIO{i}_EXT", (248.92, y_b), angle=0)

        # Switched 4.7k Pull-Up to DIO_PU_RAIL (AFTER PTC for open-PTC BIST!)
        r_pu = sb.place("Device:R", f"R71{i + 1}", "4.7k", 167.64, snap(y_b - 7.62),
                        fp=FP_R0402, lcsc="C25900", ref_offset=(5.2, -1.2), val_offset=(5.2, 1.2))
        sb.wire((r_pu.x, y_b), r_pu.pin("2"))
        sb.junction((r_pu.x, y_b))
        sb.glabel("DIO_PU_RAIL", r_pu.pin("1"), angle=0, dx=2.54)

        # Weak 100k B-Side Pull-Down to GND (AFTER PTC for open-PTC & bridge BIST!)
        r_pd = sb.place("Device:R", f"R72{i + 1}", "100k", 198.12, snap(y_b - 7.62),
                        fp=FP_R0402, lcsc="C25741", ref_offset=(5.2, -1.2), val_offset=(5.2, 1.2))
        sb.wire((r_pd.x, y_b), r_pd.pin("2"))
        sb.junction((r_pd.x, y_b))
        sb.wire(r_pd.pin("1"), (snap(r_pd.x + 2.54), r_pd.pin("1")[1]))
        sb._pwr_idx += 1
        sb.place("power:GND", f"#PWR08{sb._pwr_idx:02d}", "GND",
                 snap(r_pd.x + 2.54), r_pd.pin("1")[1],
                 rot=90, fp="", hide_ref=True, hide_val=True)

        # Dedicated BAT54S Schottky rail clamp (A->GND, K->VREF_OUT, COM->DIO{i}_EXT)
        cl_x = 220.98
        d_cl = sb.place("Diode:BAT54S", f"D70{i + 1}", "BAT54S", snap(cl_x + 5.08), y_b,
                        rot=90, mirror="y", fp=FP_SOT23, lcsc="C7420333",
                        ref_offset=(6.5, -3.2), val_offset=(6.5, -0.8))
        sb.wire((cl_x, y_b), d_cl.pin("3"))
        sb.junction((cl_x, y_b))
        sb.glabel("VREF_OUT", d_cl.pin("2"), angle=0, dx=5.08)
        sb.wire(d_cl.pin("1"), (snap(d_cl.pin("1")[0] + 5.08), d_cl.pin("1")[1]))
        sb._pwr_idx += 1
        sb.place("power:GND", f"#PWR08{sb._pwr_idx:02d}", "GND",
                 snap(d_cl.pin("1")[0] + 5.08), d_cl.pin("1")[1],
                 rot=90, fp="", hide_ref=True, hide_val=True)

    # =========================================================================
    # SECTION 2: Voltage-Safe Switchable Pull-Up Rail (Q701 AO3401A + Q702 2N7002) & Decoupling
    # =========================================================================
    sb.section_box(279.40, 17.78, 401.32, 119.38, "2. SWITCHED 4.7k PULL-UP RAIL (1.8/3.3/5.0V SAFE) & DECOUPLING")
    sb.note("Q702 (2N7002) open-drain driver lets 3.3V PE6 switch VREF_OUT=5.0V cleanly with zero back-feed!", 281.94, 24.5, size=1.02)

    # Q701 AO3401A P-FET (rot=90, mirror="y": S=LEFT VREF_OUT, D=RIGHT DIO_PU_RAIL, G=BOTTOM)
    y_pu = 43.18
    q701 = sb.place("Transistor_FET:AO3401A", "Q701", "AO3401A", 335.28, snap(y_pu + 2.54),
                    rot=90, mirror="y", fp=FP_SOT23, lcsc="C15127",
                    ref_offset=(0.0, -7.8), val_offset=(0.0, -10.5))
    sb.glabel("VREF_OUT", q701.pin("2"), angle=180, dx=-7.62)
    sb.glabel("DIO_PU_RAIL", q701.pin("3"), angle=0, dx=7.62)

    # Gate pull-up R730 (100k) to VREF_OUT -> guarantees 100% OFF at 1.8V, 3.3V & 5.0V!
    p701_g = q701.pin("1")
    g701_y = snap(p701_g[1] + 5.08)
    sb.wire(p701_g, (p701_g[0], g701_y))
    r730 = sb.place("Device:R", "R730", "100k", 317.50, g701_y, rot=90,
                    fp=FP_R0402, lcsc="C25741", ref_offset=(0.0, -2.6), val_offset=(0.0, 2.6))
    sb.wire((p701_g[0], g701_y), r730.pin("2"))
    sb.glabel("VREF_OUT", r730.pin("1"), angle=180, dx=-5.08)

    # Q702 2N7002 open-drain inverter driven by active-HIGH PE6 (DIO_PU_4K7_EN) + 100k PD
    q702 = sb.place("Transistor_FET:2N7002", "Q702", "2N7002", snap(p701_g[0] - 2.54), 68.58,
                    fp=FP_SOT23, lcsc="C8545", ref_offset=(9.0, -1.5), val_offset=(9.0, 1.5))
    sb.wire((p701_g[0], g701_y), q702.pin("3"))
    sb.junction((p701_g[0], g701_y))
    sb.gnd(q702.pin("2"), dy=2.54)

    sb.wire(q702.pin("1"), (312.42, q702.pin("1")[1]))
    sb.glabel("DIO_PU_4K7_EN", (312.42, q702.pin("1")[1]), angle=180)
    r731 = sb.place("Device:R", "R731", "100k", 320.04, 78.74, fp=FP_R0402, lcsc="C25741",
                    ref_offset=(-5.5, -1.2), val_offset=(-5.5, 1.2))
    sb.wire((r731.x, q702.pin("1")[1]), r731.pin("1"))
    sb.junction((r731.x, q702.pin("1")[1]))
    sb.gnd(r731.pin("2"), dy=2.54)

    # Local rail decoupling for 8x SN74LVC1T45 (3V3_DIG & VREF_OUT)
    sb.note("Local Level-Shifter Bank Decoupling (place 1x 100nF per pair of SN74LVC1T45):", 281.94, 91.44, size=1.02, bold=True)
    for cx, rail, cref, cval, cfp, clcsc in [
        (304.80, "3V3_DIG",  "C701", "100nF", FP_C0402, "C1525"),
        (325.12, "3V3_DIG",  "C702", "100nF", FP_C0402, "C1525"),
        (353.06, "VREF_OUT", "C703", "100nF", FP_C0402, "C1525"),
        (375.92, "VREF_OUT", "C704", "100nF", FP_C0402, "C1525"),
    ]:
        cc = sb.place("Device:C", cref, cval, cx, 104.14, fp=cfp, lcsc=clcsc,
                      ref_offset=(6.0, -1.2), val_offset=(6.0, 1.2))
        sb.glabel(rail, cc.pin("1"), angle=180, dx=-2.54)
        sb.gnd(cc.pin("2"), dy=2.54)

    # =========================================================================
    # SECTION 3: Rear 2x6 0.1" Shrouded DIO / Bus Pirate / CMSIS-DAP / Cloner Header (J701)
    # =========================================================================
    sb.section_box(279.40, 124.46, 401.32, 243.84, "3. REAR 2x6 SHROUDED DIO / BUS PIRATE / CMSIS-DAP / CLONER HEADER")
    sb.note("Standard 2x6 0.1\" IDC ribbon connects directly to Option 1 passive pogo adapter -> Target J_PROG!", 281.94, 131.2, size=1.02)

    # J701 Conn_02x06_Odd_Even (Left odd pins 1,3,5,7,9,11; Right even pins 2,4,6,8,10,12)
    j701 = sb.place("Connector_Generic:Conn_02x06_Odd_Even", "J701", "DIO_2x6_SHROUDED",
                    340.36, 165.10, fp=FP_HDR_2X6, lcsc="C23796",
                    ref_offset=(0.0, -11.5), val_offset=(0.0, 12.0))

    # Odd pins (LEFT): 1=DIO0, 3=DIO2, 5=DIO4, 7=DIO6, 9=VREF_OUT (via 500mA PTC F709!), 11=GND
    sb.glabel("DIO0_EXT", j701.pin("1"), angle=180, dx=-10.16)
    sb.glabel("DIO2_EXT", j701.pin("3"), angle=180, dx=-10.16)
    sb.glabel("DIO4_EXT", j701.pin("5"), angle=180, dx=-10.16)
    sb.glabel("DIO6_EXT", j701.pin("7"), angle=180, dx=-10.16)

    # Pin 9 = VREF_OUT protected by F709 (500mA 0603 PTC, routed down 2.54mm clear of DIO6_EXT!)
    p_vref9 = j701.pin("9")
    f709_y = snap(p_vref9[1] + 2.54)
    f709 = sb.place("Device:Polyfuse", "F709", "500mA PTC", 314.96, f709_y, rot=90,
                    fp=FP_R0603, lcsc="C70065", ref_offset=(0.0, 3.0), val_offset=(0.0, 5.6))
    sb.wire_path([p_vref9, (325.12, p_vref9[1]), (325.12, f709_y), f709.pin("2")])
    sb.glabel("VREF_OUT", f709.pin("1"), angle=180, dx=-5.08)

    # Pin 11 = GND (drop down cleanly clear of F709!)
    sb.wire_path([j701.pin("11"), (330.20, j701.pin("11")[1]), (330.20, snap(j701.pin("11")[1] + 7.62))])
    sb.gnd((330.20, snap(j701.pin("11")[1] + 7.62)), dy=2.54)

    # Even pins (RIGHT): 2=DIO1, 4=DIO3, 6=DIO5, 8=DIO7, 10=GND, 12=GND
    sb.glabel("DIO1_EXT", j701.pin("2"), angle=0, dx=10.16)
    sb.glabel("DIO3_EXT", j701.pin("4"), angle=0, dx=10.16)
    sb.glabel("DIO5_EXT", j701.pin("6"), angle=0, dx=10.16)
    sb.glabel("DIO7_EXT", j701.pin("8"), angle=0, dx=10.16)

    g701_rx = snap(j701.pin("10")[0] + 5.08)
    sb.wire(j701.pin("10"), (g701_rx, j701.pin("10")[1]))
    sb.wire(j701.pin("12"), (g701_rx, j701.pin("12")[1]))
    sb.wire((g701_rx, j701.pin("10")[1]), (g701_rx, j701.pin("12")[1]))
    sb.junction((g701_rx, j701.pin("12")[1]))
    sb.gnd((g701_rx, j701.pin("12")[1]), dy=5.08)

    # Multi-mode pinout reference table right beneath J701
    sb.note("2x6 REAR HEADER MULTI-MODE PINOUT:", 281.94, 193.04, size=1.10, bold=True)
    sb.note("P1 DIO0: LA0 | SPI SCK  | I2C SCL | SWCLK (DAP / RV-SWD)", 281.94, 199.0, size=1.02)
    sb.note("P2 DIO1: LA1 | SPI MOSI | I2C SDA | SWDIO (DAP / RV-SWD)", 281.94, 204.5, size=1.02)
    sb.note("P3 DIO2: LA2 | SPI MISO | 1-Wire  | NRST  (Target Reset)", 281.94, 210.0, size=1.02)
    sb.note("P4 DIO3: LA3 | SPI CS#  | AUX     | BOOT0 (WCH ROM ISP)", 281.94, 215.5, size=1.02)
    sb.note("P5 DIO4: LA4 | UART TX  | ISP TX  | Target PA10 RX", 281.94, 221.0, size=1.02)
    sb.note("P6 DIO5: LA5 | UART RX  | ISP RX  | Target PA9 TX", 281.94, 226.5, size=1.02)
    sb.note("P7-8 DIO6/7: LA6-7 | AUX  || P9: VREF_OUT (1.8/3.3/5V) || P10-12: GND", 281.94, 232.0, size=1.02)
    sb.note("Target NB power: use Front V_PWR (5V @ 250mA limit), NOT VREF_OUT!", 281.94, 238.0, size=1.02, bold=True)

    out_path = PROJ_DIR / "07_protected_dio_and_dap.kicad_sch"
    sb.write(out_path)
    print(f"Wrote Page 8 (07_protected_dio_and_dap): {out_path}")


if __name__ == "__main__":
    build_sheet07()
