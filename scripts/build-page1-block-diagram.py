#!/usr/bin/env python3
"""Generate Page 1 (nearlybench_rev1.kicad_sch) as a clean, publication-grade
System Block Diagram & Power Distribution Tree in native KiCad 9 format.

Only writes nearlybench_rev1.kicad_sch (never overwrites sub-sheets 01..08).
"""

from __future__ import annotations

import uuid
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
PROJ_DIR = ROOT / "hardware" / "kicad" / "nearlybench_rev1"


def uid(key: str) -> str:
    return str(uuid.uuid5(uuid.NAMESPACE_URL, f"https://nearlybench.org/rev1/{key}"))


def rect(x1: float, y1: float, x2: float, y2: float, width: float = 0.25,
         stroke_rgb: str = "40 70 120 1", fill_rgb: str = "248 250 255 1",
         style: str = "solid", key: str = "") -> str:
    return f"""  (rectangle
    (start {x1:.2f} {y1:.2f})
    (end {x2:.2f} {y2:.2f})
    (stroke (width {width:.3f}) (type {style}) (color {stroke_rgb}))
    (fill (type color) (color {fill_rgb}))
    (uuid "{uid('rect:' + key)}")
  )"""


def line(pts: list[tuple[float, float]], width: float = 0.35,
         rgb: str = "30 60 120 1", style: str = "solid", key: str = "") -> str:
    pts_str = " ".join(f"(xy {x:.2f} {y:.2f})" for x, y in pts)
    return f"""  (polyline
    (pts {pts_str})
    (stroke (width {width:.3f}) (type {style}) (color {rgb}))
    (uuid "{uid('line:' + key)}")
  )"""


def arrow_right(x1: float, y: float, x2: float, width: float = 0.45,
                rgb: str = "30 60 120 1", key: str = "", bidir: bool = False) -> str:
    parts = [line([(x1, y), (x2, y)], width=width, rgb=rgb, key=key + "_shaft")]
    # Right arrowhead
    parts.append(line([(x2 - 2.0, y - 1.1), (x2, y), (x2 - 2.0, y + 1.1)],
                      width=width, rgb=rgb, key=key + "_rh"))
    if bidir:
        parts.append(line([(x1 + 2.0, y - 1.1), (x1, y), (x1 + 2.0, y + 1.1)],
                          width=width, rgb=rgb, key=key + "_lh"))
    return "\n".join(parts)


def text(s: str, x: float, y: float, size: float = 1.4, bold: bool = False,
         justify: str = "left", rgb: str = "20 30 50 1", key: str = "") -> str:
    b = " (bold yes)" if bold else ""
    j = "" if justify == "center" else f" (justify {justify})"
    esc = s.replace("\\", "\\\\").replace('"', '\\"')
    return f"""  (text "{esc}"
    (exclude_from_sim no)
    (at {x:.2f} {y:.2f} 0)
    (effects (font (size {size:.2f} {size:.2f}){b} (color {rgb})){j})
    (uuid "{uid('txt:' + key)}")
  )"""


def sheet_box(slug: str, sheetname: str, page_num: int,
              x: float, y: float, w: float, h: float,
              fill_rgb: str, bullets: list[str], root_uuid: str) -> str:
    su = uid(f"sheet_box:{slug}")
    out = [
        f"""  (sheet
    (at {x:.2f} {y:.2f})
    (size {w:.2f} {h:.2f})
    (exclude_from_sim no)
    (in_bom yes)
    (on_board yes)
    (dnp no)
    (fields_autoplaced yes)
    (stroke (width 0.30) (type solid) (color 40 65 110 1))
    (fill (color {fill_rgb}))
    (uuid "{su}")
    (property "Sheetname" "{sheetname}"
      (at {x + 1.5:.2f} {y - 1.2:.2f} 0)
      (effects (font (size 1.65 1.65) (bold yes) (color 15 35 80 1)) (justify left bottom))
    )
    (property "Sheetfile" "{slug}.kicad_sch"
      (at {x + w - 1.5:.2f} {y + h + 0.8:.2f} 0)
      (effects (font (size 1.05 1.05) (color 95 105 125 1)) (justify right top))
    )
    (instances
      (project "nearlybench_rev1"
        (path "/{root_uuid}/{su}"
          (page "{page_num}")
        )
      )
    )
  )"""
    ]
    # Add clean bullet summary inside the sheet box
    n = len(bullets)
    step = min(4.2, (h - 4.0) / max(n, 1))
    start_y = y + (h - (n - 1) * step) / 2.0
    for i, b in enumerate(bullets):
        out.append(text(b, x + 2.8, start_y + i * step, size=1.25,
                        rgb="35 45 65 1", key=f"{slug}_b{i}"))
    return "\n".join(out)


