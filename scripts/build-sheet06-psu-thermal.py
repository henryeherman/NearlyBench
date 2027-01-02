#!/usr/bin/env python3
"""Capture Page 7 (06_prog_psu_and_thermal.kicad_sch) for NearlyBench Rev1.

Sections on A3 Landscape:
  1. Programmable V_PWR (0.8V-18V @ 3A): U601 TPS54302DDCR buck (6.7V UVLO locks out 5V USB),
     U602 MCP4251-103E SPI digipot (cold-boot voltage-injection clamps V_PWR to 0.60V!),
     U603 LM5050MK-1 ideal diode (VS=VBUS_MAIN -> works down to 0.8V!) + Q601 AO3404A (+-20Vgs) N-FET,
     U606 INA226 (0x44), SMBJ18CA TVS, J601 banana jack & 11:1 PSU_SENSE_TAP -> U403 Y6
  2. Inverting -12V_ANA Regulator (U604 TPS5430DDAR SLVA257 w/ VIN<->-12V_ANA bypass + 60V B360A)
     + U608 INA219 (0x41) placed strictly on high-side +9..20V VBUS_MAIN feed (0..26V CM safe!)
  3. Bipolar +-10V @ 300mA Linear Bench Supply (U605 OPA2544T multi-unit: thermal-pad coupled
     to aluminum case; PB4 V_BIP_MUTE Q605 clamps V+/V- to 0.00V at cold boot!), U607 INA219 (0x40),
     SMBJ12CA clamps & J602/J603/J604 banana jacks
  4. Thermal Sensor (U609 TMP102 @ 0x48 <5mm from OPA2544), I2C Pull-Ups & Switched BIST Loads
     (PE0 100R 0.5W on V_POS; PE1 AC-coupled 1uF+47k RC one-shot <=50ms HW guard 10R 2W on V_PWR)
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
FP_R1206 = "Resistor_SMD:R_1206_3216Metric"
FP_R2512 = "Resistor_SMD:R_2512_6332Metric"
FP_C0402 = "Capacitor_SMD:C_0402_1005Metric"
FP_C0603 = "Capacitor_SMD:C_0603_1608Metric"
FP_C1206 = "Capacitor_SMD:C_1206_3216Metric"
FP_IND_PWR = "Inductor_SMD:L_6.3x6.3_H3"
FP_SOT23 = "Package_TO_SOT_SMD:SOT-23"
FP_SMB = "Diode_SMD:D_SMB"
FP_SMA = "Diode_SMD:D_SMA"
FP_SOD123 = "Diode_SMD:D_SOD-123"
FP_BANANA = "Connector:Banana_Jack_1Pin"


def uid(key: str) -> str:
    return str(uuid.uuid5(uuid.NAMESPACE_URL, f"https://nearlybench.org/rev1/{key}"))


def build_sheet06() -> None:
    sb = SheetBuilder(
        slug="06_prog_psu_and_thermal",
        title="06 - Programmable PSU, INA219/226, TMP102 & BIST",
        page_num=7,
        root_uuid=uid("root"),
        sheet_box_uuid=uid("sheet_box:06_prog_psu_and_thermal"),
        comment1="V_PWR 3A + LM5050-1 | -12V TPS5430 | +-10V OPA2544 | INA/TMP102 + BIST",
        comment2="Page 7 of 9 — Thermal pads on U605 & U601 to Al case; PE1 <=50ms RC guard",
    )

    # =========================================================================
    # SECTION 1: Programmable V_PWR (0.8-18V @ 3A) + MCP4251 + LM74700-Q1 + INA226 (0x44)
    # =========================================================================
    sb.section_box(17.78, 17.78, 259.08, 154.94, "1. PROGRAMMABLE V_PWR (0.8-18V @ 3A): TPS54302, MCP4251, LM5050-1 & INA226 (0x44)")
    sb.note("6.7V UVLO locks out 5V USB. Cold-boot MCP4251 mid-scale (1.65V) injects 60uA into FB -> V_PWR starts safely at 0.60V!", 20.32, 24.5, size=1.06)

    # 1A: U601 TPS54302DDCR (Left: 1=GND, 2=SW, 3=VIN | Right: 6=BOOT, 5=EN, 4=FB)
    u601 = sb.place("nearlybench_lcsc:TPS54302DDCR_C311983", "U601", "TPS54302DDCR",
                    71.12, 50.80, lcsc="C311983",
                    ref_offset=(0.0, -9.5), val_offset=(0.0, 9.5))
    # Pin 1 = GND: route LEFT & UP clear of Pin 2 (SW), then GND flag!
    p601_g = u601.pin("1")
    sb.wire_path([p601_g, (snap(p601_g[0] - 5.08), p601_g[1]), (snap(p601_g[0] - 5.08), snap(p601_g[1] - 5.08))])
    sb._pwr_idx += 1
    sb.place("power:GND", f"#PWR07{sb._pwr_idx:02d}", "GND",
             snap(p601_g[0] - 5.08), snap(p601_g[1] - 5.08),
             rot=180, fp="", hide_ref=True, val_offset=(0.0, -3.5))

    # Pin 3 = VIN (VBUS_MAIN + 22uF/35V + 100nF)
    p601_vin = u601.pin("3")
    sb.wire(p601_vin, (27.94, p601_vin[1]))
    sb.glabel("VBUS_MAIN", (27.94, p601_vin[1]), angle=180)
    c601 = sb.place("Device:C", "C601", "22uF 35V", 35.56, snap(p601_vin[1] + 10.16),
                    fp=FP_C1206, lcsc="C12891", ref_offset=(8.0, -1.2), val_offset=(8.0, 1.2))
    sb.wire((c601.x, p601_vin[1]), c601.pin("1"))
    sb.junction((c601.x, p601_vin[1]))
    sb.gnd(c601.pin("2"), dy=2.54)
    c602 = sb.place("Device:C", "C602", "100nF 50V", 50.80, snap(p601_vin[1] + 10.16),
                    fp=FP_C0603, lcsc="C14663", ref_offset=(8.5, -1.2), val_offset=(8.5, 1.2))
    sb.wire((c602.x, p601_vin[1]), c602.pin("1"))
    sb.junction((c602.x, p601_vin[1]))
    sb.gnd(c602.pin("2"), dy=2.54)

    # Pin 2 = SW -> route LEFT (x=45.72, completely clear of Pin 1 GND at x=53.34!) then UP over U601 to L601!
    p601_sw = u601.pin("2")
    sw_y = 33.02
    sb.wire_path([p601_sw, (45.72, p601_sw[1]), (45.72, sw_y), (114.30, sw_y)])

    # Pin 6 = BOOT -> 100nF C605 to SW node
    p601_boot = u601.pin("6")
    c605 = sb.place("Device:C", "C605", "100nF", 96.52, 40.64, fp=FP_C0402, lcsc="C1525",
                    ref_offset=(6.5, -1.2), val_offset=(6.5, 1.2))
    sb.wire_path([p601_boot, (c605.x, p601_boot[1]), c605.pin("2")])
    sb.wire(c605.pin("1"), (c605.x, sw_y))
    sb.junction((c605.x, sw_y))

    # L601 (10uH 4.5A) -> V_PWR_BUCK + 2x 22uF/25V bulk caps
    l601 = sb.place("Device:L", "L601", "10uH 4.5A", 121.92, sw_y, rot=90,
                    fp=FP_IND_PWR, lcsc="C167222", ref_offset=(0.0, -3.2), val_offset=(0.0, 3.2))
    sb.wire((114.30, sw_y), l601.pin("1"))
    sb.wire(l601.pin("2"), (167.64, sw_y))
    sb.glabel("V_PWR_BUCK", (167.64, sw_y), angle=0)
    sb.pwr_flag((134.62, sw_y), dy=-5.08)
    sb.junction((134.62, sw_y))
    c603 = sb.place("Device:C", "C603", "22uF 35V", 142.24, 43.18, fp=FP_C1206, lcsc="C12891",
                    ref_offset=(8.0, -1.2), val_offset=(8.0, 1.2))
    sb.wire((c603.x, sw_y), c603.pin("1"))
    sb.junction((c603.x, sw_y))
    sb.gnd(c603.pin("2"), dy=2.54)
    c604 = sb.place("Device:C", "C604", "22uF 35V", 157.48, 43.18, fp=FP_C1206, lcsc="C12891",
                    ref_offset=(8.0, -1.2), val_offset=(8.0, 1.2))
    sb.wire((c604.x, sw_y), c604.pin("1"))
    sb.junction((c604.x, sw_y))
    sb.gnd(c604.pin("2"), dy=2.54)

    # Pin 5 = EN (6.7V UVLO divider: 100k from VBUS_MAIN / 22k to GND)
    p601_en = u601.pin("5")
    en_x = 111.76
    sb.wire(p601_en, (en_x, p601_en[1]))
    r601 = sb.place("Device:R", "R601", "100k", 121.92, p601_en[1], rot=90,
                    fp=FP_R0402, lcsc="C25741", ref_offset=(0.0, -2.6), val_offset=(0.0, 2.6))
    sb.wire((en_x, p601_en[1]), r601.pin("1"))
    sb.glabel("VBUS_MAIN", r601.pin("2"), angle=0, dx=5.08)
    r602 = sb.place("Device:R", "R602", "22k", en_x, snap(p601_en[1] + 10.16),
                    fp=FP_R0402, lcsc="C31850", ref_offset=(4.8, -1.2), val_offset=(4.8, 1.2))
    sb.wire((en_x, p601_en[1]), r602.pin("1"))
    sb.junction((en_x, p601_en[1]))
    sb.gnd(r602.pin("2"), dy=2.54)

    # Pin 4 = FB (Voltage-Injection Cold-Boot Safe Feedback: 180k top, 10k bot, 15k from V_PWR_SET)
    p601_fb = u601.pin("4")
    fb_x = 104.14
    fb_y = 76.20
    sb.wire_path([p601_fb, (fb_x, p601_fb[1]), (fb_x, fb_y)])
    r603 = sb.place("Device:R", "R603", "180k 1%", 119.38, fb_y, rot=90,
                    fp=FP_R0402, lcsc="C25761", ref_offset=(0.0, -2.6), val_offset=(0.0, 2.6))
    sb.wire((fb_x, fb_y), r603.pin("1"))
    sb.glabel("V_PWR_BUCK", r603.pin("2"), angle=0, dx=5.08)

    r604 = sb.place("Device:R", "R604", "10.0k 1%", fb_x, snap(fb_y + 10.16),
                    fp=FP_R0402, lcsc="C25744", ref_offset=(-7.5, -1.2), val_offset=(-7.5, 1.2))
    sb.wire((fb_x, fb_y), r604.pin("1"))
    sb.junction((fb_x, fb_y))
    sb.gnd(r604.pin("2"), dy=2.54)

    r605 = sb.place("Device:R", "R605", "15.0k 1%", 119.38, snap(fb_y + 10.16), rot=90,
                    fp=FP_R0402, lcsc="C25756", ref_offset=(0.0, -2.6), val_offset=(0.0, 2.6))
    sb.wire_path([(fb_x, fb_y), (111.76, fb_y), (111.76, snap(fb_y + 10.16)), r605.pin("1")])
    sb.junction((111.76, fb_y))
    sb.glabel("V_PWR_SET", r605.pin("2"), angle=0, dx=5.08)

    # 1B: U602 MCP4251-103E/SL Dual 10k SPI Digipot (bottom-left of Section 1)
    # Left: 1=CS#, 2=SCK, 3=SDI, 4=VSS, 5=P1B, 6=P1W, 7=P1A
    # Right: 14=VDD, 13=SDO, 12=SHDN#, 11=WP#, 10=P0B, 9=P0W, 8=P0A
    u602 = sb.place("nearlybench_lcsc:MCP4251-103E_SL", "U602", "MCP4251-103E",
                    60.96, 121.92, lcsc="C640896",
                    ref_offset=(0.0, -12.5), val_offset=(0.0, 13.5))
    sb.glabel("CS_MCP4251_N", u602.pin("1"), angle=180, dx=-7.62)
    sb.glabel("SPI3_SCK", u602.pin("2"), angle=180, dx=-7.62)
    sb.glabel("SPI3_MOSI", u602.pin("3"), angle=180, dx=-7.62)
    # Tie Pin 4 (VSS) & Pin 5 (P1B) together cleanly on a horizontal stub to a LEFT-pointing GND (zero crossing of Pin 6!)
    g602_lx = snap(u602.pin("4")[0] - 5.08)
    sb.wire(u602.pin("4"), (g602_lx, u602.pin("4")[1]))
    sb.wire(u602.pin("5"), (g602_lx, u602.pin("5")[1]))
    sb.wire((g602_lx, u602.pin("4")[1]), (g602_lx, u602.pin("5")[1]))
    sb.junction((g602_lx, u602.pin("5")[1]))
    sb.wire((g602_lx, u602.pin("5")[1]), (snap(g602_lx - 5.08), u602.pin("5")[1]))
    sb._pwr_idx += 1
    sb.place("power:GND", f"#PWR07{sb._pwr_idx:02d}", "GND",
             snap(g602_lx - 5.08), u602.pin("5")[1],
             rot=270, fp="", hide_ref=True, hide_val=True)
    # P1W (pin 6) & P1A (pin 7) exit left completely clear of GND!
    sb.glabel("V_BIP_SET", u602.pin("6"), angle=180, dx=-7.62)
    sb.glabel("VREF_2V5", u602.pin("7"), angle=180, dx=-7.62)

    # Right side of U602: VDD/SHDN#/WP# -> 3V3_DIG; SDO -> SPI3_MISO; P0B -> GND (horizontal RIGHT flag!); P0W -> V_PWR_SET; P0A -> 3V3_ANA
    sb.glabel("3V3_DIG", u602.pin("14"), angle=0, dx=7.62)
    sb.glabel("SPI3_MISO", u602.pin("13"), angle=0, dx=7.62)
    sb.glabel("3V3_DIG", u602.pin("12"), angle=0, dx=7.62)
    sb.glabel("3V3_DIG", u602.pin("11"), angle=0, dx=7.62)
    sb.wire(u602.pin("10"), (snap(u602.pin("10")[0] + 5.08), u602.pin("10")[1]))
    sb._pwr_idx += 1
    sb.place("power:GND", f"#PWR07{sb._pwr_idx:02d}", "GND",
             snap(u602.pin("10")[0] + 5.08), u602.pin("10")[1],
             rot=90, fp="", hide_ref=True, hide_val=True)
    sb.glabel("V_PWR_SET", u602.pin("9"), angle=0, dx=7.62)
    sb.glabel("3V3_ANA", u602.pin("8"), angle=0, dx=7.62)

    c606 = sb.place("Device:C", "C606", "100nF", 104.14, 114.30, fp=FP_C0402, lcsc="C1525",
                    ref_offset=(6.5, -1.2), val_offset=(6.5, 1.2))
    sb.glabel("3V3_DIG", c606.pin("1"), angle=180, dx=-2.54)
    sb.gnd(c606.pin("2"), dy=2.54)

    # 1C: U603 LM5050MK-1 Ideal Diode (VS=VBUS_MAIN -> works down to 0.8V!) + Single AO3404A (+-20Vgs) N-FET
    # Replaces LM74700-Q1 (which required V_ANODE >= 3.9V & single FET only!)
    y_fet = 38.10
    q601 = sb.place("Transistor_FET:AO3400A", "Q601", "AO3404A", 208.28, snap(y_fet + 2.54),
                    rot=90, mirror="y", fp=FP_SOT23, lcsc="C36652",
                    ref_offset=(0.0, -7.8), val_offset=(0.0, -10.5))
    # Single N-FET ideal diode: Pin 2 (Source) = V_PWR_BUCK (IN), Pin 3 (Drain) = V_PWR_ISO (OUT), Pin 1 (Gate) = GATE
    sb.glabel("V_PWR_BUCK", q601.pin("2"), angle=180, dx=-5.08)
    sb.wire(q601.pin("3"), (236.22, y_fet))
    sb.glabel("V_PWR_ISO", (236.22, y_fet), angle=0)

    g_y = snap(q601.pin("1")[1] + 2.54)
    sb.wire(q601.pin("1"), (q601.pin("1")[0], g_y))

    # U603 LM5050MKX-1_NOPB (Left: 1=VS, 2=GND, 3=OFF | Right: 6=OUT, 5=GATE, 4=IN)
    u603 = sb.place("nearlybench_lcsc:LM5050MKX-1_NOPB", "U603", "LM5050MK-1",
                    205.74, 71.12, lcsc="C473393",
                    ref_offset=(0.0, -8.5), val_offset=(0.0, 9.0))
    # Pin 1 = VS -> VBUS_MAIN (9..20V bias powers charge pump down to 0.8V V_PWR!) + local C607 100nF 50V to GND
    p603_vs = u603.pin("1")
    vs_y = snap(p603_vs[1] - 5.08)
    sb.wire_path([p603_vs, (snap(p603_vs[0] - 5.08), p603_vs[1]),
                  (snap(p603_vs[0] - 5.08), vs_y), (170.18, vs_y)])
    sb.glabel("VBUS_MAIN", (170.18, vs_y), angle=180)
    c607 = sb.place("Device:C", "C607", "100nF 50V", 180.34, snap(vs_y + 10.16),
                    fp=FP_C0603, lcsc="C14663", ref_offset=(-8.5, -1.2), val_offset=(-8.5, 1.2))
    sb.wire((c607.x, vs_y), c607.pin("1"))
    sb.junction((c607.x, vs_y))
    sb.gnd(c607.pin("2"), dy=2.54)

    # Pin 2 (GND) & Pin 3 (OFF=GND, always enabled) tied cleanly to a single horizontal LEFT GND flag!
    g603_x = snap(u603.pin("2")[0] - 5.08)
    sb.wire(u603.pin("2"), (g603_x, u603.pin("2")[1]))
    sb.wire(u603.pin("3"), (g603_x, u603.pin("3")[1]))
    sb.wire((g603_x, u603.pin("2")[1]), (g603_x, u603.pin("3")[1]))
    sb.junction((g603_x, u603.pin("3")[1]))
    sb.wire((g603_x, u603.pin("3")[1]), (snap(g603_x - 2.54), u603.pin("3")[1]))
    sb._pwr_idx += 1
    sb.place("power:GND", f"#PWR07{sb._pwr_idx:02d}", "GND",
             snap(g603_x - 2.54), u603.pin("3")[1],
             rot=270, fp="", hide_ref=True, hide_val=True)

    # Right pins: 6=OUT (V_PWR_ISO), 5=GATE (to Q601 Gate), 4=IN (V_PWR_BUCK)
    sb.glabel("V_PWR_ISO", u603.pin("6"), angle=0, dx=5.08)
    sb.wire_path([u603.pin("5"), (226.06, u603.pin("5")[1]), (226.06, g_y), (q601.pin("1")[0], g_y)])
    sb.glabel("V_PWR_BUCK", u603.pin("4"), angle=0, dx=5.08)

    # 1D: V_PWR Shunt (0.05R 1W), U606 INA226 (0x44), SMBJ18CA (rot=270!), J601 Banana & 11:1 PSU_SENSE_TAP
    y_sh = 104.14
    r610 = sb.place("Device:R", "R610", "0.05R 1% 1W", 157.48, y_sh, rot=90,
                    fp=FP_R2512, lcsc="C25387", ref_offset=(0.0, -2.8), val_offset=(0.0, 2.8))
    sb.glabel("V_PWR_ISO", r610.pin("1"), angle=180, dx=-5.08)
    sb.wire(r610.pin("2"), (228.60, y_sh))
    sb.wire((180.34, y_sh), (180.34, snap(y_sh - 7.62)))
    sb.glabel("V_PWR_OUT", (180.34, snap(y_sh - 7.62)), angle=180, dx=-2.54)
    sb.junction((180.34, y_sh))

    # SMBJ18CA TVS clamp (rot=270: pin 1 TOP, pin 2 BOTTOM -> ZERO short!)
    d601 = sb.place("Device:D_TVS", "D601", "SMBJ18CA", 215.90, snap(y_sh + 10.16), rot=270,
                    fp=FP_SMB, lcsc="C113514", ref_offset=(8.0, -1.2), val_offset=(8.0, 1.2))
    sb.wire((d601.x, y_sh), d601.pin("1"))
    sb.junction((d601.x, y_sh))
    sb.gnd(d601.pin("2"), dy=2.54)

    j601 = sb.place("Connector:Conn_01x01_Socket", "J601", "V_PWR (4mm)", 238.76, y_sh,
                    fp=FP_BANANA, ref_offset=(0.0, -4.5), val_offset=(0.0, 5.0))
    sb.wire((228.60, y_sh), j601.pin("1"))

    # 11:1 PSU_SENSE_TAP cleanly on far right (x=218..244, zero collision with U606!)
    r611 = sb.place("Device:R", "R611", "100k 0.1%", 220.98, 134.62, rot=90,
                    fp=FP_R0402, lcsc="C25803", ref_offset=(0.0, -2.6), val_offset=(0.0, 2.6))
    sb.glabel("V_PWR_OUT", r611.pin("1"), angle=180, dx=-2.54)
    sb.wire(r611.pin("2"), (238.76, 134.62))
    sb.glabel("PSU_SENSE_TAP", (238.76, 134.62), angle=0)
    r612 = sb.place("Device:R", "R612", "10.0k 0.1%", 231.14, 144.78, fp=FP_R0402, lcsc="C25744",
                    ref_offset=(8.0, -1.2), val_offset=(8.0, 1.2))
    sb.wire((r612.x, 134.62), r612.pin("1"))
    sb.junction((r612.x, 134.62))
    sb.gnd(r612.pin("2"), dy=2.54)

    # U606 INA226AIDGSR (I2C 0x44: A1=3V3_DIG, A0=GND — horizontal GND flags, ZERO shorts!)
    u606 = sb.place("nearlybench_lcsc:INA226AIDGSR", "U606", "INA226 (0x44)",
                    152.40, 134.62, lcsc="C49851",
                    ref_offset=(0.0, -9.5), val_offset=(0.0, 10.5))
    sb.glabel("3V3_DIG", u606.pin("1"), angle=180, dx=-5.08)
    sb.wire(u606.pin("2"), (snap(u606.pin("2")[0] - 5.08), u606.pin("2")[1]))
    sb._pwr_idx += 1
    sb.place("power:GND", f"#PWR07{sb._pwr_idx:02d}", "GND",
             snap(u606.pin("2")[0] - 5.08), u606.pin("2")[1],
             rot=270, fp="", hide_ref=True, hide_val=True)
    sb.no_connect(u606.pin("3"))
    sb.glabel("I2C_SDA", u606.pin("4"), angle=180, dx=-5.08)
    sb.glabel("I2C_SCL", u606.pin("5"), angle=180, dx=-5.08)
    sb.glabel("V_PWR_ISO", u606.pin("10"), angle=0, dx=5.08)
    sb.glabel("V_PWR_OUT", u606.pin("9"), angle=0, dx=5.08)
    sb.glabel("V_PWR_OUT", u606.pin("8"), angle=0, dx=5.08)
    sb.wire(u606.pin("7"), (snap(u606.pin("7")[0] + 5.08), u606.pin("7")[1]))
    sb._pwr_idx += 1
    sb.place("power:GND", f"#PWR07{sb._pwr_idx:02d}", "GND",
             snap(u606.pin("7")[0] + 5.08), u606.pin("7")[1],
             rot=90, fp="", hide_ref=True, hide_val=True)
    sb.glabel("3V3_DIG", u606.pin("6"), angle=0, dx=5.08)

    # =========================================================================
    # SECTION 2: -12V_ANA Inverter (U604 TPS5430DDAR) + U608 INA219 (0x41)
    # =========================================================================
    sb.section_box(264.16, 17.78, 401.32, 154.94, "2. -12V_ANA INVERTER (TPS5430DDAR) & V- RAIL MONITOR (INA219 0x41)")
    sb.note("SLVA257 Inverting Buck-Boost: U604 GND/EP ties to -12V_ANA! U608 sits on +9..20V input (0..26V CM safe!).", 266.70, 24.5, size=1.02)

    # High-side input shunt R631 (0.1R 1%) for U608 INA219 (0x41)
    y_n12_in = 35.56
    r631 = sb.place("Device:R", "R631", "0.1R 1% 1206", 299.72, y_n12_in, rot=90,
                    fp=FP_R1206, lcsc="C25455", ref_offset=(0.0, -2.8), val_offset=(0.0, 2.8))
    sb.glabel("VBUS_MAIN", r631.pin("1"), angle=180, dx=-5.08)
    sb.wire(r631.pin("2"), (320.04, y_n12_in))
    sb.glabel("VBUS_NEG12_IN", (320.04, y_n12_in), angle=0)
    sb.pwr_flag((312.42, y_n12_in), dy=-5.08)
    sb.junction((312.42, y_n12_in))

    # U608 INA219AIDCNR (0x41: A1=GND, A0=3V3_DIG — horizontal GND flags, ZERO shorts!)
    u608 = sb.place("nearlybench_lcsc:INA219AIDCNR", "U608", "INA219 (0x41)",
                    365.76, 43.18, lcsc="C87469",
                    ref_offset=(0.0, -8.5), val_offset=(0.0, 9.5))
    sb.glabel("VBUS_MAIN", u608.pin("1"), angle=180, dx=-5.08)
    sb.glabel("VBUS_NEG12_IN", u608.pin("2"), angle=180, dx=-5.08)
    sb.wire(u608.pin("3"), (snap(u608.pin("3")[0] - 5.08), u608.pin("3")[1]))
    sb._pwr_idx += 1
    sb.place("power:GND", f"#PWR07{sb._pwr_idx:02d}", "GND",
             snap(u608.pin("3")[0] - 5.08), u608.pin("3")[1],
             rot=270, fp="", hide_ref=True, hide_val=True)
    sb.glabel("3V3_DIG", u608.pin("4"), angle=180, dx=-5.08)
    sb.wire(u608.pin("8"), (snap(u608.pin("8")[0] + 5.08), u608.pin("8")[1]))
    sb._pwr_idx += 1
    sb.place("power:GND", f"#PWR07{sb._pwr_idx:02d}", "GND",
             snap(u608.pin("8")[0] + 5.08), u608.pin("8")[1],
             rot=90, fp="", hide_ref=True, hide_val=True)
    sb.glabel("3V3_DIG", u608.pin("7"), angle=0, dx=5.08)
    sb.glabel("I2C_SDA", u608.pin("6"), angle=0, dx=5.08)
    sb.glabel("I2C_SCL", u608.pin("5"), angle=0, dx=5.08)

    # U604 TPS5430DDAR (-12.0V inverting buck-boost)
    u604 = sb.place("nearlybench_lcsc:TPS5430DDAR", "U604", "TPS5430DDAR",
                    317.50, 99.06, lcsc="C9864",
                    ref_offset=(0.0, -11.5), val_offset=(0.0, 12.0))
    sb.no_connect(u604.pin("2"))
    sb.no_connect(u604.pin("3"))
    sb.no_connect(u604.pin("5"))  # ENA floating = enabled internally

    # BOOT (pin 1) -> 10nF 50V C620 to PH_NEG12
    c620 = sb.place("Device:C", "C620", "10nF 50V", 292.10, u604.pin("1")[1], rot=90,
                    fp=FP_C0603, lcsc="C57112", ref_offset=(0.0, -3.0), val_offset=(0.0, 3.0))
    sb.wire(u604.pin("1"), c620.pin("2"))
    sb.glabel("PH_NEG12", c620.pin("1"), angle=180, dx=-2.54)

    # VSENSE (pin 4): 10.0k to GND, 1.13k to -12V_ANA -> -12.03V!
    p604_vs = u604.pin("4")
    vs_x = 294.64
    sb.wire(p604_vs, (vs_x, p604_vs[1]))
    r620 = sb.place("Device:R", "R620", "10.0k 1%", 281.94, p604_vs[1], rot=90,
                    fp=FP_R0402, lcsc="C25744", ref_offset=(0.0, -2.6), val_offset=(0.0, 2.6))
    sb.wire((vs_x, p604_vs[1]), r620.pin("2"))
    sb.wire(r620.pin("1"), (274.32, p604_vs[1]))
    sb.gnd((274.32, p604_vs[1]), dy=2.54)
    r621 = sb.place("Device:R", "R621", "1.13k 1%", vs_x, snap(p604_vs[1] + 10.16),
                    fp=FP_R0402, lcsc="C25812", ref_offset=(7.5, -1.2), val_offset=(7.5, 1.2))
    sb.wire((vs_x, p604_vs[1]), r621.pin("1"))
    sb.junction((vs_x, p604_vs[1]))
    sb.glabel("-12V_ANA", r621.pin("2"), angle=180, dx=-5.08)

    sb.glabel("-12V_ANA", u604.pin("9"), angle=0, dx=5.08)
    sb.glabel("-12V_ANA", u604.pin("6"), angle=0, dx=5.08)
    sb.glabel("VBUS_NEG12_IN", u604.pin("7"), angle=0, dx=5.08)

    # 8=PH -> PH_NEG12 -> L602 (22uH 2A) to GND, and D602 (SS34) A=-12V_ANA, K=PH_NEG12
    p604_ph = u604.pin("8")
    ph_x = 345.44
    sb.wire(p604_ph, (ph_x, p604_ph[1]))
    sb.wire((ph_x, p604_ph[1]), (ph_x, 81.28))
    sb.glabel("PH_NEG12", (ph_x, 81.28), angle=0, dx=2.54)
    sb.junction((ph_x, p604_ph[1]))

    l602 = sb.place("Device:L", "L602", "22uH 2A", 365.76, p604_ph[1], rot=90,
                    fp=FP_IND_PWR, lcsc="C167225", ref_offset=(0.0, -3.2), val_offset=(0.0, 3.2))
    sb.wire((ph_x, p604_ph[1]), l602.pin("1"))
    sb.wire(l602.pin("2"), (378.46, p604_ph[1]))
    sb.gnd((378.46, p604_ph[1]), dy=2.54)

    # 60V/3A Schottky (B360A): 20V PD + 12V = 32V reverse + ringing -> 28V safety margin!
    d602 = sb.place("Device:D_Schottky", "D602", "B360A 60V/3A", 355.60, 114.30, rot=270,
                    fp=FP_SMA, lcsc="C94193", ref_offset=(8.5, -1.2), val_offset=(8.5, 1.2))
    sb.wire_path([(ph_x, p604_ph[1]), (355.60, p604_ph[1]), d602.pin("1")])
    sb.junction((355.60, p604_ph[1]))

    # -12V_ANA output bus with 2x 22uF/25V caps (clean text spacing!) & PWR_FLAG
    n12_y = 132.08
    sb.wire_path([d602.pin("2"), (355.60, n12_y), (391.16, n12_y)])
    sb.glabel("-12V_ANA", (391.16, n12_y), angle=0)
    sb.pwr_flag((350.52, n12_y), dy=5.08)
    sb.wire((350.52, n12_y), (355.60, n12_y))
    sb.junction((355.60, n12_y))

    c622 = sb.place("Device:C", "C622", "22uF 35V", 370.84, 142.24, fp=FP_C1206, lcsc="C12891",
                    ref_offset=(-8.0, -1.2), val_offset=(-8.0, 1.2))
    sb.wire((c622.x, n12_y), c622.pin("1"))
    sb.junction((c622.x, n12_y))
    sb.gnd(c622.pin("2"), dy=2.54)
    c623 = sb.place("Device:C", "C623", "22uF 35V", 381.00, 142.24, fp=FP_C1206, lcsc="C12891",
                    ref_offset=(8.0, -1.2), val_offset=(8.0, 1.2))
    sb.wire((c623.x, n12_y), c623.pin("1"))
    sb.junction((c623.x, n12_y))
    sb.gnd(c623.pin("2"), dy=2.54)

    # Mandatory SLVA257 input decoupling: C621 (VIN->GND) + C624/C625 directly across VIN<->-12V_ANA (<1mm of Pins 7&6!)
    c621 = sb.place("Device:C", "C621", "10uF 50V", 281.94, 139.70, fp=FP_C1206, lcsc="C13585",
                    ref_offset=(8.0, -1.2), val_offset=(8.0, 1.2))
    sb.glabel("VBUS_NEG12_IN", c621.pin("1"), angle=180, dx=-2.54)
    sb.gnd(c621.pin("2"), dy=2.54)

    c624 = sb.place("Device:C", "C624", "10uF 50V", 309.88, 139.70, fp=FP_C1206, lcsc="C13585",
                    ref_offset=(8.0, -1.2), val_offset=(8.0, 1.2))
    sb.glabel("VBUS_NEG12_IN", c624.pin("1"), angle=180, dx=-2.54)
    sb.glabel("-12V_ANA", c624.pin("2"), angle=180, dx=-2.54)

    c625 = sb.place("Device:C", "C625", "100nF 50V", 335.28, 139.70, fp=FP_C0603, lcsc="C14663",
                    ref_offset=(8.5, -1.2), val_offset=(8.5, 1.2))
    sb.glabel("VBUS_NEG12_IN", c625.pin("1"), angle=180, dx=-2.54)
    sb.glabel("-12V_ANA", c625.pin("2"), angle=180, dx=-2.54)

    # =========================================================================
    # SECTION 3: Bipolar +-10V @ 300mA Linear Bench Supply (U605 OPA2544T)
    # =========================================================================
    sb.section_box(17.78, 160.02, 259.08, 281.94, "3. BIPOLAR +-10V @ 300mA LINEAR PSU (U605 OPA2544T), INA219 (0x40) & SMBJ12CA")
    sb.note("THERMAL: Couple U605 OPA2544T (TO-220-11) & U601 to extruded Al enclosure via 1-2mm insulating silicone pad.", 20.32, 166.8, size=1.06, bold=True)

    # 3A: U605 Unit 1 (Power rails: V+ = VBUS_MAIN, V- = -12V_ANA, NC = pin 4)
    u605_pwr = sb.place("nearlybench_lcsc:OPA2544T", "U605", "OPA2544T",
                        38.10, 256.54, unit=1, lcsc="C1346208",
                        ref_offset=(0.0, -11.0), val_offset=(0.0, 11.5))
    sb.no_connect(u605_pwr.pin("4"))
    sb.glabel("VBUS_MAIN", u605_pwr.pin("5"), angle=0, dx=5.08)
    sb.glabel("VBUS_MAIN", u605_pwr.pin("6"), angle=0, dx=5.08)
    sb.glabel("-12V_ANA", u605_pwr.pin("10"), angle=0, dx=5.08)
    sb.glabel("-12V_ANA", u605_pwr.pin("11"), angle=0, dx=5.08)

    c630 = sb.place("Device:C", "C630", "10uF 35V", 91.44, 248.92, fp=FP_C1206, lcsc="C12891",
                    ref_offset=(8.0, -1.2), val_offset=(8.0, 1.2))
    sb.glabel("VBUS_MAIN", c630.pin("1"), angle=180, dx=-2.54)
    sb.gnd(c630.pin("2"), dy=2.54)
    c631 = sb.place("Device:C", "C631", "22uF 35V", 91.44, 269.24, fp=FP_C1206, lcsc="C12891",
                    ref_offset=(8.0, -1.2), val_offset=(8.0, 1.2))
    sb.glabel("-12V_ANA", c631.pin("1"), angle=180, dx=-2.54)
    sb.gnd(c631.pin("2"), dy=2.54)

    # 3B: U605 Unit 2 (Ch A V+: +4.00x non-inverting -> 0..+10.00V -> 0.1R shunt -> SMBJ12CA -> J602)
    u605_a = sb.place("nearlybench_lcsc:OPA2544T", "U605", "OPA2544T",
                      104.14, 195.58, unit=2, lcsc="C1346208",
                      ref_offset=(2.5, -9.5), val_offset=(2.5, 9.5))
    p_1inp = u605_a.pin("1")
    r632 = sb.place("Device:R", "R632", "10k", 58.42, p_1inp[1], rot=90,
                    fp=FP_R0402, lcsc="C25744", ref_offset=(0.0, -2.6), val_offset=(0.0, 2.6))
    sb.glabel("V_BIP_SET", r632.pin("1"), angle=180, dx=-5.08)
    sb.wire(r632.pin("2"), p_1inp)
    c632 = sb.place("Device:C", "C632", "100nF", 73.66, snap(p_1inp[1] + 10.16),
                    fp=FP_C0402, lcsc="C1525", ref_offset=(6.5, -1.2), val_offset=(6.5, 1.2))
    sb.wire((c632.x, p_1inp[1]), c632.pin("1"))
    sb.junction((c632.x, p_1inp[1]))
    sb.gnd(c632.pin("2"), dy=2.54)

    # Cold-boot 0.00V safety clamp Q605 (2N7002): R637 100k PU to 3V3_DIG holds V+/V- at 0.00V across reset
    # (prevents MCP4251 mid-scale POR from putting +-5.0V on student breadboard); FW drives PB4 LOW to enable!
    q605 = sb.place("Transistor_FET:2N7002", "Q605", "2N7002", 60.96, 218.44,
                    fp=FP_SOT23, lcsc="C8545", ref_offset=(-9.0, -1.5), val_offset=(-9.0, 1.5))
    sb.wire((q605.pin("3")[0], p_1inp[1]), q605.pin("3"))
    sb.junction((q605.pin("3")[0], p_1inp[1]))
    sb.gnd(q605.pin("2"), dy=2.54)
    sb.wire(q605.pin("1"), (43.18, q605.pin("1")[1]))
    sb.glabel("V_BIP_MUTE", (43.18, q605.pin("1")[1]), angle=180)
    r637 = sb.place("Device:R", "R637", "100k", 48.26, 210.82, fp=FP_R0402, lcsc="C25741",
                    ref_offset=(-5.5, -1.2), val_offset=(-5.5, 1.2))
    sb.wire((r637.x, q605.pin("1")[1]), r637.pin("2"))
    sb.junction((r637.x, q605.pin("1")[1]))
    sb.glabel("3V3_DIG", r637.pin("1"), angle=180, dx=-2.54)

    p_1inn = u605_a.pin("2")
    p_1out = u605_a.pin("3")
    fb_a_y = 177.80
    r633 = sb.place("Device:R", "R633", "30.0k 0.1%", 109.22, fb_a_y, rot=90,
                    fp=FP_R0402, lcsc="C25774", ref_offset=(0.0, -2.6), val_offset=(0.0, 2.6))
    sb.wire_path([p_1inn, (88.90, p_1inn[1]), (88.90, fb_a_y), r633.pin("1")])
    sb.wire_path([r633.pin("2"), (127.00, fb_a_y), (127.00, p_1out[1]), p_1out])
    sb.junction((127.00, p_1out[1]))
    r634 = sb.place("Device:R", "R634", "10.0k 0.1%", 88.90, snap(p_1inn[1] + 10.16),
                    fp=FP_R0402, lcsc="C25744", ref_offset=(-7.5, -1.2), val_offset=(-7.5, 1.2))
    sb.wire((88.90, p_1inn[1]), r634.pin("1"))
    sb.junction((88.90, p_1inn[1]))
    sb.gnd(r634.pin("2"), dy=2.54)

    sb.wire((127.00, p_1out[1]), (142.24, p_1out[1]))
    sb.wire((134.62, p_1out[1]), (134.62, snap(p_1out[1] - 7.62)))
    sb.glabel("V_POS_RAW", (134.62, snap(p_1out[1] - 7.62)), angle=0, dx=2.54)
    sb.junction((134.62, p_1out[1]))

    r630 = sb.place("Device:R", "R630", "0.1R 1% 1206", 152.40, p_1out[1], rot=90,
                    fp=FP_R1206, lcsc="C25455", ref_offset=(0.0, -2.8), val_offset=(0.0, 2.8))
    sb.wire((142.24, p_1out[1]), r630.pin("1"))
    sb.wire(r630.pin("2"), (228.60, p_1out[1]))
    sb.wire((175.26, p_1out[1]), (175.26, snap(p_1out[1] - 7.62)))
    sb.glabel("V_POS_OUT", (175.26, snap(p_1out[1] - 7.62)), angle=0, dx=2.54)
    sb.junction((175.26, p_1out[1]))

    # SMBJ12CA TVS clamp (rot=270: pin 1 TOP, pin 2 BOTTOM -> ZERO short!)
    d603 = sb.place("Device:D_TVS", "D603", "SMBJ12CA", 215.90, snap(p_1out[1] + 10.16), rot=270,
                    fp=FP_SMB, lcsc="C113513", ref_offset=(8.0, -1.2), val_offset=(8.0, 1.2))
    sb.wire((d603.x, p_1out[1]), d603.pin("1"))
    sb.junction((d603.x, p_1out[1]))
    sb.gnd(d603.pin("2"), dy=2.54)

    j602 = sb.place("Connector:Conn_01x01_Socket", "J602", "V_POS (4mm)", 238.76, p_1out[1],
                    fp=FP_BANANA, ref_offset=(0.0, -4.5), val_offset=(0.0, 5.0))
    sb.wire((228.60, p_1out[1]), j602.pin("1"))

    # U607 INA219AIDCNR (0x40: A1=GND, A0=GND — horizontal GND flags, ZERO shorts!)
    u607 = sb.place("nearlybench_lcsc:INA219AIDCNR", "U607", "INA219 (0x40)",
                    167.64, 218.44, lcsc="C87469",
                    ref_offset=(0.0, -8.5), val_offset=(0.0, 9.5))
    sb.glabel("V_POS_RAW", u607.pin("1"), angle=180, dx=-5.08)
    sb.glabel("V_POS_OUT", u607.pin("2"), angle=180, dx=-5.08)
    sb.wire(u607.pin("3"), (snap(u607.pin("3")[0] - 5.08), u607.pin("3")[1]))
    sb._pwr_idx += 1
    sb.place("power:GND", f"#PWR07{sb._pwr_idx:02d}", "GND",
             snap(u607.pin("3")[0] - 5.08), u607.pin("3")[1],
             rot=270, fp="", hide_ref=True, hide_val=True)
    sb.glabel("3V3_DIG", u607.pin("4"), angle=180, dx=-5.08)
    # Tie A1 (pin 8) & A0 (pin 7) together to a single RIGHT-pointing GND flag (never touches pin 6!)
    g607_rx = snap(u607.pin("8")[0] + 5.08)
    sb.wire(u607.pin("8"), (g607_rx, u607.pin("8")[1]))
    sb.wire(u607.pin("7"), (g607_rx, u607.pin("7")[1]))
    sb.wire((g607_rx, u607.pin("8")[1]), (g607_rx, u607.pin("7")[1]))
    sb.junction((g607_rx, u607.pin("8")[1]))
    sb.wire((g607_rx, u607.pin("8")[1]), (snap(g607_rx + 5.08), u607.pin("8")[1]))
    sb._pwr_idx += 1
    sb.place("power:GND", f"#PWR07{sb._pwr_idx:02d}", "GND",
             snap(g607_rx + 5.08), u607.pin("8")[1],
             rot=90, fp="", hide_ref=True, hide_val=True)
    sb.glabel("I2C_SDA", u607.pin("6"), angle=0, dx=5.08)
    sb.glabel("I2C_SCL", u607.pin("5"), angle=0, dx=5.08)

    # 3C: U605 Unit 3 (Ch B V-: -1.00x tracking inverter from V_POS_RAW -> 0..-10.00V -> SMBJ12CA -> J603)
    u605_b = sb.place("nearlybench_lcsc:OPA2544T", "U605", "OPA2544T",
                      157.48, 259.08, unit=3, lcsc="C1346208",
                      ref_offset=(2.5, -9.5), val_offset=(2.5, 9.5))
    p_2inp = u605_b.pin("7")
    p_2inn = u605_b.pin("8")
    p_2out = u605_b.pin("9")
    sb.wire(p_2inp, (snap(p_2inp[0] - 5.08), p_2inp[1]))
    sb.gnd((snap(p_2inp[0] - 5.08), p_2inp[1]), dy=2.54)

    r635 = sb.place("Device:R", "R635", "10.0k 0.1%", 129.54, p_2inn[1], rot=90,
                    fp=FP_R0402, lcsc="C25744", ref_offset=(0.0, -2.6), val_offset=(0.0, 2.6))
    sb.glabel("V_POS_RAW", r635.pin("1"), angle=180, dx=-5.08)
    sb.wire(r635.pin("2"), p_2inn)

    fb_b_y = 243.84
    r636 = sb.place("Device:R", "R636", "10.0k 0.1%", 165.10, fb_b_y, rot=90,
                    fp=FP_R0402, lcsc="C25744", ref_offset=(0.0, -2.6), val_offset=(0.0, 2.6))
    sb.wire_path([p_2inn, (144.78, p_2inn[1]), (144.78, fb_b_y), r636.pin("1")])
    sb.junction((144.78, p_2inn[1]))
    sb.wire_path([r636.pin("2"), (182.88, fb_b_y), (182.88, p_2out[1]), p_2out])
    sb.junction((182.88, p_2out[1]))

    c633 = sb.place("Device:C", "C633", "100pF C0G", 165.10, 236.22, rot=90,
                    fp=FP_C0402, lcsc="C1546", ref_offset=(0.0, -3.0), val_offset=(0.0, 3.0))
    sb.wire_path([(144.78, fb_b_y), (144.78, 236.22), c633.pin("1")])
    sb.junction((144.78, fb_b_y))
    sb.wire_path([c633.pin("2"), (182.88, 236.22), (182.88, fb_b_y)])
    sb.junction((182.88, fb_b_y))

    sb.wire((182.88, p_2out[1]), (228.60, p_2out[1]))
    # SMBJ12CA TVS clamp (rot=270: pin 1 TOP, pin 2 BOTTOM -> ZERO short!)
    d604 = sb.place("Device:D_TVS", "D604", "SMBJ12CA", 215.90, snap(p_2out[1] + 10.16), rot=270,
                    fp=FP_SMB, lcsc="C113513", ref_offset=(8.0, -1.2), val_offset=(8.0, 1.2))
    sb.wire((d604.x, p_2out[1]), d604.pin("1"))
    sb.junction((d604.x, p_2out[1]))
    sb.gnd(d604.pin("2"), dy=2.54)

    j603 = sb.place("Connector:Conn_01x01_Socket", "J603", "V_NEG (4mm)", 238.76, p_2out[1],
                    fp=FP_BANANA, ref_offset=(0.0, -4.5), val_offset=(0.0, 5.0))
    sb.wire((228.60, p_2out[1]), j603.pin("1"))

    j604 = sb.place("Connector:Conn_01x01_Socket", "J604", "PSU_GND (4mm)", 238.76, 226.06,
                    fp=FP_BANANA, ref_offset=(0.0, -4.5), val_offset=(0.0, 5.0))
    sb.wire(j604.pin("1"), (228.60, 226.06))
    sb.gnd((228.60, 226.06), dy=2.54)

    # =========================================================================
    # SECTION 4: Thermal Sensor (TMP102 0x48), I2C Pull-Ups & Switched BIST Loads
    # =========================================================================
    sb.section_box(264.16, 160.02, 401.32, 243.84, "4. THERMAL (TMP102 0x48), I2C PULL-UPS & HW-GUARDED BIST LOADS")

    # 4A: U609 TMP102AIDRLR (I2C 0x48: ADD0=GND, <5mm from OPA2544T)
    u609 = sb.place("nearlybench_lcsc:TMP102AIDRLR", "U609", "TMP102 (0x48)",
                    304.80, 177.80, lcsc="C99269",
                    ref_offset=(0.0, -7.5), val_offset=(0.0, 8.0))
    sb.glabel("I2C_SCL", u609.pin("1"), angle=180, dx=-5.08)
    sb.wire(u609.pin("2"), (snap(u609.pin("2")[0] - 5.08), u609.pin("2")[1]))
    sb._pwr_idx += 1
    sb.place("power:GND", f"#PWR07{sb._pwr_idx:02d}", "GND",
             snap(u609.pin("2")[0] - 5.08), u609.pin("2")[1],
             rot=270, fp="", hide_ref=True, hide_val=True)
    sb.no_connect(u609.pin("3"))
    sb.glabel("I2C_SDA", u609.pin("6"), angle=0, dx=5.08)
    sb.glabel("3V3_DIG", u609.pin("5"), angle=0, dx=5.08)
    sb.wire(u609.pin("4"), (snap(u609.pin("4")[0] + 5.08), u609.pin("4")[1]))
    sb._pwr_idx += 1
    sb.place("power:GND", f"#PWR07{sb._pwr_idx:02d}", "GND",
             snap(u609.pin("4")[0] + 5.08), u609.pin("4")[1],
             rot=90, fp="", hide_ref=True, hide_val=True)

    # I2C Bus 4.7k Pull-Ups & local decoupling cleanly INSIDE Section 4 box (y=180.34, horizontal 3V3_DIG bus!)
    sb.wire((358.14, 170.18), (388.62, 170.18))
    sb.glabel("3V3_DIG", (358.14, 170.18), angle=180)
    for rx, net_n, rref in [(363.22, "I2C_SCL", "R640"), (375.92, "I2C_SDA", "R641")]:
        rr = sb.place("Device:R", rref, "4.7k", rx, 177.80, fp=FP_R0402, lcsc="C25900",
                      ref_offset=(4.8, -1.2), val_offset=(4.8, 1.2))
        sb.wire((rx, 170.18), rr.pin("1"))
        sb.junction((rx, 170.18))
        sb.glabel(net_n, rr.pin("2"), angle=270, dy=2.54)
    c640 = sb.place("Device:C", "C640", "100nF", 388.62, 177.80, fp=FP_C0402, lcsc="C1525",
                    ref_offset=(6.0, -1.2), val_offset=(6.0, 1.2))
    sb.wire((c640.x, 170.18), c640.pin("1"))
    sb.gnd(c640.pin("2"), dy=2.54)

    # 4B: BIST Load 1 — PE0 (LOAD_100R_EN) -> 100R 0.5W on V_POS_OUT (50mA @ 5V)
    sb.note("PE0 100R V+ Load (50mA@5V) & PE1 10R V_PWR Pulse Load (RC <=50ms HW Guard!):", 266.70, 200.66, size=1.02, bold=True)
    q603 = sb.place("Transistor_FET:2N7002", "Q603", "2N7002", 297.18, 226.06,
                    fp=FP_SOT23, lcsc="C8545", ref_offset=(9.0, -1.5), val_offset=(9.0, 1.5))
    sb.gnd(q603.pin("2"), dy=2.54)
    r650 = sb.place("Device:R", "R650", "100R 0.5W", q603.pin("3")[0], 213.36,
                    fp=FP_R1206, lcsc="C25458", ref_offset=(8.0, -1.2), val_offset=(8.0, 1.2))
    sb.glabel("V_POS_OUT", r650.pin("1"), angle=180, dx=-5.08)
    sb.wire(r650.pin("2"), q603.pin("3"))
    sb.wire(q603.pin("1"), (284.48, q603.pin("1")[1]))
    sb.glabel("LOAD_100R_EN", (284.48, q603.pin("1")[1]), angle=180)
    r653 = sb.place("Device:R", "R653", "100k", 287.02, 233.68, fp=FP_R0402, lcsc="C25741",
                    ref_offset=(-5.5, -1.2), val_offset=(-5.5, 1.2))
    sb.wire((r653.x, q603.pin("1")[1]), r653.pin("1"))
    sb.junction((r653.x, q603.pin("1")[1]))
    sb.gnd(r653.pin("2"), dy=2.54)

    # 4C: BIST Load 2 — PE1 (LOAD_10R_PULSE) -> AC-Coupled 1uF + 47k RC One-Shot (<=50ms HW Guard!) -> AO3400A -> 10R 2W!
    q604 = sb.place("Transistor_FET:AO3400A", "Q604", "AO3400A", 378.46, 226.06,
                    fp=FP_SOT23, lcsc="C20917", ref_offset=(9.0, -1.5), val_offset=(9.0, 1.5))
    sb.gnd(q604.pin("2"), dy=2.54)
    r651 = sb.place("Device:R", "R651", "10R 2W 2512", q604.pin("3")[0], 213.36,
                    fp=FP_R2512, lcsc="C25456", ref_offset=(8.8, -1.2), val_offset=(8.8, 1.2))
    sb.glabel("V_PWR_OUT", r651.pin("1"), angle=180, dx=-5.08)
    sb.wire(r651.pin("2"), q604.pin("3"))

    g604_y = q604.pin("1")[1]
    c650 = sb.place("Device:C", "C650", "1uF", 342.90, g604_y, rot=90,
                    fp=FP_C0603, lcsc="C15849", ref_offset=(0.0, -3.0), val_offset=(0.0, 3.0))
    sb.glabel("LOAD_10R_PULSE", c650.pin("1"), angle=180, dx=-5.08)
    sb.wire(c650.pin("2"), q604.pin("1"))

    r652 = sb.place("Device:R", "R652", "47k", 355.60, 233.68, fp=FP_R0402, lcsc="C25792",
                    ref_offset=(-5.2, -1.2), val_offset=(-5.2, 1.2))
    sb.wire((r652.x, g604_y), r652.pin("1"))
    sb.junction((r652.x, g604_y))
    sb.gnd(r652.pin("2"), dy=2.54)

    d650 = sb.place("Device:D_Schottky", "D650", "B5819W", 365.76, 233.68, rot=270,
                    fp=FP_SOD123, lcsc="C8598", ref_offset=(5.5, -1.2), val_offset=(5.5, 1.2))
    sb.wire((d650.x, g604_y), d650.pin("1"))
    sb.junction((d650.x, g604_y))
    sb.gnd(d650.pin("2"), dy=2.54)

    out_path = PROJ_DIR / "06_prog_psu_and_thermal.kicad_sch"
    sb.write(out_path)
    print(f"Wrote Page 7 (06_prog_psu_and_thermal): {out_path}")


if __name__ == "__main__":
    build_sheet06()
