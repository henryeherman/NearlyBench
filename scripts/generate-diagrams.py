#!/usr/bin/env python3
# Copyright 2026 NearlyBench Contributors
# SPDX-License-Identifier: Apache-2.0
#
# Generates crisp, schematic-capture-ready high-DPI engineering diagrams in docs/diagrams/:
#   1. 01_power_tree_diagram.png                — Power-only diagram (Rev1 Isolated + nanoCH32H417)
#   2. 02_comm_bus_and_signals_diagram.png      — Communication bus & pinmux diagram with power domains
#   3. 03_software_and_trigger_architecture.png — Software hub, trigger pipeline & bring-up roadmap

from pathlib import Path
import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt
from matplotlib.patches import FancyBboxPatch, FancyArrowPatch

OUT_DIR = Path(__file__).resolve().parent.parent / "docs" / "diagrams"
OUT_DIR.mkdir(parents=True, exist_ok=True)

BG = "#F8FAFC"
TITLE_COLOR = "#0F172A"
SUBTITLE_COLOR = "#475569"

PALETTE = {
    "blue":   ("#EFF6FF", "#2563EB", "#1E3A8A"),
    "teal":   ("#F0FDFA", "#0D9488", "#134E4A"),
    "amber":  ("#FFFBEB", "#D97706", "#78350F"),
    "green":  ("#F0FDF4", "#16A34A", "#14532D"),
    "red":    ("#FEF2F2", "#DC2626", "#7F1D1D"),
    "purple": ("#FAF5FF", "#9333EA", "#581C87"),
    "slate":  ("#F1F5F9", "#475569", "#0F172A"),
    "orange": ("#FFF7ED", "#EA580C", "#7C2D12"),
}


def make_canvas(w, h, title, subtitle):
    fig, ax = plt.subplots(figsize=(w, h), dpi=200)
    fig.patch.set_facecolor(BG)
    ax.set_facecolor(BG)
    ax.set_xlim(0, 100)
    ax.set_ylim(0, 100)
    ax.axis("off")
    ax.text(1.8, 97.2, title, fontsize=14.5, fontweight="bold", color=TITLE_COLOR, va="top")
    ax.text(1.8, 93.0, subtitle, fontsize=9.0, color=SUBTITLE_COLOR, va="top")
    return fig, ax


def group_box(ax, x, y, w, h, label, theme="slate", dashed=False):
    fill, edge, txt = PALETTE[theme]
    ls = "--" if dashed else "-"
    patch = FancyBboxPatch(
        (x, y), w, h,
        boxstyle="round,pad=0.35,rounding_size=1.1",
        facecolor=fill, edgecolor=edge, linewidth=1.6, linestyle=ls, zorder=1
    )
    ax.add_patch(patch)
    ax.text(
        x + 1.1, y + h - 1.2, label,
        fontsize=8.8, fontweight="bold", color=txt, va="top", ha="left", zorder=3
    )


def block(ax, x, y, w, h, title, body="", theme="blue", title_size=8.2, body_size=7.0):
    fill, edge, txt = PALETTE[theme]
    patch = FancyBboxPatch(
        (x, y), w, h,
        boxstyle="round,pad=0.22,rounding_size=0.8",
        facecolor="#FFFFFF", edgecolor=edge, linewidth=1.35, zorder=2
    )
    ax.add_patch(patch)
    hdr_h = min(3.3, h * 0.36) if body else h
    if body:
        hdr = FancyBboxPatch(
            (x, y + h - hdr_h), w, hdr_h,
            boxstyle="round,pad=0.22,rounding_size=0.8",
            facecolor=fill, edgecolor=edge, linewidth=1.0, zorder=2.5
        )
        ax.add_patch(hdr)
        ax.text(
            x + w / 2, y + h - hdr_h / 2, title,
            fontsize=title_size, fontweight="bold", color=txt,
            ha="center", va="center", zorder=4
        )
        ax.text(
            x + w / 2, y + (h - hdr_h) / 2, body,
            fontsize=body_size, color="#1E293B",
            ha="center", va="center", linespacing=1.28, zorder=4
        )
    else:
        patch.set_facecolor(fill)
        ax.text(
            x + w / 2, y + h / 2, title,
            fontsize=title_size, fontweight="bold", color=txt,
            ha="center", va="center", linespacing=1.25, zorder=4
        )