def build_page1() -> str:
    root_uuid = uid("root")
    elems: list[str] = []

    # Top title banner
    elems.append(rect(18, 14, 402, 23, width=0.30,
                      stroke_rgb="25 55 115 1", fill_rgb="232 240 255 1", key="banner"))
    elems.append(text(
        "NEARLYBENCH REV1 — SYSTEM ARCHITECTURE BLOCK DIAGRAM & POWER TREE (WCH CH32H417QEU6 POR | $30.00 QTY 25 BOM)",
        210, 18.6, size=2.3, bold=True, justify="center", rgb="15 35 85 1", key="banner_txt"
    ))

    # --- SECTION 1: 8 HIERARCHICAL SUBSYSTEM BLOCKS (y = 28..178) ---
    # Left column: Power/PD (Sheet 01) and USB3/ETH (Sheet 03)
    elems.append(sheet_box(
        "01_power_pd_and_rails", "P2: 01 Power Entry, USB-C PD & Rails", 2,
        20, 32, 92, 60, "255 248 232 1",
        [
            "• J3 16P USB-C PD 3.1 + PPS (HUSB238A @ 0x42)",
            "• SMBJ24CA TVS + AO3401A RC Soft-Start",
            "• USB1 VBUS Reverse-Blocking ORing",
            "• PC4/PC5 11:1 VBUS_5V & VBUS_PD Sense",
            "• MP2315GJ 5V_DIG / 3V3_DIG Bucks",
            "• LP5907-3.3 + Ferrite -> 3V3_ANA (SI-01)",
            "• Switchable VREF_OUT (1.8/3.3/5.0V/0V)",
        ],
        root_uuid,
    ))

    elems.append(sheet_box(
        "03_usb3_and_eth_1500v", "P4: 03 USB 3.0 (5G) & 1.5kV ETH", 4,
        20, 108, 92, 58, "232 248 255 1",
        [
            "• USB1: 5G USBSS + 12M USBFS/wchisp (PA11/12)",
            "• 90R Diff SSTX/SSRX + 100nF TX AC Caps",
            "• USBHS NC (PB8/PB9 SWD Live) + SW203 BOOT",
            "• J11 HR911105A 1.5kV 10/100M MagJack",
            "• 100R Diff + 49.9R + 1nF/2kV Bob Smith",
            "• PE2/PE3 SW LEDs | >=2.5mm Keepout",
        ],
        root_uuid,
    ))

    # Center column: MCU Core, Clocks, QSPI, Service & Auto-Flasher (Sheet 02)
    elems.append(sheet_box(
        "02_mcu_clocks_qspi_sd", "P3: 02 MCU Core, QSPI, J_PROG & J_SD", 3,
        148, 38, 98, 122, "235 242 255 1",
        [
            "• U1: WCH CH32H417QEU6 (QFN-128 + EP)",
            "• Dual RISC-V: V5F 480MHz + V3F 120MHz",
            "• 25.000 MHz +/-50ppm HSE + 32.768 kHz",
            "• 95/104 Signals Mapped (0 Conflicts)",
            "• W25Q64JVSSIQ 8MB QSPI Flash (C179171)",
            "   - USB MSC Staging + OTP FRU/Cal Regs",
            "• J_PROG (DNP 2x4 2.54mm Staggered Pogo)",
            "   - PB8/9 SWD + NRST + BOOT0 + USART1",
            "• J_SD (DNP TF-01A MicroSD on SPI3)",
            "   - PE15 CS_SD# + PC13 CD (Auto-Flasher)",
            "• Dedicated 3V3_ANA/VREFP Decoupling",
        ],
        root_uuid,
    ))

    # Right column: 5 Instrument & Expansion Subsystems (stacked cleanly)
    elems.append(sheet_box(
        "04_scope_afe_and_bist_mux", "P5: 04 Scope AFE & 8:1 BIST/Cal Mux", 5,
        286, 30, 114, 24, "235 252 238 1",
        [
            "• CH1/CH2 BNC -> 1M||15pF -> OPA2350 -> Post-Buf 74HC4051",
            "• ADC1/2 (PA6/7) + 20MSPS HSADC0 (PC0) | REF3025 + PA8 Step",
        ],
        root_uuid,
    ))

    elems.append(sheet_box(
        "05_awg_and_dmm", "P6: 05 Dual AWG & +-30V DMM", 6,
        286, 61, 114, 24, "235 252 238 1",
        [
            "• DAC1/2 -> 250kHz LPF -> LMH6643 -> 50R >=1W -> AWG1/2 BNC",
            "• +-30V DMM + 220R PTC + BAT54S Clamp + 100R/10k/100k Cal",
        ],
        root_uuid,
    ))

    elems.append(sheet_box(
        "06_prog_psu_and_thermal", "P7: 06 Programmable PSU & Thermal", 7,
        286, 92, 114, 24, "255 240 240 1",
        [
            "• V_PWR 3A + MCP4251 + LM74700 Ideal Diode + SMBJ18CA",
            "• -12V + OPA2544 +-10V | 3x INA219/226 + TMP102 + PE0/1 Loads",
        ],
        root_uuid,
    ))

    elems.append(sheet_box(
        "07_protected_dio_and_dap", "P8: 07 Protected DIO 0-7 & DAP/Cloner", 8,
        286, 123, 114, 24, "246 238 255 1",
        [
            "• 8x SN74LVC1T45 (1.65-5.5V, DIR0..7, VREF=0V I_off Hi-Z)",
            "• AO3401A 4.7k PUs + 100k PDs + 8x 220R PTC + 4x BAT54S + 2x6",
        ],
        root_uuid,
    ))

    elems.append(sheet_box(
        "08_ext_adc_uhsif_dnp", "P9: 08 Rev2 16-bit UHSIF ADC (DNP)", 9,
        286, 154, 114, 20, "244 244 246 1",
        [
            "• DNP 50-mil 2x14: 16b UHSIF + PD9 CLK (22R) + SPI3 + 0R Taps",
        ],
        root_uuid,
    ))

    # --- INTER-BLOCK SIGNAL ARROWS & BUS LABELS ---
    # 01 -> 02
    elems.append(arrow_right(112, 54, 148, rgb="180 95 10 1", key="b_01_02_a", bidir=True))
    elems.append(text("PD IRQ (PB3) + I2C", 130, 51.5, size=1.15, justify="center", rgb="150 75 5 1", key="l_01_02_a"))
    elems.append(arrow_right(112, 72, 148, rgb="180 95 10 1", key="b_01_02_b"))
    elems.append(text("3V3_DIG / 3V3_ANA", 130, 69.5, size=1.15, justify="center", rgb="150 75 5 1", key="l_01_02_b"))
    elems.append(text("VBUS_ADC (PC4/5)", 130, 75.5, size=1.10, justify="center", rgb="150 75 5 1", key="l_01_02_c"))

    # 03 <-> 02
    elems.append(arrow_right(112, 126, 148, rgb="15 110 155 1", key="b_03_02_a", bidir=True))
    elems.append(text("USBSS 90R (5Gbps)", 130, 123.5, size=1.15, justify="center", rgb="10 90 130 1", key="l_03_02_a"))
    elems.append(arrow_right(112, 144, 148, rgb="15 110 155 1", key="b_03_02_b", bidir=True))
    elems.append(text("ETH 100R (MDIT/R)", 130, 141.5, size=1.15, justify="center", rgb="10 90 130 1", key="l_03_02_b"))
    elems.append(text("LEDs (PE2/PE3)", 130, 147.5, size=1.10, justify="center", rgb="10 90 130 1", key="l_03_02_c"))

    # 02 <-> 04..08
    elems.append(arrow_right(246, 44, 286, rgb="25 120 55 1", key="b_02_04", bidir=True))
    elems.append(text("ADC1/2, HSADC0(PC0)", 266, 41.5, size=1.10, justify="center", rgb="20 100 45 1", key="l_02_04a"))
    elems.append(text("PA8 Step, Mux Ctrl", 266, 47.0, size=1.05, justify="center", rgb="20 100 45 1", key="l_02_04b"))

    elems.append(arrow_right(246, 73, 286, rgb="25 120 55 1", key="b_02_05", bidir=True))
    elems.append(text("DAC1/2 (PA4/5)", 266, 70.5, size=1.10, justify="center", rgb="20 100 45 1", key="l_02_05a"))
    elems.append(text("DMM_ADC (PA3)", 266, 76.0, size=1.05, justify="center", rgb="20 100 45 1", key="l_02_05b"))

    elems.append(arrow_right(246, 104, 286, rgb="175 45 45 1", key="b_02_06", bidir=True))
    elems.append(text("I2C (INA+TMP102)", 266, 101.5, size=1.10, justify="center", rgb="150 35 35 1", key="l_02_06a"))
    elems.append(text("SPI3 + PE0/PE1", 266, 107.0, size=1.05, justify="center", rgb="150 35 35 1", key="l_02_06b"))

    elems.append(arrow_right(246, 135, 286, rgb="110 45 160 1", key="b_02_07", bidir=True))
    elems.append(text("DIO0-7 (PD0-7)", 266, 132.5, size=1.10, justify="center", rgb="90 35 140 1", key="l_02_07a"))
    elems.append(text("DIR0-7 + PE6 PU#", 266, 138.0, size=1.05, justify="center", rgb="90 35 140 1", key="l_02_07b"))

    # Tap down from MCU bottom-right to Sheet 08 (y=164)
    elems.append(line([(246, 154), (256, 154), (256, 164), (286, 164)], width=0.40,
                      rgb="90 95 110 1", style="dash", key="b_02_08"))
    elems.append(line([(284, 162.9), (286, 164), (284, 165.1)], width=0.40,
                      rgb="90 95 110 1", key="b_02_08_h"))
    elems.append(text("16b UHSIF + PD9 (DNP)", 271, 161.5, size=1.05, justify="center",
                      rgb="80 85 100 1", key="l_02_08"))

    # --- SECTION 2 (BOTTOM-LEFT): VISUAL POWER DISTRIBUTION TREE (x=20..274, y=182..276) ---
    elems.append(rect(20, 182, 274, 276, width=0.30,
                      stroke_rgb="160 85 10 1", fill_rgb="255 252 245 1", key="pwr_frame"))
    elems.append(text("POWER DISTRIBUTION TREE (CLASS II USB-C PD FLOATING + 5V USB REDUCED MODE)",
                      24, 186.5, size=1.6, bold=True, rgb="145 70 5 1", key="pwr_title"))

    # Input boxes
    elems.append(rect(25, 194, 79, 218, width=0.25, stroke_rgb="180 95 10 1", fill_rgb="255 242 215 1", key="pw_j3"))
    elems.append(text("J3 USB-C PD Sink", 52, 200, size=1.3, bold=True, justify="center", rgb="120 60 0 1", key="pw_j3_1"))
    elems.append(text("5 / 9 / 12 / 15 / 20V", 52, 205, size=1.15, justify="center", rgb="80 50 10 1", key="pw_j3_2"))
    elems.append(text("Class II 30-65W Brick", 52, 210, size=1.10, justify="center", rgb="80 50 10 1", key="pw_j3_3"))
    elems.append(text("(User-Supplied)", 52, 214.5, size=1.05, justify="center", rgb="110 70 20 1", key="pw_j3_4"))

    elems.append(rect(25, 228, 79, 250, width=0.25, stroke_rgb="20 110 155 1", fill_rgb="230 245 255 1", key="pw_u1"))
    elems.append(text("USB1 5V Host VBUS", 52, 234, size=1.3, bold=True, justify="center", rgb="15 80 120 1", key="pw_u1_1"))
    elems.append(text("Reverse-Blocked ORing", 52, 239.5, size=1.15, justify="center", rgb="25 75 105 1", key="pw_u1_2"))
    elems.append(text("5V Reduced Mode Only", 52, 245, size=1.10, justify="center", rgb="25 75 105 1", key="pw_u1_3"))

    # Protection + Primary Bus
    elems.append(rect(91, 194, 146, 222, width=0.25, stroke_rgb="180 60 20 1", fill_rgb="255 238 230 1", key="pw_prot"))
    elems.append(text("VBUS_MAIN (5-20V)", 118.5, 200, size=1.3, bold=True, justify="center", rgb="140 35 10 1", key="pw_pr_1"))
    elems.append(text("SMBJ24CA + AO3401A", 118.5, 205.5, size=1.15, justify="center", rgb="90 35 15 1", key="pw_pr_2"))
    elems.append(text("Soft-Start Inrush Limit", 118.5, 211, size=1.10, justify="center", rgb="90 35 15 1", key="pw_pr_3"))
    elems.append(text("PC4/PC5 11:1 ADC Sense", 118.5, 216.5, size=1.10, justify="center", rgb="90 35 15 1", key="pw_pr_4"))

    elems.append(rect(91, 232, 146, 268, width=0.25, stroke_rgb="40 80 150 1", fill_rgb="235 243 255 1", key="pw_dig"))
    elems.append(text("Logic & Analog Rails", 118.5, 238, size=1.3, bold=True, justify="center", rgb="20 50 110 1", key="pw_dg_1"))
    elems.append(text("MP2315GJ -> 5V_DIG", 118.5, 244, size=1.15, justify="center", rgb="30 50 90 1", key="pw_dg_2"))
    elems.append(text("MP2315GJ -> 3V3_DIG", 118.5, 249.5, size=1.15, justify="center", rgb="30 50 90 1", key="pw_dg_3"))
    elems.append(text("LP5907 + FB -> 3V3_ANA", 118.5, 255.5, size=1.15, bold=True, justify="center", rgb="20 95 45 1", key="pw_dg_4"))
    elems.append(text("(Isolated VDDA/VREFP)", 118.5, 261.5, size=1.05, justify="center", rgb="20 95 45 1", key="pw_dg_5"))

    # Output rail boxes (right column of power tree)
    elems.append(rect(162, 193, 268, 211, width=0.25, stroke_rgb="175 45 45 1", fill_rgb="255 240 240 1", key="pw_vpwr"))
    elems.append(text("V_PWR: 0.8-18V @ 3A (TPS54302 + MCP4251 + INA226)", 215, 199, size=1.20, bold=True, justify="center", rgb="140 25 25 1", key="pw_vp1"))
    elems.append(text("LM74700-Q1 Ideal Diode (Back-to-Back N-FETs) + SMBJ18CA + 10R Pulse", 215, 205.5, size=1.10, justify="center", rgb="100 30 30 1", key="pw_vp2"))

    elems.append(rect(162, 216, 268, 234, width=0.25, stroke_rgb="175 45 45 1", fill_rgb="255 240 240 1", key="pw_bipolar"))
    elems.append(text("V+ / V-: +-10V @ 300mA (TPS5430 -12V + OPA2544T + 2x INA)", 215, 222, size=1.20, bold=True, justify="center", rgb="140 25 25 1", key="pw_bp1"))
    elems.append(text("SMBJ12CA Clamps + TMP102 (0x48) Thermal Derating + 100R Load", 215, 228.5, size=1.10, justify="center", rgb="100 30 30 1", key="pw_bp2"))

    elems.append(rect(162, 239, 268, 255, width=0.25, stroke_rgb="25 120 55 1", fill_rgb="235 252 238 1", key="pw_ana"))
    elems.append(text("Analog AFE / AWG: +-5V & 3V3_ANA (REF3025 2.500V)", 215, 244.5, size=1.20, bold=True, justify="center", rgb="20 95 45 1", key="pw_an1"))
    elems.append(text("OPA2350 Scope Buffers, LMH6643 AWG, HSADC0/ADC1/ADC2", 215, 250.5, size=1.10, justify="center", rgb="30 80 45 1", key="pw_an2"))

    elems.append(rect(162, 260, 268, 272, width=0.25, stroke_rgb="110 45 160 1", fill_rgb="246 238 255 1", key="pw_vref"))
    elems.append(text("VREF_OUT: 1.8V / 3.3V / 5.0V / 0V (I_off Hi-Z for DIO0-7 BIST)", 215, 266.2, size=1.18, bold=True, justify="center", rgb="85 30 135 1", key="pw_vr1"))

    # Power tree arrows
    elems.append(arrow_right(79, 206, 91, rgb="180 95 10 1", key="pa_j3"))
    elems.append(arrow_right(79, 239, 91, rgb="20 110 155 1", key="pa_u1"))
    elems.append(line([(118.5, 222), (118.5, 232)], width=0.45, rgb="180 60 20 1", key="pa_down"))
    elems.append(line([(117.4, 230.0), (118.5, 232.0), (119.6, 230.0)], width=0.45, rgb="180 60 20 1", key="pa_down_h"))
    elems.append(arrow_right(146, 202, 162, rgb="175 45 45 1", key="pa_vpwr"))
    elems.append(line([(153, 202), (153, 225), (162, 225)], width=0.40, rgb="175 45 45 1", key="pa_bp"))
    elems.append(line([(160.0, 223.9), (162.0, 225.0), (160.0, 226.1)], width=0.40, rgb="175 45 45 1", key="pa_bp_h"))
    elems.append(arrow_right(146, 247, 162, rgb="25 120 55 1", key="pa_ana"))
    elems.append(line([(153, 247), (153, 266), (162, 266)], width=0.40, rgb="110 45 160 1", key="pa_vr"))
    elems.append(line([(160.0, 264.9), (162.0, 266.0), (160.0, 267.1)], width=0.40, rgb="110 45 160 1", key="pa_vr_h"))

    # --- SECTION 3 (BOTTOM-RIGHT, ABOVE TITLE BLOCK): SAFETY & ASSEMBLY VARIANTS ---
    elems.append(rect(286, 182, 400, 244, width=0.30,
                      stroke_rgb="50 70 110 1", fill_rgb="248 250 255 1", key="notes_frame"))
    elems.append(text("REV1 HARDWARE RULES & VARIANTS", 290, 186.5, size=1.55, bold=True, rgb="20 45 95 1", key="notes_title"))
    notes = [
        "1. SI-01: Never tie 3V3_ANA/VREFP to 3V3_DIG; guard PC0.",
        "2. USB1 Pin 1 VBUS reverse-blocked (zero host back-feed).",
        "3. J11 HR911105A >=2.5mm 4L keepout (1.5kVrms floating).",
        "4. PE1 10R load MUST be AC-coupled RC one-shot (<=50ms).",
        "5. Thermal pads: OPA2544T & V_PWR buck -> Al enclosure.",
        "6. Student BOM ($30.00): J_PROG, J_SD, J_EXT_ADC = DNP.",
        "7. Master Auto-Flasher: Populate J_SD (TF-01A, +$0.35).",
        "8. Rev2/Pro: Populate J_EXT_ADC (50-mil 2x14 16b UHSIF).",
        "9. OTP FRU & Golden Cal: W25Q64 SecReg #1/#2 (0x1000/2000).",
    ]
    for i, n in enumerate(notes):
        elems.append(text(n, 290, 192.5 + i * 5.6, size=1.18, rgb="35 45 65 1", key=f"note_{i}"))

    sch = f"""(kicad_sch
  (version 20250114)
  (generator "nearlybench_page1")
  (generator_version "1.0")
  (uuid "{root_uuid}")
  (paper "A3")
  (title_block
    (title "NearlyBench Rev1 - Block Diagram & Power Tree")
    (date "2027-01-01")
    (rev "Rev1.0")
    (company "NearlyBench Open Hardware")
    (comment 1 "POR MCU: WCH CH32H417QEU6 (QFN-128) | 25 MHz HSE | $30.00 Qty 25 BOM")
    (comment 2 "1.5 kVrms Isolated 100M Ethernet (J11) + 5 Gbps USBSS (USB1) + USB-C PD (J3)")
    (comment 3 "Page 1 of 9 — Master Block Diagram (Pages 2-9: Individual Subsystems)")
  )
  (lib_symbols)
{chr(10).join(elems)}
  (sheet_instances
    (path "/"
      (page "1")
    )
  )
)
"""
    return sch


def main() -> None:
    out = PROJ_DIR / "nearlybench_rev1.kicad_sch"
    out.write_text(build_page1())
    print(f"Wrote Page 1 Block Diagram & Power Tree: {out}")


if __name__ == "__main__":
    main()
