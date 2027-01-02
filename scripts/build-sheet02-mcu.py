#!/usr/bin/env python3
"""Capture Page 3 (02_mcu_clocks_qspi_sd.kicad_sch) for NearlyBench Rev1.

Sections on A3 Landscape:
  1. U1 WCH CH32H417QEU6 (QFN-128 + EP = 129 pins) — 100% pinout-audited mapping
  2. Power Decoupling Bank (3V3_DIG, VIO18=3.3V via R216 0R, VDDK/VDD12A 1.2V, SI-01 3V3_ANA/VREFP)
  3. U201 W25Q64JVSSIQ 8 MB QSPI NOR Flash (USB MSC staging + OTP FRU/Cal SecReg #1/#2)
  4. J_PROG (DNP 2x4 2.54mm staggered friction-lock pogo/SWD/ISP — Option 1)
  5. J_SD (DNP TF-01A SPI3 microSD slot — Master Auto-Flasher + multi-GB logger)
  6. Clocks (25.000MHz HSE + 32.768kHz LSE), NRST/USER buttons, Status LEDs & I2C pull-ups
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
FP_LED0603 = "LED_SMD:LED_0603_1608Metric"
FP_XTAL3225 = "Crystal:Crystal_SMD_3225-4Pin_3.2x2.5mm"
FP_XTAL3215 = "Crystal:Crystal_SMD_3215-2Pin_3.2x1.5mm"
FP_SW_TACT = "Button_Switch_SMD:SW_SPST_TL3342"
FP_J_PROG = "nearlybench_custom:J_PROG_2x4_2.54mm_Staggered_Pogo"


def uid(key: str) -> str:
    return str(uuid.uuid5(uuid.NAMESPACE_URL, f"https://nearlybench.org/rev1/{key}"))


# Exhaustive, conflict-free 129-pin map for CH32H417QEU6 (QFN-128 + EP)
# Value is either net name, "GND", "NC" (explicit no_connect)
MCU_PIN_MAP: dict[str, str] = {
    # Left side (Pins 1..65)
    "1": "ETH_LED_LINK",         # PE2
    "2": "ETH_LED_ACT",          # PE3
    "3": "DIO_DIR0",             # PE4
    "4": "DIO_DIR1",             # PE5 (SWDIO_DIR)
    "5": "DIO_PU_4K7_EN",        # PE6 (active-HIGH via Q702 2N7002 -> Q701 AO3401A; safe at 1.8/3.3/5.0V!)
    "6": "3V3_DIG",              # VDDIO
    "7": "3V3_DIG",              # VBAT
    "8": "SD_CD_N",              # PC13
    "9": "LSE_X32KI",            # PC14
    "10": "LSE_X32KO",           # PC15
    "11": "VDDK_1V2",            # VDDK (internal 1.2V core LDO cap ONLY!)
    "12": "ETH_MDIR_N",          # MDIRN
    "13": "ETH_MDIR_P",          # MDIRP
    "14": "ETH_MDIT_N",          # MDITN
    "15": "ETH_MDIT_P",          # MDITP
    "16": "3V3_DIG",             # VDD33
    "17": "QSPI_IO3",            # PF6
    "18": "QSPI_IO2",            # PF7
    "19": "QSPI_IO0",            # PF8
    "20": "QSPI_IO1",            # PF9
    "21": "DIO_DIR2",            # PF10
    "22": "GND",                 # VSS
    "23": "HSE_XI",              # XI (25.000 MHz +/-50ppm)
    "24": "HSE_XO",              # XO
    "25": "NRST",                # NRST
    "26": "SCOPE_HSADC0",        # PC0 (20 MSPS HSADC0 — guard w/ L1 GND!)
    "27": "LED_GRN",             # PC1
    "28": "LED_RED",             # PC2
    "29": "DMM_CAL_EN",          # PC3 (isolates CAL_BUS from DMM_EXC_NODE)
    "30": "3V3_DIG",             # VDDIO
    "31": "GND",                 # VSSA
    "32": "VREFP_ANA",           # VREFP (RC-filtered 3V3_ANA — SI-01)
    "33": "3V3_ANA",             # VDD33A (dedicated LP5907 — SI-01)
    "34": "AFE_CH1_SEL0",        # PA0
    "35": "AFE_CH1_SEL1",        # PA1
    "36": "AFE_CH2_SEL0",        # PA2
    "37": "DMM_ADC",             # PA3
    "38": "3V3_DIG",             # VDDIO
    "39": "AWG_DAC1",            # PA4
    "40": "AWG_DAC2",            # PA5
    "41": "SCOPE_ADC1",          # PA6
    "42": "SCOPE_ADC2",          # PA7
    "43": "VBUS_5V_ADC",         # PC4 (11:1 USB1 sense)
    "44": "VBUS_PD_ADC",         # PC5 (11:1 J3 PD sense)
    "45": "DMM_OHM_EN_N",        # PB0 (active-LOW enables 2.500V Ohms excitation)
    "46": "CAL_MUX_S0",          # PB1
    "47": "QSPI_CLK",            # PB2
    "48": "DIO_DIR3",            # PF11
    "49": "I2C_SCL",             # PF12 (I2C4_SCL AF2 — verified DS Table 2-2-6; UHSIF_PORT0=NC!)
    "50": "I2C_SDA",             # PF13 (I2C4_SDA AF2 — verified DS Table 2-2-6; UHSIF_PORT1=NC!)
    "51": "3V3_DIG",             # VDDIO
    "52": "CS_MCP4251_N",        # PE7
    "53": "DIO_DIR7",            # PE8
    "54": "BTN_USER_N",          # PE9
    "55": "NC",                  # PE10 (UHSIF ctrl spare)
    "56": "CS_EXT_ADC_N",        # PE11
    "57": "NC",                  # PE12 (UHSIF ctrl spare)
    "58": "NC",                  # PE13 (UHSIF ctrl spare)
    "59": "NC",                  # PE14 (UHSIF ctrl spare)
    "60": "CS_SD_N",             # PE15 (DNP J_SD CS#)
    "61": "UHSIF_WR_RDY",        # PB10
    "62": "NC",                  # PB11 (UHSIF ctrl spare)
    "63": "VIO18_3V3",           # VIO18 (shorted to 3V3_DIG via R216 0R per RM p.15; FW VSEL_VIO18=111b)
    "64": "3V3_DIG",             # VDDIO
    "65": "NC",                  # PB12 (UHSIF ctrl spare)
    # Right side (Pins 66..129)
    "66": "NC",                  # PB13
    "67": "NC",                  # PB14
    "68": "DIO_DIR4",            # PB15 (VDDIO FT GPIO — moved from PF12; PB15 has no I2C AF!)
    "69": "CAL_MUX_S2",          # PD8
    "70": "UHSIF_CLK",           # PD9 (CLKREMAP3, 22R series on Sheet 08)
    "71": "UHSIF_D0",            # PD10
    "72": "UHSIF_D1",            # PD11
    "73": "UHSIF_D2",            # PD12
    "74": "UHSIF_D3",            # PD13
    "75": "UHSIF_D4",            # PD14
    "76": "UHSIF_D5",            # PD15
    "77": "UHSIF_D6",            # PF0
    "78": "UHSIF_D7",            # PF1
    "79": "UHSIF_D8",            # PF2
    "80": "VDDK_1V2",            # VDDK
    "81": "VIO18_3V3",           # VIO18 (3.3V via R216 0R)
    "82": "3V3_DIG",             # VDDIO
    "83": "UHSIF_D9",            # PC6 (SWPMI_SWP_TBYP)
    "84": "UHSIF_D10",           # PC7
    "85": "UHSIF_D11",           # PC8
    "86": "UHSIF_D12",           # PC9
    "87": "BIST_STEP_PWM",       # PA8 (TIM1_CH1 fast-edge step)
    "88": "USART1_TX",           # PA9
    "89": "USART1_RX",           # PA10
    "90": "USBFS_DM",            # PA11 (USB1 12Mbps FS D- & ROM ISP; 100k PD)
    "91": "USBFS_DP",            # PA12 (USB1 12Mbps FS D+ & ROM ISP; 100k PD; HI via 1k across NRST -> ISP)
    "92": "UHSIF_D13",           # PA13
    "93": "3V3_DIG",             # VDD33
    "94": "UHSIF_D14",           # PA14
    "95": "UHSIF_D15",           # PA15
    "96": "SPI3_SCK",            # PC10
    "97": "SPI3_MISO",           # PC11
    "98": "SPI3_MOSI",           # PC12
    "99": "DIO0",                # PD0
    "100": "DIO1",               # PD1
    "101": "DIO2",               # PD2
    "102": "DIO3",               # PD3
    "103": "DIO4",               # PD4
    "104": "DIO5",               # PD5
    "105": "VIO18_3V3",          # VIO18 (3.3V via R216 0R)
    "106": "DIO6",               # PD6
    "107": "DIO7",               # PD7
    "108": "VREF_SEL_3V3",       # PF3 (to Page 2 Q103!)
    "109": "VREF_SEL_5V",        # PF4 (to Page 2 Q104!)
    "110": "VREF_EN",            # PF5 (to Page 2 U104.EN!)
    "111": "LOAD_100R_EN",       # PE0
    "112": "LOAD_10R_PULSE",     # PE1 (AC-coupled RC one-shot <=50ms)
    "113": "DIO_DIR6",           # PF14
    "114": "3V3_DIG",            # VDDIO
    "115": "USB_PD_INT_N",       # PB3 (HUSB238A INT_N active-LOW IRQ from Page 2)
    "116": "V_BIP_MUTE",         # PB4 (active-HIGH cold-boot 0.00V clamp on V+/V- OPA2544; 100k PU -> SAFE at reset!)
    "117": "CAL_MUX_S1",         # PB5
    "118": "QSPI_CS_N",          # PB6
    "119": "DIO_DIR5",           # PB7 (VDDIO FT GPIO — moved from PF13; I2C4 moved to PF12/PF13!)
    "120": "SWCLK",              # PB8 (WCH RV-SWD — USBHS unconnected!)
    "121": "SWDIO",              # PB9
    "122": "GND",                # VSS
    "123": "USBSS_TX_N",         # SSTXB
    "124": "USBSS_TX_P",         # SSTXA
    "125": "VDD12A_USBSS",       # VDD12A (internal 1.2V USBSS cap ONLY!)
    "126": "USBSS_RX_N",         # SSRXB
    "127": "USBSS_RX_P",         # SSRXA
    "128": "3V3_DIG",            # VDD33
    "129": "GND",                # EP Thermal Pad (4x4 via array to L2 GND)
}


def build_sheet02() -> None:
    sb = SheetBuilder(
        slug="02_mcu_clocks_qspi_sd",
        title="02 - CH32H417QEU6 MCU, Clocks, QSPI, J_PROG & J_SD",
        page_num=3,
        root_uuid=uid("root"),
        sheet_box_uuid=uid("sheet_box:02_mcu_clocks_qspi_sd"),
        comment1="U1 CH32H417QEU6 | 25MHz HSE | W25Q64 OTP FRU | DNP J_PROG & J_SD",
        comment2="Page 3 of 9 — 95/104 I/Os mapped (0 conflicts); PB8/PB9 SWD live",
    )

    # =========================================================================
    # SECTION 1: U1 CH32H417QEU6 (Left-Center, x=17.78..215.90, y=17.78..220.98)
    # =========================================================================
    sb.section_box(17.78, 17.78, 215.90, 220.98, "1. WCH CH32H417QEU6 DUAL RISC-V MCU (QFN-128 + EP, 480MHz V5F + 120MHz V3F)")
    sb.note("VDDK/VDD12A = 1.2V LDO caps ONLY (NEVER tie to 3.3V)! VIO18 tied to 3V3_DIG via R216 (0R); FW sets VSEL_VIO18=111b.", 20.32, 24.0, size=1.02)

    u1 = sb.place(
        "nearlybench_lcsc:CH32H417QEU6_C49363240", "U1", "CH32H417QEU6",
        119.38, 121.92, lcsc="C49363240",
        ref_offset=(0.0, -86.5), val_offset=(0.0, 86.5),
    )

    # Wire every single one of the 129 pins cleanly with zero overlap!
    assert len(MCU_PIN_MAP) == 129
    for pnum, net in MCU_PIN_MAP.items():
        pt = u1.pin(pnum)
        is_left = pt[0] < u1.x
        if net == "NC":
            sb.no_connect(pt)
        elif net == "GND":
            # Short stub outwards -> global label GND? No, use real power:GND offset slightly cleanly?
            # Since pins are 2.54mm vertical pitch, a horizontal stub + glabel? No, for GND on 2.54mm pitch
            # use a short stub + local wire to a clean vertical GND rail on left/right!
            # Actually let's use a 7.62mm stub outwards + `GND` via `gnd()` ONLY where vertically clear,
            # OR collect GND pins on a clean vertical GND bus? Wait: pins 22, 31 are isolated on left,
            # 122, 129 on right — let's check neighbors: 22 is between 21 & 23 (2.54mm apart!), so a GND
            # symbol directly at y+2.54 would collide with pin 23!
            # Cleanest zero-collision schematic style for 128-pin QFN: attach global_label `GND`? No,
            # in KiCad `GND` is a power net — attach a short stub to a dedicated `GND` bus on left/right
            # OR just drop `power:GND` at the far end of a stub? Wait: `power:GND` has height ~4mm!
            # Let's check exact Y of all 4 GND pins:
            #   Left: pin 22 (y=93.98), pin 31 (y=116.84)
            #   Right: pin 129 (y=41.91, TOPMOST!), pin 122 (y=59.69)
            # If we use global_label "GND_MCU" tied to `power:GND`? NO — KiCad links net `"GND"` directly if
            # we place a `power:GND` at the end of a clean routed wire outside the label column!
            if is_left:
                # Route out past label column to x=33.02 vertical GND trunk
                # Wait: global_labels on left go from x=73.66 leftwards (~20mm -> x=53..73).
                # Even cleaner: put global_label "GND" — wait, KiCad treats label "GND" as the EXACT SAME
                # net as `power:GND`! Let's verify: YES, in KiCad global label "GND" == power symbol "GND"!
                # Wait: to avoid `[multiple_net_names]` or style confusion, routing pins 22, 31, 122, 129
                # with a tiny 5.08mm stub to a `global_label "GND"` (or `power:GND` rotated 90/270!)
                # OH!! `power:GND` rotated 90° (pointing LEFT) or 270° (pointing RIGHT) is only 2.54mm tall!!
                sb.wire(pt, (snap(pt[0] - 5.08), pt[1]))
                sb._pwr_idx += 1
                sb.place("power:GND", f"#PWR03{sb._pwr_idx:02d}", "GND",
                         snap(pt[0] - 5.08), pt[1], rot=270, fp="", hide_ref=True, hide_val=True)
            else:
                sb.wire(pt, (snap(pt[0] + 5.08), pt[1]))
                sb._pwr_idx += 1
                sb.place("power:GND", f"#PWR03{sb._pwr_idx:02d}", "GND",
                         snap(pt[0] + 5.08), pt[1], rot=90, fp="", hide_ref=True, hide_val=True)
        else:
            # Clean 5.08mm stub + global_label pointing cleanly away from U1 body
            if is_left:
                sb.glabel(net, pt, angle=180, dx=-5.08)
            else:
                sb.glabel(net, pt, angle=0, dx=5.08)

    # =========================================================================
    # SECTION 2: MCU Power Decoupling Bank (x=220.98..401.32, y=17.78..73.66)
    # =========================================================================
    sb.section_box(220.98, 17.78, 401.32, 73.66, "2. MCU DECOUPLING (3V3_DIG, VIO18=3V3 VIA R216 0R, VDDK/VDD12A 1.2V & SI-01 VREFP)")

    # Sub-bank A: 3V3_DIG bulk (2x 10uF at main VDD33 Pin 16 & VDDIO Pin 64) + 7x 100nF (1 per VDD33/VDDIO/VBAT)
    rail_y = 30.48
    sb.glabel("3V3_DIG", (236.22, rail_y), angle=180)
    sb.wire((236.22, rail_y), (322.58, rail_y))
    dig_caps = [
        ("C205", "10uF", FP_C0603, "C19702"),
        ("C226", "10uF", FP_C0603, "C19702"),
        ("C206", "100nF", FP_C0402, "C1525"),
        ("C207", "100nF", FP_C0402, "C1525"),
        ("C208", "100nF", FP_C0402, "C1525"),
        ("C209", "100nF", FP_C0402, "C1525"),
        ("C210", "100nF", FP_C0402, "C1525"),
        ("C211", "100nF", FP_C0402, "C1525"),
        ("C227", "100nF", FP_C0402, "C1525"),
    ]
    for i, (cref, cval, cfp, clcsc) in enumerate(dig_caps):
        cx = snap(241.30 + i * 10.16)
        cc = sb.place("Device:C", cref, cval, cx, 40.64, fp=cfp, lcsc=clcsc,
                      ref_offset=(3.2, -1.2), val_offset=(3.2, 1.2))
        sb.wire((cx, rail_y), cc.pin("1"))
        if i < len(dig_caps) - 1:
            sb.junction((cx, rail_y))
        sb.gnd(cc.pin("2"), dy=2.54)

    # Sub-bank B: SI-01 Isolated 3V3_ANA (C228 100nF at Pin 33 VDD33A) -> 10R R201 -> VREFP_ANA (C212 1uF + C213 100nF)
    sb.glabel("3V3_ANA", (342.90, rail_y), angle=180)
    r201 = sb.place("Device:R", "R201", "10R 1%", 358.14, rail_y, rot=90, fp=FP_R0402, lcsc="C25077",
                    ref_offset=(0.0, -2.8), val_offset=(0.0, 2.8))
    sb.wire((342.90, rail_y), r201.pin("1"))
    c228 = sb.place("Device:C", "C228", "100nF", 347.98, 40.64, fp=FP_C0402, lcsc="C1525",
                    ref_offset=(3.2, -1.2), val_offset=(3.2, 1.2))
    sb.wire((347.98, rail_y), c228.pin("1"))
    sb.junction((347.98, rail_y))
    sb.gnd(c228.pin("2"), dy=2.54)
    sb.wire(r201.pin("2"), (386.08, rail_y))
    sb.pwr_flag((365.76, rail_y), dy=-5.08)
    sb.junction((365.76, rail_y))
    sb.glabel("VREFP_ANA", (386.08, rail_y), angle=0)
    for cx, cref, cval, clcsc in [(370.84, "C212", "1uF", "C52923"), (381.00, "C213", "100nF", "C1525")]:
        cc = sb.place("Device:C", cref, cval, cx, 40.64, fp=FP_C0402, lcsc=clcsc,
                      ref_offset=(3.2, -1.2), val_offset=(3.2, 1.2))
        sb.wire((cx, rail_y), cc.pin("1"))
        sb.junction((cx, rail_y))
        sb.gnd(cc.pin("2"), dy=2.54)

    # Sub-bank C (bottom row of Section 2): Internal 1.2V LDO caps (VDDK, VDD12A) + VIO18_3V3 shorted to 3V3_DIG via R216 0R!
    ldo_y = 53.34
    for x_start, net, caps in [
        (238.76, "VDDK_1V2", [("C214", "2.2uF", "C23630"), ("C215", "100nF", "C1525"), ("C229", "100nF", "C1525")]),
        (289.56, "VDD12A_USBSS", [("C216", "2.2uF", "C23630"), ("C217", "100nF", "C1525")]),
    ]:
        sb.glabel(net, (x_start, ldo_y), angle=180)
        end_x = snap(x_start + (len(caps) - 1) * 10.16 + 5.08)
        sb.wire((x_start, ldo_y), (end_x, ldo_y))
        for i, (cref, cval, clcsc) in enumerate(caps):
            cx = snap(x_start + 5.08 + i * 10.16)
            cc = sb.place("Device:C", cref, cval, cx, 60.96, fp=FP_C0402, lcsc=clcsc,
                          ref_offset=(2.6, -1.2), val_offset=(2.6, 1.2))
            sb.wire((cx, ldo_y), cc.pin("1"))
            if i < len(caps) - 1:
                sb.junction((cx, ldo_y))
            sb.gnd(cc.pin("2"), dy=2.54)

    # VIO18_3V3: Shorted to 3V3_DIG via R216 (0R 0603, populated) per CH32H417RM p.15 Note 1 + 2.2uF + 3x 100nF caps!
    sb.glabel("3V3_DIG", (325.12, ldo_y), angle=180)
    r216 = sb.place("Device:R", "R216", "0R (VIO18=3V3)", 335.28, ldo_y, rot=90,
                    fp="Resistor_SMD:R_0603_1608Metric", lcsc="C21189",
                    ref_offset=(0.0, -2.8), val_offset=(0.0, 2.8))
    sb.wire((325.12, ldo_y), r216.pin("1"))
    sb.wire(r216.pin("2"), (386.08, ldo_y))
    sb.glabel("VIO18_3V3", (386.08, ldo_y), angle=0)
    for i, (cref, cval, clcsc) in enumerate([
        ("C218", "2.2uF", "C23630"), ("C219", "100nF", "C1525"),
        ("C220", "100nF", "C1525"), ("C230", "100nF", "C1525"),
    ]):
        cx = snap(347.98 + i * 10.16)
        cc = sb.place("Device:C", cref, cval, cx, 60.96, fp=FP_C0402, lcsc=clcsc,
                      ref_offset=(2.6, -1.2), val_offset=(2.6, 1.2))
        sb.wire((cx, ldo_y), cc.pin("1"))
        sb.junction((cx, ldo_y))
        sb.gnd(cc.pin("2"), dy=2.54)

    # =========================================================================
    # SECTION 3: U201 W25Q64JVSSIQ 8 MB QSPI NOR Flash (x=220.98..401.32, y=78.74..132.08)
    # =========================================================================
    sb.section_box(220.98, 78.74, 401.32, 132.08, "3. W25Q64JVSSIQ 8MB QSPI FLASH (USB MSC STAGING + OTP FRU/CAL SECREG #1/#2)")
    sb.note("SecReg #1 (0x1000) = Immutable Board FRU (Serial/HW rev/CRC); SecReg #2 (0x2000) = Factory Golden Cal.", 223.52, 85.0, size=1.10)

    u201 = sb.place("nearlybench_lcsc:W25Q64JVSSIQ_C179171", "U201", "W25Q64JVSSIQ",
                    307.34, 109.22, lcsc="C179171",
                    ref_offset=(0.0, -9.5), val_offset=(0.0, 9.5))

    # Left pins of W25Q64: 1=~{CS}, 2=DO(IO1), 3=WP#(IO2), 4=GND
    sb.glabel("QSPI_CS_N", u201.pin("1"), angle=180, dx=-17.78)
    sb.glabel("QSPI_IO1", u201.pin("2"), angle=180, dx=-17.78)
    sb.glabel("QSPI_IO2", u201.pin("3"), angle=180, dx=-17.78)
    sb.wire(u201.pin("4"), (snap(u201.pin("4")[0] - 5.08), u201.pin("4")[1]))
    sb.gnd((snap(u201.pin("4")[0] - 5.08), u201.pin("4")[1]), dy=5.08)

    # 10k pull-up on CS# (R202) and WP# (R203) to 3V3_DIG
    r202 = sb.place("Device:R", "R202", "10k", snap(u201.pin("1")[0] - 10.16), 96.52,
                    fp=FP_R0402, lcsc="C25744", ref_offset=(-4.2, -1.2), val_offset=(-4.2, 1.2))
    sb.wire((r202.x, u201.pin("1")[1]), r202.pin("2"))
    sb.junction((r202.x, u201.pin("1")[1]))
    sb.glabel("3V3_DIG", r202.pin("1"), angle=180, dx=-2.54)

    r203 = sb.place("Device:R", "R203", "10k", snap(u201.pin("3")[0] - 10.16), 121.92,
                    fp=FP_R0402, lcsc="C25744", ref_offset=(-4.2, -1.2), val_offset=(-4.2, 1.2))
    sb.wire((r203.x, u201.pin("3")[1]), r203.pin("1"))
    sb.junction((r203.x, u201.pin("3")[1]))
    sb.glabel("3V3_DIG", r203.pin("2"), angle=180, dx=-2.54)

    # Right pins of W25Q64: 8=VCC, 7=HOLD#(IO3), 6=CLK, 5=DI(IO0)
    p201_vcc = u201.pin("8")
    c221 = sb.place("Device:C", "C221", "100nF", snap(p201_vcc[0] + 35.56), 114.30,
                    fp=FP_C0402, lcsc="C1525", ref_offset=(3.8, -1.2), val_offset=(3.8, 1.2))
    sb.wire(p201_vcc, (c221.x, p201_vcc[1]))
    sb.glabel("3V3_DIG", (c221.x, p201_vcc[1]), angle=0, dx=5.08)
    sb.wire((c221.x, p201_vcc[1]), c221.pin("1"))
    sb.junction((c221.x, p201_vcc[1]))
    sb.gnd(c221.pin("2"), dy=2.54)

    sb.glabel("QSPI_IO3", u201.pin("7"), angle=0, dx=17.78)
    sb.glabel("QSPI_CLK", u201.pin("6"), angle=0, dx=17.78)
    sb.glabel("QSPI_IO0", u201.pin("5"), angle=0, dx=17.78)

    # 10k pull-up on HOLD# (IO3, R204) cleanly above VCC
    r204 = sb.place("Device:R", "R204", "10k", snap(u201.pin("7")[0] + 7.62), 93.98,
                    fp=FP_R0402, lcsc="C25744", ref_offset=(3.5, -1.2), val_offset=(3.5, 1.2))
    sb.wire((r204.x, u201.pin("7")[1]), r204.pin("2"))
    sb.junction((r204.x, u201.pin("7")[1]))
    sb.glabel("3V3_DIG", r204.pin("1"), angle=0, dx=2.54)

    # =========================================================================
    # SECTION 4: J_PROG (DNP 2x4 2.54mm Staggered Friction-Lock Pogo/SWD/ISP)
    # =========================================================================
    sb.section_box(220.98, 137.16, 309.88, 220.98, "4. J_PROG (DNP 2x4 POGO/SWD/ISP)")
    sb.note("Option 1: 2.54mm staggered DNP ($0 BOM); 1:1 to Master DIO 0-5.", 223.52, 143.5, size=1.08)

    j_prog = sb.place(
        "Connector_Generic:Conn_02x04_Odd_Even", "J201", "J_PROG_2x4_DNP",
        266.70, 165.10, fp=FP_J_PROG, dnp=True,
        ref_offset=(0.0, -9.0), val_offset=(0.0, 11.5),
    )
    sb.glabel("SWCLK", j_prog.pin("1"), angle=180, dx=-7.62)
    sb.glabel("NRST", j_prog.pin("3"), angle=180, dx=-7.62)
    sb.glabel("USART1_RX", j_prog.pin("5"), angle=180, dx=-7.62)
    r205 = sb.place("Device:R", "R205", "1k", snap(j_prog.pin("7")[0] - 10.16), j_prog.pin("7")[1],
                    rot=90, fp=FP_R0402, lcsc="C11702", ref_offset=(0.0, -2.8), val_offset=(0.0, 2.8))
    sb.wire(j_prog.pin("7"), r205.pin("2"))
    sb.glabel("3V3_DIG", r205.pin("1"), angle=180, dx=-5.08)

    sb.glabel("SWDIO", j_prog.pin("2"), angle=0, dx=7.62)
    sb.glabel("BOOT_ISP", j_prog.pin("4"), angle=0, dx=7.62)
    sb.glabel("USART1_TX", j_prog.pin("6"), angle=0, dx=7.62)
    sb.wire(j_prog.pin("8"), (snap(j_prog.pin("8")[0] + 5.08), j_prog.pin("8")[1]))
    sb.gnd((snap(j_prog.pin("8")[0] + 5.08), j_prog.pin("8")[1]), dy=5.08)

    # Recessed BOOT_ISP tactile switch (SW203 -> 3V3_DIG) + 1k stub-isolation R215 (<2mm from PA12)
    sw203 = sb.place("Switch:SW_Push", "SW203", "BOOT_ISP", 248.92, 193.04,
                     fp=FP_SW_TACT, lcsc="C318884", ref_offset=(0.0, -3.5), val_offset=(0.0, 3.5))
    sb.glabel("3V3_DIG", sw203.pin("1"), angle=180, dx=-2.54)
    sb.wire(sw203.pin("2"), (264.16, 193.04))
    sb.wire((261.62, 193.04), (261.62, 185.42))
    sb.glabel("BOOT_ISP", (261.62, 185.42), angle=0, dx=2.54)
    sb.junction((261.62, 193.04))
    r215 = sb.place("Device:R", "R215", "1k", 271.78, 193.04, rot=90, fp=FP_R0402, lcsc="C11702",
                    ref_offset=(0.0, -2.5), val_offset=(0.0, 2.5))
    sb.wire((264.16, 193.04), r215.pin("1"))
    sb.glabel("USBFS_DP", r215.pin("2"), angle=0, dx=5.08)

    # Weak 100k pull-downs on USBFS_DP (PA12) & USBFS_DM (PA11) — keeps unplugged boot LOW without loading USBFS!
    r206 = sb.place("Device:R", "R206", "100k", 248.92, 204.47, fp=FP_R0402, lcsc="C25741",
                    ref_offset=(4.8, -1.2), val_offset=(4.8, 1.2))
    sb.glabel("USBFS_DP", r206.pin("1"), angle=180, dx=-2.54)
    sb.wire(r206.pin("2"), (snap(r206.pin("2")[0] + 2.54), r206.pin("2")[1]))
    sb._pwr_idx += 1
    sb.place("power:GND", f"#PWR03{sb._pwr_idx:02d}", "GND",
             snap(r206.pin("2")[0] + 2.54), r206.pin("2")[1],
             rot=90, fp="", hide_ref=True, hide_val=True)

    r207 = sb.place("Device:R", "R207", "100k", 284.48, 204.47, fp=FP_R0402, lcsc="C25741",
                    ref_offset=(4.8, -1.2), val_offset=(4.8, 1.2))
    sb.glabel("USBFS_DM", r207.pin("1"), angle=180, dx=-2.54)
    sb.wire(r207.pin("2"), (snap(r207.pin("2")[0] + 2.54), r207.pin("2")[1]))
    sb._pwr_idx += 1
    sb.place("power:GND", f"#PWR03{sb._pwr_idx:02d}", "GND",
             snap(r207.pin("2")[0] + 2.54), r207.pin("2")[1],
             rot=90, fp="", hide_ref=True, hide_val=True)

    sb.note("Hold SW203 (or J201 P4=HI) + NRST -> wchisp USB1 ROM ISP (QFN128 USB=PA11/12; PA9/10=USART1 debug).", 223.52, 217.5, size=0.92)

    # =========================================================================
    # SECTION 5: J_SD (DNP TF-01A SPI3 MicroSD Slot — Master Auto-Flasher)
    # =========================================================================
    sb.section_box(314.96, 137.16, 401.32, 243.84, "5. J_SD (DNP SPI3 MICROSD)")
    sb.note("DNP ($0 student); ~$0.35 Master Auto-Flasher.", 317.50, 143.5, size=1.08)

    j_sd = sb.place("nearlybench_lcsc:TF-01A", "J202", "J_SD_TF-01A_DNP", 360.68, 182.88,
                    lcsc="C91145", dnp=True, ref_offset=(0.0, -21.5), val_offset=(0.0, 22.0))

    sb.glabel("SPI3_MISO", j_sd.pin("7"), angle=180, dx=-7.62)
    sb.no_connect(j_sd.pin("8"))
    sb.no_connect(j_sd.pin("1"))
    sb.glabel("CS_SD_N", j_sd.pin("2"), angle=180, dx=-7.62)
    sb.glabel("SPI3_MOSI", j_sd.pin("3"), angle=180, dx=-7.62)
    # Route CLK down slightly to y=198.12 so R208 & SPI3_SCK have clean vertical space below SPI3_MOSI
    clk_p = j_sd.pin("5")
    r208 = sb.place("Device:R", "R208", "22R", snap(clk_p[0] - 10.16), snap(clk_p[1] + 5.08),
                    rot=90, fp=FP_R0402, lcsc="C25092", dnp=True,
                    ref_offset=(0.0, -2.6), val_offset=(0.0, 2.6))
    sb.wire_vh(clk_p, r208.pin("2"))
    sb.glabel("SPI3_SCK", r208.pin("1"), angle=180, dx=-2.54)

    # Right pins: 4=VDD, 9=CD (SD_CD_N), 6=VSS
    sb.glabel("3V3_DIG", j_sd.pin("4"), angle=0, dx=7.62)
    sb.glabel("SD_CD_N", j_sd.pin("9"), angle=0, dx=7.62)
    sb.wire(j_sd.pin("6"), (snap(j_sd.pin("6")[0] + 5.08), j_sd.pin("6")[1]))
    sb.gnd((snap(j_sd.pin("6")[0] + 5.08), j_sd.pin("6")[1]), dy=5.08)

    # Shield GND pins 10, 11 (bottom) and 12, 13 (top)
    sb.wire(j_sd.pin("10"), j_sd.pin("11"))
    sb.gnd(j_sd.pin("10"), dy=5.08)
    sb.wire(j_sd.pin("12"), j_sd.pin("13"))
    sb.wire_path([j_sd.pin("13"), (snap(j_sd.pin("13")[0] + 5.08), j_sd.pin("13")[1]),
                  (snap(j_sd.pin("13")[0] + 5.08), snap(j_sd.pin("13")[1] - 5.08))])
    sb._pwr_idx += 1
    sb.place("power:GND", f"#PWR03{sb._pwr_idx:02d}", "GND",
             snap(j_sd.pin("13")[0] + 5.08), snap(j_sd.pin("13")[1] - 5.08),
             rot=180, fp="", hide_ref=True, hide_val=True)

    # DNP 10uF + 100nF local SD decoupling at bottom of Section 5
    sd_cap_y = 223.52
    sb.glabel("3V3_DIG", (335.28, sd_cap_y), angle=180)
    sb.wire((335.28, sd_cap_y), (355.60, sd_cap_y))
    for cx, cref, cval, cfp, clcsc in [
        (342.90, "C222", "10uF", FP_C0603, "C19702"),
        (355.60, "C223", "100nF", FP_C0402, "C1525"),
    ]:
        cc = sb.place("Device:C", cref, cval, cx, 231.14, fp=cfp, lcsc=clcsc, dnp=True,
                      ref_offset=(3.5, -1.2), val_offset=(3.5, 1.2))
        sb.wire((cx, sd_cap_y), cc.pin("1"))
        if cx < 355.0:
            sb.junction((cx, sd_cap_y))
        sb.gnd(cc.pin("2"), dy=2.54)

    # =========================================================================
    # SECTION 6: Clocks (25MHz HSE + 32.768kHz LSE), Buttons, LEDs & I2C PUs
    # =========================================================================
    sb.section_box(17.78, 226.06, 274.32, 276.86, "6. 25MHz HSE, 32.768kHz LSE, NRST/USER BUTTONS, STATUS LEDS & I2C PULL-UPS")

    # 6A: 25.000 MHz +/-50ppm HSE Crystal (mandatory for CH32H417 100M ETH PHY & 480MHz PLL)
    x201 = sb.place("Device:Crystal", "X201", "25MHz +/-50ppm", 45.72, 241.30,
                    fp=FP_XTAL3225, lcsc="C9006", ref_offset=(0.0, -3.5), val_offset=(0.0, 3.5))
    sb.glabel("HSE_XI", x201.pin("1"), angle=180, dx=-7.62)
    sb.glabel("HSE_XO", x201.pin("2"), angle=0, dx=7.62)
    c201 = sb.place("Device:C", "C201", "18pF C0G", snap(x201.pin("1")[0] - 2.54), 254.00,
                    fp=FP_C0402, lcsc="C1552", ref_offset=(-5.5, -1.2), val_offset=(-5.5, 1.2))
    sb.wire((c201.x, 241.30), c201.pin("1"))
    sb.junction((c201.x, 241.30))
    sb.gnd(c201.pin("2"), dy=2.54)
    c202 = sb.place("Device:C", "C202", "18pF C0G", snap(x201.pin("2")[0] + 2.54), 254.00,
                    fp=FP_C0402, lcsc="C1552", ref_offset=(4.2, -1.2), val_offset=(4.2, 1.2))
    sb.wire((c202.x, 241.30), c202.pin("1"))
    sb.junction((c202.x, 241.30))
    sb.gnd(c202.pin("2"), dy=2.54)

    # 6B: 32.768 kHz LSE Crystal
    x202 = sb.place("Device:Crystal", "X202", "32.768kHz", 99.06, 241.30,
                    fp=FP_XTAL3215, lcsc="C32346", ref_offset=(0.0, -3.5), val_offset=(0.0, 3.5))
    sb.glabel("LSE_X32KI", x202.pin("1"), angle=180, dx=-7.62)
    sb.glabel("LSE_X32KO", x202.pin("2"), angle=0, dx=7.62)
    c203 = sb.place("Device:C", "C203", "12pF", snap(x202.pin("1")[0] - 2.54), 254.00,
                    fp=FP_C0402, lcsc="C1547", ref_offset=(-4.5, -1.2), val_offset=(-4.5, 1.2))
    sb.wire((c203.x, 241.30), c203.pin("1"))
    sb.junction((c203.x, 241.30))
    sb.gnd(c203.pin("2"), dy=2.54)
    c204 = sb.place("Device:C", "C204", "12pF", snap(x202.pin("2")[0] + 2.54), 254.00,
                    fp=FP_C0402, lcsc="C1547", ref_offset=(4.0, -1.2), val_offset=(4.0, 1.2))
    sb.wire((c204.x, 241.30), c204.pin("1"))
    sb.junction((c204.x, 241.30))
    sb.gnd(c204.pin("2"), dy=2.54)

    # 6C: NRST (10k PU + 100nF + SW201) & BTN_USER_N (10k PU + SW202)
    for bx, net, sw_ref, sw_val, r_ref, c_ref in [
        (144.78, "NRST", "SW201", "RESET", "R209", "C224"),
        (182.88, "BTN_USER_N", "SW202", "USER/CLONE", "R210", "C225"),
    ]:
        r_pu = sb.place("Device:R", r_ref, "10k", bx, 243.84, fp=FP_R0402, lcsc="C25744",
                        ref_offset=(-4.5, -1.2), val_offset=(-4.5, 1.2))
        sb.glabel("3V3_DIG", r_pu.pin("1"), angle=180, dx=-2.54)
        node_y = 251.46
        sb.wire(r_pu.pin("2"), (bx, node_y))
        sb.glabel(net, (bx, node_y), angle=180, dx=-5.08)
        sb.junction((bx, node_y))
        c_deb = sb.place("Device:C", c_ref, "100nF", bx, 259.08, fp=FP_C0402, lcsc="C1525",
                         ref_offset=(-4.5, -1.2), val_offset=(-4.5, 1.2))
        sb.wire((bx, node_y), c_deb.pin("1"))
        sb.gnd(c_deb.pin("2"), dy=2.54)
        sw = sb.place("Switch:SW_Push", sw_ref, sw_val, snap(bx + 12.70), node_y,
                      fp=FP_SW_TACT, lcsc="C318884", ref_offset=(0.0, -3.5), val_offset=(0.0, 3.5))
        sb.wire((bx, node_y), sw.pin("1"))
        sb.gnd(sw.pin("2"), dy=5.08)

    # 6D: Status LEDs (PC1=GRN PASS/READY, PC2=RED FAIL) & I2C4 Telemetry 4.7k Pull-Ups (PF12/PF13 AF2)
    for ly, net, r_ref, d_ref, d_val in [
        (241.30, "LED_GRN", "R211", "D201", "GREEN"),
        (254.00, "LED_RED", "R212", "D202", "RED"),
    ]:
        r_led = sb.place("Device:R", r_ref, "1k", 220.98, ly, rot=90, fp=FP_R0402, lcsc="C11702",
                         ref_offset=(0.0, -2.6), val_offset=(0.0, 2.6))
        sb.glabel(net, r_led.pin("1"), angle=180, dx=-2.54)
        led = sb.place("Device:LED", d_ref, d_val, 236.22, ly, rot=180, fp=FP_LED0603, lcsc="C2297",
                       ref_offset=(0.0, -3.2), val_offset=(0.0, 3.2))
        sb.wire(r_led.pin("2"), led.pin("A"))
        sb.gnd(led.pin("K"), dy=5.08)

    # I2C4 pull-ups (4.7k on I2C_SCL PF12 AF2 & I2C_SDA PF13 AF2 -> HUSB238A + 3x INA219/226 + TMP102)
    for ix, r_ref, net in [(254.00, "R213", "I2C_SCL"), (266.70, "R214", "I2C_SDA")]:
        rp = sb.place("Device:R", r_ref, "4.7k", ix, 248.92, fp=FP_R0402, lcsc="C25900",
                      ref_offset=(3.5, -1.2), val_offset=(3.5, 1.2))
        sb.glabel("3V3_DIG", rp.pin("1"), angle=180, dx=-2.54)
        sb.glabel(net, rp.pin("2"), angle=0, dx=2.54)

    out_path = PROJ_DIR / "02_mcu_clocks_qspi_sd.kicad_sch"
    sb.write(out_path)
    print(f"Wrote Page 3 (02_mcu_clocks_qspi_sd): {out_path}")


if __name__ == "__main__":
    build_sheet02()