def arrow(ax, x1, y1, x2, y2, label="", color="#334155", bidir=False, dashed=False,
          label_offset=(0.0, 1.5), rad=0.0):
    style = "<|-|>" if bidir else "-|>"
    ls = "--" if dashed else "-"
    conn = f"arc3,rad={rad}" if rad != 0.0 else "arc3,rad=0.0"
    arr = FancyArrowPatch(
        (x1, y1), (x2, y2),
        arrowstyle=style, mutation_scale=11,
        connectionstyle=conn,
        linewidth=1.5, color=color, linestyle=ls, zorder=5
    )
    ax.add_patch(arr)
    if label:
        mx = (x1 + x2) / 2 + label_offset[0]
        my = (y1 + y2) / 2 + label_offset[1]
        ax.text(
            mx, my, label, fontsize=6.8, fontweight="bold", color=color,
            ha="center", va="center",
            bbox=dict(boxstyle="round,pad=0.16", facecolor=BG, edgecolor="none", alpha=0.92),
            zorder=6
        )


# ---------------------------------------------------------------------------
# Diagram 1: POWER-ONLY DIAGRAM (KiCad Power Tree & Isolation Reference)
# ---------------------------------------------------------------------------
def draw_power_tree():
    fig, ax = make_canvas(
        14.5, 9.0,
        "1. Power-Only Diagram — Rev1 Isolated Power Tree & Live nanoCH32H417 Power Map",
        "Dedicated power distribution reference for KiCad schematic capture: voltage rails, current budgets, 1.5 kV moat, 5V-USB reduced-power OR-ing, and A-to-A safety."
    )

    # === TOP SECTION (y = 31..89): Target Rev1 1.5 kV Isolated PCB Power Tree ===
    group_box(ax, 1.5, 31.5, 16.5, 57.5, "HOST PWR (GND_HOST)", "slate")
    block(ax, 2.7, 72.0, 14.1, 12.5, "USB-C VBUS Input",
          "5V - 20V (up to 65W)\nTVS + LC EMI Filter\nNon-Cond. Cutout", "blue")
    block(ax, 2.7, 54.0, 14.1, 12.0, "HUSB238 PD Sink",
          "Requests 20V / 15V /\n12V / 9V / 5V PDO\n5V Fallback Safe", "amber")
    block(ax, 2.7, 35.0, 14.1, 13.0, "MP2315GJ Pre-Reg",
          "4.5V-28V -> 5V_HOST\nAlways-On Aux Feed\nfor 5V-Only Laptops", "teal")

    group_box(ax, 20.5, 31.5, 18.5, 57.5, "1.5 kV MOAT (2.5-3.0 mm)", "red", dashed=True)
    block(ax, 21.8, 63.0, 15.9, 21.0, "URB2424YMD-30WR3",
          "30W Isolated DC-DC Brick\n9-36V -> +24V_ISO @ 1.25A\n~26W Net (~89% Eff)\n1\"x1\" Shielded DIP\nSilicone Pad -> Al Roof", "orange")
    block(ax, 21.8, 43.0, 15.9, 15.5, "B0505S-2WR3 (2W)",
          "1.5 kV Isolated Aux\n5V_HOST -> +5V_AUX_ISO\nPowers Logic/Scope/DMM\nin 5V-USB Reduced Mode", "teal")
    block(ax, 21.8, 33.5, 15.9, 6.8, "2.2 nF Y1/Y2 Safety Cap",
          "High-Freq EMI Return Across Moat", "red")

    group_box(ax, 41.5, 31.5, 57.0, 57.5, "ISOLATED POWER DOMAIN (GND_ISO — Floating ±1500 Vrms)", "green")

    # Left sub-column inside ISO: Rail distribution buses
    block(ax, 43.0, 66.0, 15.5, 18.0, "+24V_ISO Bus",
          "Sense: PG_24V_ISO\n(PIO1_6 High = Full Pwr;\nLow = 5V Reduced Mode:\nLocks V+/V-/VPWR/AWG)", "orange")
    block(ax, 43.0, 46.5, 15.5, 15.0, "+5V_ISO OR-Rail",
          "Ideal-Diode OR:\n+24V->5V Main Buck\nOR +5V_AUX (2W B0505S)\nAlways Alive on 5V USB!", "teal")
    block(ax, 43.0, 33.5, 15.5, 9.5, "+3.3V_ISO LDO",
          "Low-Noise LDO -> MCU,\nQSPI, AD9288, Isolators", "blue")

    # Right sub-column inside ISO: Load regulators & rails
    block(ax, 62.0, 74.5, 16.8, 10.8, "V_PWR Buck (Banana)",
          "0.8V - 18V @ up to 2.5A\nCap: min(PD, 26W - rails)\n(~24-25W Continuous)", "orange")
    block(ax, 80.5, 74.5, 16.5, 10.8, "V+ Linear (Banana)",
          "0V to +10V @ 300 mA\nR_sense=2.7R | 330mA Lim\nThermal Pad -> Al Case", "red")
    block(ax, 62.0, 57.5, 16.8, 11.5, "-12V_ISO -> V- Linear",
          "Inv. Buck-Boost -> -12V\nV-: 0V to -10V @ 300 mA\n330 mA HW Foldback", "blue")
    block(ax, 80.5, 57.5, 16.5, 11.5, "±6V_ISO Analog Rails",
          "Low-Noise ±6V LDOs\nOPA2350 Scope AFE &\n±5V 50R AWG Output", "green")
    block(ax, 62.0, 44.5, 16.8, 10.2, "VREF_OUT (DIO 0-7)",
          "Selectable 1.8 / 3.3 / 5.0V\nPowers SN74LVC4T245 &\nTarget CMSIS-DAP Pull-Up", "purple")
    block(ax, 80.5, 44.5, 16.5, 10.2, "REF3025 (2.500V)",
          "±0.2% Precision Ref\nDMM Ohms / BIST Mux /\nDAC & ADC Calibration", "amber")
    block(ax, 62.0, 33.2, 35.0, 8.8, "Digital Loads on +3.3V_ISO",
          "MCXN947VNL (150 MHz) | W25Q64 8MB QSPI | AD9288 40MSPS\n3x INA219 Monitors | MCP4251 Digipot | ADuM3165 (ISO Side)", "blue", body_size=6.8)

    # Rev1 Power Arrows (clean orthogonal bus trunk in the y=71.8 corridor — zero box crossings!)
    arrow(ax, 9.7, 72.0, 9.7, 66.0, "", "#D97706")
    arrow(ax, 9.7, 54.0, 9.7, 48.0, "", "#0D9488")
    arrow(ax, 16.8, 78.0, 21.8, 74.0, "12-20V", "#EA580C", label_offset=(0, 2.2))
    arrow(ax, 16.8, 41.5, 21.8, 50.0, "5V_HOST", "#0D9488", label_offset=(0, -2.5))
    arrow(ax, 37.7, 74.0, 43.0, 74.0, "+24V", "#EA580C", label_offset=(0, 2.0))
    arrow(ax, 37.7, 51.0, 43.0, 53.0, "+5V_AUX", "#0D9488", label_offset=(0, -2.2))

    arrow(ax, 50.7, 66.0, 50.7, 61.5, "5V Buck", "#0D9488", label_offset=(4.2, 0))
    arrow(ax, 50.7, 46.5, 50.7, 43.0, "", "#2563EB")

    # Orthogonal +24V_ISO distribution trunk along y = 71.8 between top & middle rows
    ax.plot([58.5, 88.7], [71.8, 71.8], color="#EA580C", linewidth=1.8, zorder=4)
    ax.plot([70.4, 70.4], [71.8, 74.5], color="#EA580C", linewidth=1.6, zorder=4)
    arrow(ax, 70.4, 72.4, 70.4, 74.5, "", "#EA580C")
    arrow(ax, 88.7, 71.8, 88.7, 74.5, "", "#DC2626")
    arrow(ax, 70.4, 71.8, 70.4, 69.0, "", "#2563EB")
    arrow(ax, 88.7, 71.8, 88.7, 69.0, "", "#16A34A")

    arrow(ax, 58.5, 52.0, 62.0, 50.0, "", "#9333EA")
    arrow(ax, 58.5, 37.6, 62.0, 37.6, "", "#2563EB")
    arrow(ax, 88.7, 42.0, 88.7, 44.5, "", "#D97706")

    # === BOTTOM SECTION (y = 3..28): Current Live Bench Hardware nanoCH32H417 Power Tree ===
    # Order left->right so ZERO arrows cross any block: Sources (J4, USB1, J3) -> Shared 5V -> U2 LDO -> MCU
    group_box(ax, 1.5, 3.0, 97.0, 25.0, "CURRENT LIVE BENCH HARDWARE — MuseLab nanoCH32H417 v1.0 Power Tree (Non-Isolated Dev Board)", "amber")

    block(ax, 3.0, 14.5, 22.0, 9.5, "J4: WCH-LinkE USB-C",
          "5V -> F1 -> U5 (CH217K) -> SB7\n(+ U4 ME6211 -> WL_3V3)", "blue", body_size=6.8)
    block(ax, 3.0, 4.8, 22.0, 8.6, "USB1 (Type-A 5G) & J3 (PD)",
          "USB1 Pin 1: Direct wire to 5V!\nJ3 VBUS_CC: via J1 (Keep OPEN)", "amber", body_size=6.8)
    block(ax, 31.5, 5.5, 21.5, 18.0, "Board 5V Rail (SHARED!)",
          "NO blocking diode on USB1 Pin 1!\n\nSAFETY RULE for A-to-A USB3:\nUnplug J4 (or tape Pin 1 / open\nSB7) and keep J1 jumper open.", "red", body_size=6.9)
    block(ax, 58.0, 5.5, 18.0, 18.0, "U2: ME6211C33M5G",
          "5V -> 3.3V LDO (3V3)\nPowers VDDIO, VDD33,\nVDDA, VREF & ETH PHY\n(+ Internal 1.2VA USBSS)", "green", body_size=6.9)
    block(ax, 80.5, 5.5, 16.5, 18.0, "CH32H417QEU6 Loads",
          "V5F @ 480 MHz\nV3F @ 120 MHz\nDAC1/2, ADC1/2, HSADC\n100M ETH + 5G USBSS", "teal", body_size=6.9)

    arrow(ax, 25.0, 19.2, 31.5, 18.5, "SB7", "#2563EB", label_offset=(0, 2.0))
    arrow(ax, 25.0, 9.2, 31.5, 10.5, "Direct 5V!", "#DC2626", dashed=True, label_offset=(0, -2.2))
    arrow(ax, 53.0, 14.5, 58.0, 14.5, "5V", "#16A34A", label_offset=(0, 1.8))
    arrow(ax, 76.0, 14.5, 80.5, 14.5, "3.3V", "#0D9488", label_offset=(0, 1.8))

    fig.savefig(OUT_DIR / "01_power_tree_diagram.png", dpi=200, bbox_inches="tight", facecolor=BG)
    plt.close(fig)


