#!/usr/bin/env python3
"""Capture Page 9 (08_ext_adc_uhsif_dnp.kicad_sch) for NearlyBench Rev1.

Sections on A3 Landscape:
  1. DNP 50-Mil (1.27 mm) 2x14 Rev2/Pro External ADC Mezzanine Header (J801 / J_EXT_ADC):
     - Audited conflict-free 16-bit 125 MHz UHSIF slice {PD10-15, PF0-2, PC6-9, PA13-15}
     - PD9 UHSIF_CLK (CLKREMAP3, never PC0!) through R801 (22R DNP series damping near U1)
     - PB10 UHSIF_WR_RDY (PINREMAP0), SPI3 (PC10/PC12/PE11), 3V3_DIG & 4 interleaved GNDs
  2. Zero-Stub-Capacitance Post-OPA2350 Analog Taps (R802/R803 0R DNP <2mm from U401)
     & DNP Local Decoupling (C801 100nF DNP) — $0.00 Rev1 BOM!
  3. Rev2/Pro High-Speed External ADC Mezzanine Architecture & Firmware Bring-Up Checklist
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
FP_EXT_ADC = "nearlybench_custom:J_EXT_ADC_2x14_1.27mm_DNP"


def uid(key: str) -> str:
    return str(uuid.uuid5(uuid.NAMESPACE_URL, f"https://nearlybench.org/rev1/{key}"))


def build_sheet08() -> None:
    sb = SheetBuilder(
        slug="08_ext_adc_uhsif_dnp",
        title="08 - Rev2/Pro 16-Bit UHSIF External ADC Expansion (DNP)",
        page_num=9,
        root_uuid=uid("root"),
        sheet_box_uuid=uid("sheet_box:08_ext_adc_uhsif_dnp"),
        comment1="DNP 50-mil 2x14 J_EXT_ADC ($0 Rev1 BOM) | 16-bit 125MHz UHSIF + PD9 CLK + SPI3",
        comment2="Page 9 of 9 — Zero Rev1 stub C via DNP 0R taps <2mm from OPA2350 (U401)",
    )

    # =========================================================================
    # SECTION 1: DNP 50-Mil 2x14 J_EXT_ADC Header (J801)
    # =========================================================================
    sb.section_box(17.78, 17.78, 226.06, 281.94, "1. DNP 50-MIL (1.27mm) 2x14 EXTERNAL ADC HEADER (J801 / J_EXT_ADC — $0.00 REV1 BOM)")
    sb.note("All components on this sheet are DNP (Do Not Populate) on Rev1 student units ($0.00 BOM impact).", 20.32, 24.5, size=1.08, bold=True)
    sb.note("16-bit UHSIF slice audited from WCH libUHSIF.a: 0 conflicts with DIO0-7, HSADC0 (PC0), QSPI, ETH, or USBSS!", 20.32, 29.5, size=1.05)

    # J801 Conn_02x14_Odd_Even (Left odd pins 1,3..27; Right even pins 2,4..28)
    # Pins span y = -15.24..+17.78 around center -> place at (121.92, 134.62)
    j801 = sb.place("Connector_Generic:Conn_02x14_Odd_Even", "J801", "J_EXT_ADC_2x14_DNP",
                    121.92, 134.62, fp=FP_EXT_ADC, dnp=True,
                    ref_offset=(0.0, -23.0), val_offset=(0.0, 23.0))

    # Odd pins (LEFT side, 1..27):
    odd_map = {
        "1": "3V3_DIG",
        "3": "UHSIF_D0",       # PD10
        "5": "UHSIF_D2",       # PD12
        "7": "GND",
        "9": "UHSIF_D4",       # PD14
        "11": "UHSIF_D6",      # PF0
        "13": "UHSIF_D8",      # PF2
        "15": "UHSIF_D10",     # PC7
        "17": "GND",
        "19": "UHSIF_D12",     # PC9
        "21": "UHSIF_D14",     # PA14
        "23": "SPI3_SCK",      # PC10
        "25": "CS_EXT_ADC_N",  # PE11
        "27": "CH1_BUF_TAP",   # via R802 0R DNP
    }
    for pnum, net in odd_map.items():
        pt = j801.pin(pnum)
        if net == "GND":
            sb.wire(pt, (snap(pt[0] - 5.08), pt[1]))
            sb._pwr_idx += 1
            sb.place("power:GND", f"#PWR09{sb._pwr_idx:02d}", "GND",
                     snap(pt[0] - 5.08), pt[1],
                     rot=270, fp="", hide_ref=True, hide_val=True)
        else:
            sb.glabel(net, pt, angle=180, dx=-10.16)

    # Even pins (RIGHT side, 2..28):
    even_map = {
        "2": "GND",
        "4": "UHSIF_D1",       # PD11
        "6": "UHSIF_D3",       # PD13
        "8": "ADC_CLK_OUT",    # PD9 via R801 22R DNP
        "10": "UHSIF_D5",      # PD15
        "12": "UHSIF_D7",      # PF1
        "14": "UHSIF_D9",      # PC6 (SWPMI_SWP_TBYP)
        "16": "UHSIF_D11",     # PC8
        "18": "UHSIF_WR_RDY",  # PB10
        "20": "UHSIF_D13",     # PA13
        "22": "UHSIF_D15",     # PA15
        "24": "SPI3_MOSI",     # PC12
        "26": "GND",
        "28": "CH2_BUF_TAP",   # via R803 0R DNP
    }
    for pnum, net in even_map.items():
        pt = j801.pin(pnum)
        if net == "GND":
            sb.wire(pt, (snap(pt[0] + 5.08), pt[1]))
            sb._pwr_idx += 1
            sb.place("power:GND", f"#PWR09{sb._pwr_idx:02d}", "GND",
                     snap(pt[0] + 5.08), pt[1],
                     rot=90, fp="", hide_ref=True, hide_val=True)
        else:
            sb.glabel(net, pt, angle=0, dx=10.16)

    # Layout routing guidance at bottom of Section 1
    sb.note("PCB ROUTING RULES FOR REV2 READINESS:", 20.32, 236.22, size=1.10, bold=True)
    sb.note("1. Length-match UHSIF_D0..D15 & ADC_CLK_OUT (PD9) within +-5 mm (50 Ohm single-ended over L2 GND).", 20.32, 243.84, size=1.04)
    sb.note("2. Place R801 (22R DNP) <3 mm from U1 PD9; place R802/R803 (0R DNP) <2 mm from U401 OPA2350 outputs.", 20.32, 251.46, size=1.04)
    sb.note("3. Keep J801 strictly on the digital side of the SI-01 split — never route UHSIF under PC0/ADC1/ADC2.", 20.32, 259.08, size=1.04)
    sb.note("4. Confirm exact UHSIF_PORT16..31 1-to-1 bit order in CH32H417DS0.PDF Ch.4 before Rev2 mezzanine fab.", 20.32, 266.70, size=1.04)

    # =========================================================================
    # SECTION 2: DNP Series Clock Damping, Zero-Stub Analog Taps & Local Cap
    # =========================================================================
    sb.section_box(231.14, 17.78, 401.32, 134.62, "2. DNP SERIES CLOCK DAMPING, ZERO-STUB ANALOG TAPS & DECOUPLING")
    sb.note("All parts below are DNP on Rev1 so U401 OPA2350 & U1 PD9 see zero stub capacitance:", 233.68, 24.5, size=1.04)

    # R801: 22R DNP series clock damping on PD9 (UHSIF_CLK -> ADC_CLK_OUT)
    r801 = sb.place("Device:R", "R801", "22R DNP", 314.96, 43.18, rot=90,
                    fp=FP_R0402, lcsc="C25092", dnp=True,
                    ref_offset=(0.0, -2.8), val_offset=(0.0, 2.8))
    sb.glabel("UHSIF_CLK", r801.pin("1"), angle=180, dx=-10.16)
    sb.glabel("ADC_CLK_OUT", r801.pin("2"), angle=0, dx=10.16)
    sb.note("Place <3mm from U1 PD9 (CLKREMAP3)", 238.76, 53.34, size=1.02)

    # R802: 0R DNP post-OPA2350 CH1 tap (CH1_BUF -> CH1_BUF_TAP)
    r802 = sb.place("Device:R", "R802", "0R DNP", 314.96, 71.12, rot=90,
                    fp=FP_R0402, lcsc="C17168", dnp=True,
                    ref_offset=(0.0, -2.8), val_offset=(0.0, 2.8))
    sb.glabel("CH1_BUF", r802.pin("1"), angle=180, dx=-10.16)
    sb.glabel("CH1_BUF_TAP", r802.pin("2"), angle=0, dx=10.16)
    sb.note("Place <2mm from U401 Pin 1 (zero Rev1 stub C!)", 238.76, 81.28, size=1.02)

    # R803: 0R DNP post-OPA2350 CH2 tap (CH2_BUF -> CH2_BUF_TAP)
    r803 = sb.place("Device:R", "R803", "0R DNP", 314.96, 99.06, rot=90,
                    fp=FP_R0402, lcsc="C17168", dnp=True,
                    ref_offset=(0.0, -2.8), val_offset=(0.0, 2.8))
    sb.glabel("CH2_BUF", r803.pin("1"), angle=180, dx=-10.16)
    sb.glabel("CH2_BUF_TAP", r803.pin("2"), angle=0, dx=10.16)
    sb.note("Place <2mm from U401 Pin 7 (zero Rev1 stub C!)", 238.76, 109.22, size=1.02)

    # C801: 100nF DNP local header decoupling on 3V3_DIG
    c801 = sb.place("Device:C", "C801", "100nF DNP", 375.92, 68.58,
                    fp=FP_C0402, lcsc="C1525", dnp=True,
                    ref_offset=(8.5, -1.2), val_offset=(8.5, 1.2))
    sb.glabel("3V3_DIG", c801.pin("1"), angle=180, dx=-2.54)
    sb.gnd(c801.pin("2"), dy=2.54)

    # =========================================================================
    # SECTION 3: Rev2/Pro Mezzanine Architecture & Software Bring-Up Notes
    # =========================================================================
    sb.section_box(231.14, 139.70, 401.32, 243.84, "3. REV2 / PRO EXTERNAL ADC MEZZANINE TARGET & FIRMWARE NOTES")
    sb.note("REV1 LOCKED POR (SHIPPED):", 233.68, 149.86, size=1.10, bold=True)
    sb.note("- Internal CH32H417 20 MSPS HSADC0 (PC0) + Dual Simultaneous 12-bit ADC1/ADC2 (PA6/PA7).", 233.68, 156.50, size=1.04)
    sb.note("- Hits ~$30.00 Qty 25 PCBA target (excluding user-supplied Class II 30W-65W USB-C PD brick).", 233.68, 162.50, size=1.04)

    sb.note("REV2 / PRO MEZZANINE UPGRADE PATH (PLUGS INTO J801):", 233.68, 175.26, size=1.10, bold=True)
    sb.note("- Target ADC: Dual 8-bit 40-100 MSPS (e.g. AD9288BSTZ-40/100 or ADS4222) packed as 16-bit word.", 233.68, 182.00, size=1.04)
    sb.note("- CH32H417 UHSIF Slave DMA streams 16-bit @ up to 125 MHz (250 MB/s) -> USB 3.0 5 Gbps!", 233.68, 188.00, size=1.04)
    sb.note("- SPI3 (PC10/PC12/PE11) configures external ADC gain, test patterns & power-down registers.", 233.68, 194.00, size=1.04)
    sb.note("- Populate J801 + R801 (22R) + R802/R803 (0R) + C801 (100nF) to activate mezzanine.", 233.68, 200.00, size=1.04)

    sb.note("MANDATORY REV2 FIRMWARE QUIRKS (FROM WCH EVT AUDIT):", 233.68, 213.36, size=1.10, bold=True)
    sb.note("- PC6 (UHSIF_D9): MUST run RCC_HB1PeriphClockCmd(SWPMI, ENABLE); SWPMI->OR |= SWPMI_SWP_TBYP;", 233.68, 220.00, size=1.03)
    sb.note("- CLKREMAP3 (PD9): Never enable CLKREMAP1 (collides with PC0 HSADC0).", 233.68, 226.00, size=1.03)
    sb.note("- ETH LEDs moved to PE2/PE3 so PF0-PF2 stay 100% unloaded for 125 MHz UHSIF!", 233.68, 232.00, size=1.03)

    out_path = PROJ_DIR / "08_ext_adc_uhsif_dnp.kicad_sch"
    sb.write(out_path)
    print(f"Wrote Page 9 (08_ext_adc_uhsif_dnp): {out_path}")


if __name__ == "__main__":
    build_sheet08()
