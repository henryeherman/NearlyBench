#!/usr/bin/env python3
"""Capture Page 4 (03_usb3_and_eth_1500v.kicad_sch) for NearlyBench Rev1.

Sections on A3 Landscape:
  1. USB1 (J301): 24P USB 3.0 SuperSpeed (5 Gbps, 90R diff, 100nF TX AC caps,
     TPD4E02B04 0.33pF ESD, 5.1k Rd, Pin 1 VBUS -> Page 2 reverse-blocking ORing;
     USBHS D+/D- intentionally NC to preserve PB8/PB9 SWD)
  2. J11 (J302): HanRun HR911105A 1.5 kVrms isolated 10/100M RJ45 MagJack
     (100R diff MDIT/MDIR, 100nF center-tap bypass per nanoCH32H417 PHY,
      1nF/2kV Bob Smith isolation cap, PE2/PE3 SW LEDs, >=2.5mm 4L keepout)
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
FP_C0402 = "Capacitor_SMD:C_0402_1005Metric"
FP_C0603 = "Capacitor_SMD:C_0603_1608Metric"
FP_C1206 = "Capacitor_SMD:C_1206_3216Metric"
FP_SMB = "Diode_SMD:D_SMB"
FP_SOD323 = "Diode_SMD:D_SOD-323"


def uid(key: str) -> str:
    return str(uuid.uuid5(uuid.NAMESPACE_URL, f"https://nearlybench.org/rev1/{key}"))


def build_sheet03() -> None:
    sb = SheetBuilder(
        slug="03_usb3_and_eth_1500v",
        title="03 - USB 3.0 (5G) & 1.5kV Isolated 100M ETH",
        page_num=4,
        root_uuid=uid("root"),
        sheet_box_uuid=uid("sheet_box:03_usb3_and_eth_1500v"),
        comment1="USB1 24P USBSS (90R, 0.33pF ESD, SWD-safe) + J11 HR911105A (100R, 1.5kV)",
        comment2="Page 4 of 9 — High-Speed Host Interfaces (USBSS_90R, ETH_100R, HV_ISO_1500V)",
    )

    # =========================================================================
    # SECTION 1: USB1 (J301) 5 Gbps USB 3.0 SuperSpeed Data Port
    # =========================================================================
    sb.section_box(17.78, 17.78, 203.20, 276.86, "1. USB1 (J301) 5 Gbps USB 3.0 SUPERSPEED + 12 Mbps USBFS/wchisp PORT")
    sb.note("USBFS (PA11/PA12) gives reversible USB 2.0 fallback + wchisp ROM ISP; USBHS (PB8/PB9) stays NC for SWD!", 20.32, 24.5, size=1.02)
    sb.note("Pin 1 Safety: USB1_VBUS_5V feeds Page 2 Schottky D104 ONLY (zero host back-feed).", 20.32, 29.0, size=1.08)

    # Place J301 (TYPE-C24PQT, C2681555)
    # Left pins (x-11.43): B1(GND), B2(TX2+), B3(TX2-), B4(VBUS), B5(CC2), B6(D+), B7(D-), B8(SUB2), B9(VBUS), B10(RX1-), B11(RX1+), B12(GND)
    # Right pins (x+11.43): A12(GND), A11(RX2+), A10(RX2-), A9(VBUS), A8(SUB1), A7(D-), A6(D+), A5(CC1), A4(VBUS), A3(TX1-), A2(TX1+), A1(GND)
    # Top/Bot EP shield pins: 25 (x, y-19.05), 3 (x-1.27, y+19.05), 4 (x+1.27, y+19.05)
    j301 = sb.place(
        "nearlybench_lcsc:TYPE-C24PQT", "J301", "USB1_TYPE-C_24P",
        78.74, 101.60, lcsc="C2681555",
        ref_offset=(0.0, -23.5), val_offset=(0.0, 24.5),
    )

    # No-connect unused SBU1/2 and Rev2 flip SuperSpeed lanes TX2/RX2
    for nc_pin in ("B2", "B3", "B8", "A11", "A10", "A8"):
        sb.no_connect(j301.pin(nc_pin))

    # Reversible USB 2.0 Full-Speed + wchisp ROM ISP (A6/B6 = D+, A7/B7 = D-)
    sb.glabel("USB1_FS_DP", j301.pin("B6"), angle=180, dx=-7.62)
    sb.glabel("USB1_FS_DM", j301.pin("B7"), angle=180, dx=-7.62)
    sb.glabel("USB1_FS_DP", j301.pin("A6"), angle=0, dx=7.62)
    sb.glabel("USB1_FS_DM", j301.pin("A7"), angle=0, dx=7.62)

    # Shield EP pins (25 top, 3 & 4 bottom) -> GND
    ep_top = j301.pin("25")
    sb.wire_path([ep_top, (ep_top[0], snap(ep_top[1] - 5.08)), (snap(ep_top[0] - 12.70), snap(ep_top[1] - 5.08))])
    sb.gnd((snap(ep_top[0] - 12.70), snap(ep_top[1] - 5.08)), dy=2.54)
    ep3, ep4 = j301.pin("3"), j301.pin("4")
    sb.wire_path([ep3, (ep3[0], snap(ep3[1] + 5.08)), (ep4[0], snap(ep4[1] + 5.08)), ep4])
    sb.gnd((ep3[0], snap(ep3[1] + 5.08)), dy=5.08)

    # GND pins on J301 (B1, B12 on left; A12, A1 on right)
    for gpin, dx in [("B1", -7.62), ("B12", -7.62), ("A12", 7.62), ("A1", 7.62)]:
        gp = j301.pin(gpin)
        sb.wire(gp, (snap(gp[0] + dx), gp[1]))
        sb.gnd((snap(gp[0] + dx), gp[1]), dy=2.54)

    # CC1 (A5) & CC2 (B5): mandatory 5.1k 1% Rd pull-downs cleanly clear of VBUS/TX1/RX1
    cc2 = j301.pin("B5")
    sb.glabel("USB1_CC2", cc2, angle=180, dx=-25.40)
    cc1 = j301.pin("A5")
    sb.glabel("USB1_CC1", cc1, angle=0, dx=25.40)

    # Place R301/R302 (5.1k Rd) + D301 (SMBJ5.0CA) + C301 cleanly in top-right sub-block of Section 1
    r301 = sb.place("Device:R", "R301", "5.1k 1%", 142.24, 104.14, fp=FP_R0402, lcsc="C25905",
                    ref_offset=(3.5, -1.2), val_offset=(3.5, 1.2))
    sb.glabel("USB1_CC1", r301.pin("1"), angle=180, dx=-2.54)
    sb.gnd(r301.pin("2"), dy=2.54)

    r302 = sb.place("Device:R", "R302", "5.1k 1%", 172.72, 104.14, fp=FP_R0402, lcsc="C25905",
                    ref_offset=(3.5, -1.2), val_offset=(3.5, 1.2))
    sb.glabel("USB1_CC2", r302.pin("1"), angle=180, dx=-2.54)
    sb.gnd(r302.pin("2"), dy=2.54)

    # All 4 VBUS pins (B4, B9 on left; A9, A4 on right) -> USB1_VBUS_5V global rail
    for vp, dx, ang in [("B4", -12.70, 180), ("B9", -12.70, 180), ("A9", 12.70, 0), ("A4", 12.70, 0)]:
        sb.glabel("USB1_VBUS_5V", j301.pin(vp), angle=ang, dx=dx)

    # VBUS protection sub-block (USB1_VBUS_5V TVS D301 SMBJ5.0CA + C301 100nF) cleanly at top-right of Section 1
    vbus5_y = 48.26
    sb.glabel("USB1_VBUS_5V", (134.62, vbus5_y), angle=180)
    sb.wire((134.62, vbus5_y), (172.72, vbus5_y))
    d301 = sb.place("Device:D_TVS", "D301", "SMBJ5.0CA", 152.40, 58.42, rot=270,
                    fp=FP_SMB, lcsc="C78400", ref_offset=(4.2, -1.2), val_offset=(4.2, 1.2))
    sb.wire((152.40, vbus5_y), d301.pin("1"))
    sb.junction((152.40, vbus5_y))
    sb.gnd(d301.pin("2"), dy=2.54)
    c301 = sb.place("Device:C", "C301", "100nF", 172.72, 58.42,
                    fp=FP_C0402, lcsc="C1525", ref_offset=(3.8, -1.2), val_offset=(3.8, 1.2))
    sb.wire((172.72, vbus5_y), c301.pin("1"))
    sb.gnd(c301.pin("2"), dy=2.54)

    # SuperSpeed Lane 1: TX1 passes through C302/C303 AC caps; RX1 connects directly via ESD tap (single net name!)
    sb.glabel("USB1_TX1_P_CONN", j301.pin("A2"), angle=0, dx=12.70)
    sb.glabel("USB1_TX1_N_CONN", j301.pin("A3"), angle=0, dx=12.70)
    sb.glabel("USBSS_RX_P", j301.pin("B11"), angle=180, dx=-12.70)
    sb.glabel("USBSS_RX_N", j301.pin("B10"), angle=180, dx=-12.70)

    # SuperSpeed Signal Integrity Block (U301 TPD4E02B04DQAR 0.33pF ESD + 100nF TX AC Coupling Caps)
    sb.note("5 Gbps SuperSpeed 90-Ohm Diff Pair Path (Match intra-pair skew <0.15mm; ESD stubs <1.5mm):", 20.32, 152.40, size=1.18, bold=True)

    # U301 TPD4E02B04DQAR (USON-10 flow-through: IO1=1, IO2=2, GND=3, IO3=4, IO4=5 on left; NC=10,9,7,6 & GND=8 on right)
    # In flow-through PCB layout, traces pass straight through pins 1->10, 2->9, 4->7, 5->6!
    # In schematic, attach ESD pins 1,2,4,5 directly as zero-stub taps onto the 4 horizontal diff lines!
    u301 = sb.place("nearlybench_lcsc:TPD4E02B04DQAR", "U301", "TPD4E02B04",
                    91.44, 195.58, lcsc="C106794",
                    ref_offset=(0.0, -15.5), val_offset=(0.0, 15.5))
    # GND pins 3 & 8
    sb.wire(u301.pin("3"), (snap(u301.pin("3")[0] - 5.08), u301.pin("3")[1]))
    sb.gnd((snap(u301.pin("3")[0] - 5.08), u301.pin("3")[1]), dy=2.54)
    sb.wire(u301.pin("8"), (snap(u301.pin("8")[0] + 5.08), u301.pin("8")[1]))
    sb.gnd((snap(u301.pin("8")[0] + 5.08), u301.pin("8")[1]), dy=2.54)
    # Flow-through NC pins 10, 9, 7, 6 explicitly marked no_connect (internal flow-through pads)
    for ncp in ("10", "9", "7", "6"):
        sb.no_connect(u301.pin(ncp))

    # 4 clean horizontal 90-ohm diff lines tapping U301 IO1..IO4:
    #   TX1+ -> U301.1 -> C302 (100nF 0402 TX AC cap) -> USBSS_TX_P (MCU Pin 124)
    #   TX1- -> U301.2 -> C303 (100nF 0402 TX AC cap) -> USBSS_TX_N (MCU Pin 123)
    #   RX1+ -> U301.4 -> USBSS_RX_P (MCU Pin 127, AC caps are inside host/cable)
    #   RX1- -> U301.5 -> USBSS_RX_N (MCU Pin 126)
    p_txp = u301.pin("1")  # (80.01, 185.42) -> route UP to y=170.18
    p_txn = u301.pin("2")  # (80.01, 190.50) -> route UP to y=177.80
    p_rxp = u301.pin("4")  # (80.01, 200.66) -> route DOWN to y=213.36
    p_rxn = u301.pin("5")  # (80.01, 205.74) -> route DOWN to y=220.98

    # TX+ line at y=167.64 (strictly above U301!)
    y_txp, y_txn = 167.64, 177.80
    y_rxp, y_rxn = 215.90, 226.06

    # TX1+ with C302 100nF AC cap
    sb.glabel("USB1_TX1_P_CONN", (53.34, y_txp), angle=180)
    c302 = sb.place("Device:C", "C302", "100nF 0402", 129.54, y_txp, rot=90,
                    fp=FP_C0402, lcsc="C1525", ref_offset=(0.0, -2.8), val_offset=(0.0, 2.8))
    sb.wire((53.34, y_txp), c302.pin("1"))
    sb.wire_path([p_txp, (68.58, p_txp[1]), (68.58, y_txp)])
    sb.junction((68.58, y_txp))
    sb.glabel("USBSS_TX_P", c302.pin("2"), angle=0, dx=25.40)

    # TX1- with C303 100nF AC cap
    sb.glabel("USB1_TX1_N_CONN", (53.34, y_txn), angle=180)
    c303 = sb.place("Device:C", "C303", "100nF 0402", 129.54, y_txn, rot=90,
                    fp=FP_C0402, lcsc="C1525", ref_offset=(0.0, -2.8), val_offset=(0.0, 2.8))
    sb.wire((53.34, y_txn), c303.pin("1"))
    sb.wire_path([p_txn, (73.66, p_txn[1]), (73.66, y_txn)])
    sb.junction((73.66, y_txn))
    sb.glabel("USBSS_TX_N", c303.pin("2"), angle=0, dx=25.40)

    # RX1+ direct through ESD tap (single net USBSS_RX_P — zero duplicate net names!)
    sb.wire_path([p_rxp, (73.66, p_rxp[1]), (73.66, y_rxp), (158.75, y_rxp)])
    sb.glabel("USBSS_RX_P", (158.75, y_rxp), angle=0)

    # RX1- direct through ESD tap (single net USBSS_RX_N)
    sb.wire_path([p_rxn, (68.58, p_rxn[1]), (68.58, y_rxn), (158.75, y_rxn)])
    sb.glabel("USBSS_RX_N", (158.75, y_rxn), angle=0)

    # USB 2.0 Full-Speed (12 Mbps) Fallback & wchisp ROM ISP (PA11/PA12): 22R series + ESD
    sb.note("12 Mbps USBFS Fallback & wchisp ROM ISP (90R diff, PA11/PA12 — reversible Type-C!):", 20.32, 236.22, size=1.06, bold=True)
    for fy, dx_esd, src_n, dst_n, r_ref, d_ref in [
        (246.38, 71.12, "USB1_FS_DP", "USBFS_DP", "R307", "D302"),
        (261.62, 86.36, "USB1_FS_DM", "USBFS_DM", "R308", "D303"),
    ]:
        sb.glabel(src_n, (53.34, fy), angle=180)
        rr = sb.place("Device:R", r_ref, "22R", 111.76, fy, rot=90, fp=FP_R0402, lcsc="C25092",
                      ref_offset=(0.0, -2.5), val_offset=(0.0, 2.5))
        sb.wire((53.34, fy), rr.pin("1"))
        sb.glabel(dst_n, rr.pin("2"), angle=0, dx=25.40)
        dd = sb.place("Device:D_TVS", d_ref, "ESD_5V", dx_esd, snap(fy + 6.35), rot=270,
                      fp=FP_SOD323, lcsc="C383211", ref_offset=(7.5, -1.2), val_offset=(7.5, 1.2))
        sb.wire((dd.x, fy), dd.pin("1"))
        sb.junction((dd.x, fy))
        sb.wire(dd.pin("2"), (snap(dd.pin("2")[0] + 2.54), dd.pin("2")[1]))
        sb._pwr_idx += 1
        sb.place("power:GND", f"#PWR04{sb._pwr_idx:02d}", "GND",
                 snap(dd.pin("2")[0] + 2.54), dd.pin("2")[1],
                 rot=90, fp="", hide_ref=True, hide_val=True)

    # =========================================================================
    # SECTION 2: J11 (J302) HR911105A 1.5 kVrms Isolated 10/100M Ethernet
    # =========================================================================
    sb.section_box(208.28, 17.78, 401.32, 243.84, "2. J11 (J302) HR911105A 1.5 kVrms ISOLATED 10/100M ETHERNET (100R DIFF)")
    sb.note("Proven nanoCH32H417 PHY topology: internal 50R term + 100nF center-tap bypass.", 210.82, 24.5, size=1.12)
    sb.note("SI-01 Rule: Route MDIT/MDIR away from PC0 (HSADC0); keep >=2.5mm 4L iso gap.", 210.82, 29.0, size=1.12)

    # Place J302 (HR911105A_C12074, C12074)
    # Left pins (x-27.94): 6(RD-), 5(RCT), 3(RD+), 2(TD-), 4(TCT), 1(TD+), 7(NC), 8(CHSGND), 9(G_A), 10(G_K), 12(Y_A), 11(Y_K)
    # Right pins (x+27.94): SH1, SH2
    j302 = sb.place(
        "nearlybench_lcsc:HR911105A_C12074", "J302", "J11_HR911105A",
        317.50, 109.22, lcsc="C12074",
        ref_offset=(0.0, -24.5), val_offset=(0.0, 26.5),
    )

    # 100-Ohm Diff Pairs -> MCU Pins 12-15 (ETH_MDIR_N/P, ETH_MDIT_N/P)
    sb.glabel("ETH_MDIR_N", j302.pin("6"), angle=180, dx=-38.10)
    sb.glabel("ETH_MDIR_P", j302.pin("3"), angle=180, dx=-38.10)
    sb.glabel("ETH_MDIT_N", j302.pin("2"), angle=180, dx=-38.10)
    sb.glabel("ETH_MDIT_P", j302.pin("1"), angle=180, dx=-38.10)

    # Center-tap bypass capacitors C304 (RCT Pin 5) & C305 (TCT Pin 4) -> 100nF to GND
    # Route cleanly left past the differential labels? No! Put C304 & C305 at x=269.24 (between pin and label?
    # Better: route Pin 5 UP-LEFT to y=81.28 above RD-, and Pin 4 cleanly to x=274.32 between TD- and TD+?
    # Even cleaner: place C304 & C305 right below/above via labeled nets ETH_RCT & ETH_TCT so ZERO wire crossings!)
    sb.glabel("ETH_RCT", j302.pin("5"), angle=180, dx=-12.70)
    sb.glabel("ETH_TCT", j302.pin("4"), angle=180, dx=-12.70)

    # Center-tap 100nF bypass sub-block cleanly at top-left of Section 2 (y=48.26)
    sb.note("PHY Center-Tap AC Bypass (match nanoCH32H417):", 213.36, 40.64, size=1.15, bold=True)
    for cx, net, cref in [(236.22, "ETH_RCT", "C304"), (269.24, "ETH_TCT", "C305")]:
        cc = sb.place("Device:C", cref, "100nF", cx, 55.88, fp=FP_C0402, lcsc="C1525",
                      ref_offset=(3.8, -1.2), val_offset=(3.8, 1.2))
        sb.glabel(net, cc.pin("1"), angle=180, dx=-5.08)
        sb.gnd(cc.pin("2"), dy=2.54)

    # Pin 7 NC
    sb.no_connect(j302.pin("7"))

    # Pin 8 (CHSGND) + SH1 + SH2 -> isolated net ETH_CHASSIS_ISO -> 1nF/2kV Bob Smith cap C306 -> GND!
    sb.glabel("ETH_CHASSIS_ISO", j302.pin("8"), angle=180, dx=-12.70)
    sb.wire(j302.pin("SH1"), j302.pin("SH2"))
    sb.glabel("ETH_CHASSIS_ISO", j302.pin("SH1"), angle=0, dx=10.16)

    # Bob Smith 1.5 kVrms Isolation Barrier sub-block at bottom-right of Section 2
    sb.note("1.5 kVrms Isolation Barrier (HV_ISO_1500V: >=2.5mm 4L copper keepout):", 213.36, 175.26, size=1.18, bold=True, rgb="170 30 30 1")
    c306 = sb.place("Device:C", "C306", "1nF 2kV (1206)", 294.64, 193.04, rot=90,
                    fp=FP_C1206, lcsc="C9196", ref_offset=(0.0, -3.2), val_offset=(0.0, 3.2))
    sb.glabel("ETH_CHASSIS_ISO", c306.pin("1"), angle=180, dx=-12.70)
    sb.wire(c306.pin("2"), (312.42, 193.04))
    sb.gnd((312.42, 193.04), dy=5.08)

    # Draw dashed red 1.5kV isolation barrier line through C306
    sb.elements.append(f"""  (polyline
    (pts (xy 294.64 180.34) (xy 294.64 205.74))
    (stroke (width 0.40) (type dash) (color 190 30 30 1))
    (uuid "{sb._uid('isoline')}")
  )""")
    sb.note("CABLE SIDE (FLOATING)", 246.38, 206.50, size=1.10, bold=True, rgb="170 30 30 1")
    sb.note("BOARD GND", 317.50, 206.50, size=1.10, bold=True, rgb="30 70 140 1")

    # Software-Driven Ethernet Status LEDs on PE2/PE3 (moved off PF0/PF2 to keep UHSIF 100% free!)
    # J302 pins: 9=Green Anode, 10=Green Cathode; 12=Yellow Anode, 11=Yellow Cathode
    r305 = sb.place("Device:R", "R305", "1k", 264.16, j302.pin("9")[1], rot=90,
                    fp=FP_R0402, lcsc="C11702", ref_offset=(0.0, -2.6), val_offset=(0.0, 2.6))
    sb.wire(j302.pin("9"), r305.pin("2"))
    sb.glabel("3V3_DIG", r305.pin("1"), angle=180, dx=-5.08)
    sb.glabel("ETH_LED_LINK", j302.pin("10"), angle=180, dx=-27.94)

    r306 = sb.place("Device:R", "R306", "1k", 264.16, j302.pin("12")[1], rot=90,
                    fp=FP_R0402, lcsc="C11702", ref_offset=(0.0, -2.6), val_offset=(0.0, 2.6))
    sb.wire(j302.pin("12"), r306.pin("2"))
    sb.glabel("3V3_DIG", r306.pin("1"), angle=180, dx=-5.08)
    sb.glabel("ETH_LED_ACT", j302.pin("11"), angle=180, dx=-27.94)

    sb.note("LEDs moved off PF0/PF2 -> PE2/PE3 (software-driven in ch32h417_eth.c)", 213.36, 223.52, size=1.12)
    sb.note("so PF0-PF2 stay 100% unloaded for Rev2 125 MHz 16-bit UHSIF expansion.", 213.36, 229.00, size=1.12)
    sb.note("Leave RJ45 shell isolated from aluminum case via rear FR4 end-plate cutout.", 213.36, 234.50, size=1.12)

    out_path = PROJ_DIR / "03_usb3_and_eth_1500v.kicad_sch"
    sb.write(out_path)
    print(f"Wrote Page 4 (03_usb3_and_eth_1500v): {out_path}")


if __name__ == "__main__":
    build_sheet03()