# ---------------------------------------------------------------------------
# Diagram 2: COMMUNICATION BUS & SIGNAL ROUTING (with Power Domains)
# ---------------------------------------------------------------------------
def draw_comm_bus():
    fig, ax = make_canvas(
        14.5, 9.0,
        "2. Communication Bus & Signal Routing Diagram (Grouped by Power Domain)",
        "KiCad schematic capture reference: exact buses, speeds, protocols, and audited MCXN947VNL HLQFP-100 pinmux + live nanoCH32H417 silicon bus map."
    )

    # === TOP SECTION (y = 32..89): Target Rev1 PCB Buses by Power Domain ===
    group_box(ax, 1.5, 32.0, 13.5, 57.0, "Domain: GND_HOST", "slate")
    block(ax, 2.5, 65.5, 11.5, 18.5, "Rear USB-C",
          "D+ / D-\nUSB 2.0 HS\n480 Mbps\n90R Diff Pair", "blue", title_size=8.0)
    block(ax, 2.5, 37.5, 11.5, 20.5, "HUSB238 PD",
          "I2C Slave\nAddr: 0x08\nCC1 / CC2\nPDO Status", "amber", title_size=8.0)

    group_box(ax, 16.8, 32.0, 14.2, 57.0, "1.5 kV Isolators", "red", dashed=True)
    block(ax, 17.8, 65.5, 12.2, 18.5, "ADuM3165",
          "480 Mbps USB\n+ 24 MHz XTAL\nHost <-> ISO", "red", title_size=8.0)
    block(ax, 17.8, 37.5, 12.2, 20.5, "ISO1640 I2C",
          "Bidirectional\n400 kHz I2C\nHost <-> ISO", "red", title_size=8.0)

    group_box(ax, 33.2, 32.0, 31.8, 57.0, "Domain: 3.3V_ISO / GND_ISO (Digital Core)", "blue")
    block(ax, 34.4, 54.0, 29.4, 30.0, "NXP MCXN947VNL (HLQFP-100, 62 Pins)",
          "• USB1_DP/DM: 480M Composite (IF0 WebUSB, 2x CDC, IF5 DAP)\n"
          "• FLEXIO0_D0..7 (P0_16..23) + D8..15 (P2_0..7): 16b ADC\n"
          "• FLEXSPI0_A (P3_0, P3_6..11): 8 MB QSPI Flash\n"
          "• LPI2C2 (P4_0/4_1): HUSB238 + 3x INA219 (0x40/41/44)\n"
          "• LPSPI4 (P1_8..11): MCP4251 Dual PSU Digipot\n"
          "• DAC0/1 (P4_2/4_3): AWG | DAC2 (P4_6) + LPCMP0: Trig\n"
          "• LPADC0 (P4_19/4_23): DMM | GPIO3 (P3_12..17,20,21): DIO\n"
          "• SWDIO_DIR (P1_5) | PG_24V_ISO (P1_6) | ISP (P0_6)", "blue", title_size=8.0, body_size=6.35)
    block(ax, 34.4, 34.5, 14.0, 15.5, "W25Q64JVSSIQ",
          "8 MB QSPI Flash\nFLEXSPI0_A (50MHz)\nUSB MSC Staging &\nCal/Capture Store", "teal")
    block(ax, 49.8, 34.5, 14.0, 15.5, "I2C & SPI Periphs",
          "LPI2C2 -> 3x INA219\n(0x40, 0x41, 0x44)\nLPSPI4 -> MCP4251\nPSU Setpoint SPI", "orange")

    # Right column split into ±6V_ISO Analog and VREF_OUT DIO domains
    group_box(ax, 67.5, 55.5, 31.0, 33.5, "Domain: ±6V_ISO / +24V_ISO (Analog)", "green")
    block(ax, 68.7, 73.5, 28.6, 11.5, "Scope AFE -> AD9288 (40 MSPS)",
          "BNC CH1/2 (±15V) -> OPA2350 -> Post-Buf Mux\n16-bit Parallel Bus -> FLEXIO0_D0..15", "green", title_size=8.0, body_size=6.8)
    block(ax, 68.7, 57.5, 28.6, 13.8, "AWG, DMM & BIST Loopback Mux",
          "DAC0/1 -> 250kHz LPF -> ±5V 50R BNC\nLPADC0 -> ±30V DMM | TMUX1108 + REF3025\n+ 10.00 kOhm Ref + FlexPWM0_B0 (P3_1)", "teal", title_size=8.0, body_size=6.7)

    group_box(ax, 67.5, 32.0, 31.0, 21.5, "Domain: VREF_OUT (1.8 / 3.3 / 5.0V)", "purple")
    block(ax, 68.7, 34.0, 28.6, 15.5, "SN74LVC4T245 -> Rear 2x6 (DIO 0-7)",
          "Dir Ctrl: P1_5 (SWDIO_DIR) for 4-10 MHz SWD\nDIO0=SWCLK | DIO1=SWDIO | DIO2=nRESET\nDIO3/4=UART | SUMP | BusPirate | CMSIS-DAP", "purple", title_size=7.9, body_size=6.7)

    # Bus Arrows
    arrow(ax, 14.0, 74.5, 17.8, 74.5, "D±", "#2563EB", bidir=True)
    arrow(ax, 30.0, 74.5, 34.4, 74.5, "USB1", "#2563EB", bidir=True)
    arrow(ax, 14.0, 48.0, 17.8, 48.0, "I2C", "#D97706", bidir=True)
    arrow(ax, 30.0, 48.0, 34.4, 62.0, "LPI2C2", "#D97706", bidir=True, label_offset=(0, 3.0))

    arrow(ax, 41.4, 54.0, 41.4, 50.0, "QSPI", "#0D9488", bidir=True, label_offset=(-3.0, 0))
    arrow(ax, 56.8, 54.0, 56.8, 50.0, "I2C/SPI", "#EA580C", bidir=True, label_offset=(3.6, 0))

    arrow(ax, 68.7, 79.0, 63.8, 79.0, "16b 40M", "#16A34A", label_offset=(0, 2.2))
    arrow(ax, 63.8, 64.5, 68.7, 64.5, "DAC/ADC", "#0D9488", bidir=True, label_offset=(0, 2.2))
    arrow(ax, 63.8, 56.5, 68.7, 43.0, "GPIO3\n+DIR", "#9333EA", bidir=True, label_offset=(-0.6, 1.5))

    # === BOTTOM SECTION (y = 3..29): Current Live Silicon nanoCH32H417 Bus Map ===
    group_box(ax, 1.5, 3.0, 97.0, 26.0, "CURRENT LIVE SILICON BUS MAP — MuseLab nanoCH32H417 (CH32H417QEU6, Domain: 3.3V / 1.2VA)", "green")

    block(ax, 3.0, 5.5, 22.0, 18.0, "Debug & Serial RPC (LIVE)",
          "WCH-LinkE (J4) -> PB8/PB9 SWD\n(via SB5/SB6) + PA9/PA10 USART1\n115200 IRQ pw_rpc (/dev/ttyACM1)", "blue")
    block(ax, 27.0, 5.5, 22.0, 18.0, "10/100M ETH LAN (LIVE)",
          "Internal PHY -> MDIT± / MDIR±\nJ11 HR911105A (1.5 kV Isolated)\nLEDs: PF0/PF2 (AF10)\nIPv6 fe80:: + IPv4 :4441 + mDNS", "green")
    block(ax, 51.0, 5.5, 22.0, 18.0, "Real Analog Engine (LIVE)",
          "DAC1/2: PA4/PA5 (TIM4/7 DMA2)\nScope Loopback: ADC1/2 PA4/PA5\nScope External: PA6/PA7 (J10.5/6)\nHSADC0: PC0 (20 MSPS) | PA3 DMM", "teal")
    block(ax, 75.0, 5.5, 22.0, 18.0, "USB 3.0 + PD (Phase 3 ~Jan 2)",
          "USB1: SSTX±(124/123 via C39/40)\nSSRX±(127/126) -> 5 Gbps USBSS\nUSBSS-Only keeps PB8/PB9 SWD!\nJ3 PD: PB3(CC1) / PB4(CC2)", "amber")

    fig.savefig(OUT_DIR / "02_comm_bus_and_signals_diagram.png", dpi=200, bbox_inches="tight", facecolor=BG)
    plt.close(fig)


# ---------------------------------------------------------------------------
# Diagram 3: Software Control Hub, Trigger Pipeline & Hardware Roadmap
# ---------------------------------------------------------------------------
def draw_software_and_roadmap():
    fig, ax = make_canvas(
        14.5, 8.2,
        "3. Software Control Hub, Trigger Pipeline & Hardware Bring-Up Roadmap",
        "Zero-contention nb-app control hub (:8090), shared oscilloscope trigger engine (QEMU + CH32H417), and phased hardware execution plan."
    )

    # Row 1: Software Stack
    group_box(ax, 1.5, 63.0, 97.0, 25.0, "A. End-to-End Software & Multi-Transport Control Stack", "blue")
    sw_stages = [
        (3.0,  20.5, "Human & AI Clients",
         "nb-app GUI (8 Tabs, Self-Test)\nhost/web (WebGL2 + WebUSB)\nnb CLI | AI MCP (nb-agent)", "blue"),
        (27.0, 20.5, "nb-app Hub (:8090)",
         "JSON-RPC 2.0 + REST + SSE\nself_test_guide.rs (AI Steps)\nSingle Tokio Pigweed Worker", "purple"),
        (51.0, 21.5, "4 Pluggable Transports",
         "• Zero-Config IPv6 Auto (:4441)\n• Direct USB Bulk (nusb 1209:4E42)\n• Paced Serial | QEMU VirtBus", "teal"),
        (76.0, 21.0, "Zephyr 4.5.99 Firmware",
         "Pigweed pw_rpc Services (9)\nShared Trigger Engine + BIST\nHAL: Sim | VirtBus | H417 | N947", "orange"),
    ]
    for i, (sx, sw, title, body, th) in enumerate(sw_stages):
        block(ax, sx, 66.0, sw, 17.5, title, body, th)
        if i < len(sw_stages) - 1:
            nx = sw_stages[i + 1][0]
            arrow(ax, sx + sw, 74.7, nx, 74.7, "", "#2563EB", bidir=True)

    # Row 2: Trigger Engine
    group_box(ax, 1.5, 34.5, 97.0, 25.0, "B. Shared Oscilloscope Trigger Engine (firmware/app/src/hal/scope_trigger.cpp — Verified 13/13 ztest + 12/12 HIL + Silicon)", "teal")
    tr_stages = [
        (3.0,  "1. Oversized DMA", "3x Record Len\n(up to 1536-2048 pts)\nin Shared AXI SRAM", "teal"),
        (22.2, "2. Cal & Coupling", "Live Self-Cal\nGain/Offset + Optional\nAC Mean Removal", "slate"),
        (41.4, "3. Schmitt Edge", "RISING | FALLING |\nEITHER with ±30 mV\nNoise Hysteresis", "amber"),
        (60.6, "4. Holdoff & Mode", "Quiet-Gap Holdoff\nAUTO: Free-Run Fall\nNORMAL/SINGLE: Lock", "purple"),
        (79.8, "5. Aligned Frame", "25% Pre-Trigger Slice\nT=0 at trigger_index\nGUI HLine/VLine + FFT", "green"),
    ]
    for i, (tx, title, body, th) in enumerate(tr_stages):
        block(ax, tx, 37.5, 17.2, 17.5, title, body, th)
        if i < len(tr_stages) - 1:
            arrow(ax, tx + 17.2, 46.2, tr_stages[i + 1][0], 46.2, "", "#0D9488")

    # Row 3: Roadmap
    group_box(ax, 1.5, 5.0, 97.0, 26.0, "C. Phased Hardware Bring-Up & Production Roadmap (Dec 31, 2026)", "slate")
    phases = [
        (3.0,  "Phase 1: DONE", "CH32H417 Analog\nDAC1/2, ADC1/2, HSADC\nSelf-Cal + 8-Check BIST\nTrigger Modes (6/6 HW)", "green"),
        (22.2, "Phase 2: DONE", "10/100M Ethernet (J11)\nDual-Stack IPv6 fe80::\n+ IPv4 + mDNS + Auto\nPrusa Self-Test & AI GUI", "green"),
        (41.4, "Phase 3: ~Jan 2", "USB 3.0 SuperSpeed\n(Cable in Holiday Ship)\n5 Gbps USBSS Bulk (USB1)\nUSB-C PD (J3) + 40MB/s", "amber"),
        (60.6, "Phase 4: Jan '27", "KiCad PCB Capture\nMCU Arch Freeze\nSubsystem Breakouts\n4-Layer PCB + Al Case", "blue"),
        (79.8, "Phase 5: Spring", "Qty 25 PCBA Run\nFRDM/Rev1 Bring-Up\nJLCPCB Assembly\nAutomated EOL Suite", "purple"),
    ]
    for i, (px, title, body, th) in enumerate(phases):
        block(ax, px, 8.0, 17.2, 18.5, title, body, th)
        if i < len(phases) - 1:
            col = "#16A34A" if i < 1 else ("#D97706" if i == 1 else "#475569")
            arrow(ax, px + 17.2, 17.2, phases[i + 1][0], 17.2, "", col, dashed=(i >= 2))

    fig.savefig(OUT_DIR / "03_software_and_trigger_architecture.png", dpi=200, bbox_inches="tight", facecolor=BG)
    plt.close(fig)


if __name__ == "__main__":
    # Remove old filenames if present
    for old in OUT_DIR.glob("*.png"):
        old.unlink()
    draw_power_tree()
    draw_comm_bus()
    draw_software_and_roadmap()
    for p in sorted(OUT_DIR.glob("*.png")):
        print(f"Generated {p} ({p.stat().st_size} bytes)")
