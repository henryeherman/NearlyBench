#!/usr/bin/env python3
# Copyright 2026 NearlyBench Contributors
# SPDX-License-Identifier: Apache-2.0
#
# Generates crisp, KiCad-schematic-capture-ready high-DPI diagrams in docs/diagrams/
# for the Plan of Record (POR) WCH CH32H417QEU6 architecture (with NXP MCX N947
# documented as the Alternative 1.5 kV USB-Isolated Design):
#   1. 01_power_tree_diagram.png                — Power-only diagram (CH32H417 POR + nanoCH32H417)
#   2. 02_comm_bus_and_signals_diagram.png      — Communication bus & pinmux diagram by power domain
#   3. 03_software_and_trigger_architecture.png — Software hub, trigger pipeline & POR roadmap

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
    ax.text(1.8, 97.2, title, fontsize=14.2, fontweight="bold", color=TITLE_COLOR, va="top")
    ax.text(1.8, 93.0, subtitle, fontsize=8.9, color=SUBTITLE_COLOR, va="top")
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
        fontsize=8.7, fontweight="bold", color=txt, va="top", ha="left", zorder=3
    )


def block(ax, x, y, w, h, title, body="", theme="blue", title_size=8.1, body_size=6.9):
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
            mx, my, label, fontsize=6.7, fontweight="bold", color=color,
            ha="center", va="center",
            bbox=dict(boxstyle="round,pad=0.16", facecolor=BG, edgecolor="none", alpha=0.92),
            zorder=6
        )


# ---------------------------------------------------------------------------
# Diagram 1: POWER-ONLY DIAGRAM — CH32H417 POR + nanoCH32H417 Dev Board
# ---------------------------------------------------------------------------
def draw_power_tree():
    fig, ax = make_canvas(
        14.5, 9.0,
        "1. Power-Only Diagram — WCH CH32H417 POR Power Tree & Live nanoCH32H417 Map",
        "Plan of Record (POR): Simpler, lower-BOM (~$25-32) direct USB-C PD power tree + 1.5 kV Ethernet isolation option (NXP MCX N947 = Alternative Design)."
    )

    # === TOP SECTION (y = 31.5..89): CH32H417 POR Rev1 PCB Power Tree ===
    group_box(ax, 1.5, 31.5, 20.5, 57.5, "INPUT & ON-CHIP USB-C PD", "blue")
    block(ax, 2.8, 70.5, 17.9, 14.0, "Rear USB-C Port (5-20V)",
          "5V - 20V PD (up to 65W)\nTVS + Reverse-Block FET\n+ Input LC EMI Filter", "blue")
    block(ax, 2.8, 52.0, 17.9, 14.0, "CH32H417 On-Chip PD PHY",
          "PB3 (CC1) / PB4 (CC2)\nNo external HUSB238 IC!\nRequests 20V/15V/12V/5V", "amber")
    block(ax, 2.8, 33.5, 17.9, 14.0, "VBUS Sense & Power Gate",
          "ADC VBUS Divider + Load SW\n<11V = 5V Reduced Mode\n>=12V = Full Power Enabled", "teal")

    group_box(ax, 24.5, 31.5, 21.0, 57.5, "CORE & ANALOG RAILS", "green")
    block(ax, 25.8, 71.0, 18.4, 13.5, "VBUS_HV Rail (12-20V)",
          "Active when USB-PD >= 12V\nNo 30W isolated brick needed!\nSaves ~$15 BOM & PCB height", "orange")
    block(ax, 25.8, 52.5, 18.4, 14.0, "+5V_SYS Buck (MP2315GJ)",
          "4.5V - 28V -> +5.0V @ 1.5A\nAlways alive even on 5V USB!\nFeeds LDOs & VREF_OUT", "teal")
    block(ax, 25.8, 33.5, 18.4, 14.5, "+3.3V_SYS & +1.2VA LDOs",
          "Low-Noise 3.3V -> CH32H417\nVDDIO, VDDA, ETH PHY, QSPI\nInternal 1.2VA -> 5G USBSS", "blue")

    group_box(ax, 48.0, 31.5, 50.5, 57.5, "INSTRUMENT OUTPUTS, ANALOG RAILS & ISOLATION STRATEGY", "slate")

    # Top row inside Instrument Outputs (fed by VBUS_HV)
    block(ax, 49.5, 74.0, 23.0, 11.2, "V_PWR Buck (Banana, up to 45W!)",
          "0.8V - 18V @ 2.5A (Dynamic PD Cap)\nDirectly from 20V PD (no 26W brick cap!)", "orange")
    block(ax, 74.2, 74.0, 22.8, 11.2, "V+ Linear Reg (Banana)",
          "0V to +10V @ 300 mA | R_sense=2.7R\n330 mA Foldback -> Thermal Pad to Al Case", "red")

    # Middle row inside Instrument Outputs (fed by VBUS_HV)
    block(ax, 49.5, 57.5, 23.0, 11.5, "-12V Inv. Buck -> V- Linear",
          "VBUS_HV -> -12V Inv. Buck-Boost\nV-: 0V to -10V @ 300 mA (330 mA Lim)", "blue")
    block(ax, 74.2, 57.5, 22.8, 11.5, "±6V Low-Noise Analog Rails",
          "OPA2350 Scope AFE (±15V Clamp Safe)\n& ±5V Hi-Z / 50R AWG1/2 Output Stage", "green")

    # Lower row inside Instrument Outputs (fed by +5V_SYS / +3.3V_SYS)
    block(ax, 49.5, 44.0, 23.0, 10.5, "VREF_OUT + Switchable Pull-Ups",
          "1.8V / 3.3V / 5.0V -> SN74LVC4T245\n+ P-FET Gated 4.7k Pull-Ups (BIST & BP)", "purple")
    block(ax, 74.2, 44.0, 22.8, 10.5, "REF3025 (2.500V ±0.2%)",
          "Precision BIST & Self-Cal Reference\n+ 10.00 kOhm Ref + On-Chip VREFINT", "amber")

    # Bottom bar inside Instrument Outputs: Isolation Strategy
    block(ax, 49.5, 33.0, 47.5, 8.6, "Galvanic Isolation Strategy (POR vs. Alternative Design)",
          "POR: 1.5 kV Isolated 10/100M ETH (HR911105A, ~USD 1.20) + Isolated USB-C Wall Brick = Floating Mode!\n"
          "Alt Design (Legacy): NXP MCX N947 + ADuM3165 + URB2424YMD-30WR3 (~USD 55 BOM) for on-board 1.5 kV USB.", "teal", body_size=6.35)

    # Orthogonal power routing (zero text overlap!)
    arrow(ax, 11.7, 70.5, 11.7, 66.0, "CC1/2", "#D97706", label_offset=(3.5, 0))
    arrow(ax, 11.7, 52.0, 11.7, 47.5, "PDO", "#0D9488", label_offset=(3.0, 0))
    arrow(ax, 20.7, 77.5, 25.8, 77.5, "12-20V", "#EA580C", label_offset=(0, 2.0))
    arrow(ax, 20.7, 73.0, 25.8, 60.0, "5-20V", "#0D9488", label_offset=(-0.8, 3.0))
    arrow(ax, 35.0, 52.5, 35.0, 48.0, "5V", "#2563EB", label_offset=(2.2, 0))

    # VBUS_HV horizontal trunk along y = 71.5 between top & middle rows
    ax.plot([44.2, 85.6], [71.5, 71.5], color="#EA580C", linewidth=1.8, zorder=4)
    arrow(ax, 61.0, 71.5, 61.0, 74.0, "", "#EA580C")
    arrow(ax, 85.6, 71.5, 85.6, 74.0, "", "#DC2626")
    arrow(ax, 61.0, 71.5, 61.0, 69.0, "", "#2563EB")
    arrow(ax, 85.6, 71.5, 85.6, 69.0, "", "#16A34A")

    arrow(ax, 44.2, 56.0, 49.5, 49.5, "+5V", "#9333EA", label_offset=(-0.5, 2.0))
    # Clean orthogonal +3.3V tap in the corridor at y = 42.8 -> up into REF3025
    ax.plot([44.2, 85.6], [42.8, 42.8], color="#D97706", linewidth=1.4, linestyle="--", zorder=4)
    arrow(ax, 85.6, 42.8, 85.6, 44.0, "", "#D97706")
    ax.text(46.8, 42.8, "+3.3V", fontsize=6.6, fontweight="bold", color="#D97706",
            ha="center", va="center",
            bbox=dict(boxstyle="round,pad=0.14", facecolor=BG, edgecolor="none"), zorder=6)

    # === BOTTOM SECTION (y = 3..28): Current Live Bench nanoCH32H417 Dev Board Power Tree ===
    group_box(ax, 1.5, 3.0, 97.0, 25.0, "CURRENT LIVE BENCH DEV BOARD — MuseLab nanoCH32H417 v1.0 Power Map (Prototype Validation)", "amber")

    block(ax, 3.0, 14.5, 22.0, 9.5, "J4: WCH-LinkE USB-C",
          "5V -> F1 -> U5 (CH217K) -> SB7\n(+ U4 ME6211 -> WL_3V3)", "blue", body_size=6.8)
    block(ax, 3.0, 4.8, 22.0, 8.6, "USB1 (Type-A 5G) & J3 (PD)",
          "USB1 Pin 1: Direct wire to 5V!\nJ3 VBUS_CC: via J1 (Keep OPEN)", "amber", body_size=6.8)
    block(ax, 31.5, 5.5, 21.5, 18.0, "Board 5V Rail (SHARED!)",
          "NO blocking diode on USB1 Pin 1!\n\nSAFETY RULE for A-to-A USB3:\nUnplug J4 (or tape Pin 1 / open\nSB7) and keep J1 jumper open.", "red", body_size=6.9)
    block(ax, 58.0, 5.5, 18.0, 18.0, "U2: ME6211C33M5G",
          "5V -> 3.3V LDO (3V3)\nPowers VDDIO, VDD33,\nVDDA, VREF & ETH PHY\n(+ Internal 1.2VA USBSS)", "green", body_size=6.9)
    block(ax, 80.5, 5.5, 16.5, 18.0, "CH32H417QEU6 Silicon",
          "V5F @ 480 MHz\nV3F @ 120 MHz\nDAC1/2, ADC1/2, HSADC\n100M ETH + 5G USBSS", "teal", body_size=6.9)

    arrow(ax, 25.0, 19.2, 31.5, 18.5, "SB7", "#2563EB", label_offset=(0, 2.0))
    arrow(ax, 25.0, 9.2, 31.5, 10.5, "Direct 5V!", "#DC2626", dashed=True, label_offset=(0, -2.2))
    arrow(ax, 53.0, 14.5, 58.0, 14.5, "5V", "#16A34A", label_offset=(0, 1.8))
    arrow(ax, 76.0, 14.5, 80.5, 14.5, "3.3V", "#0D9488", label_offset=(0, 1.8))

    fig.savefig(OUT_DIR / "01_power_tree_diagram.png", dpi=200, bbox_inches="tight", facecolor=BG)
    plt.close(fig)


# ---------------------------------------------------------------------------
# Diagram 2: COMMUNICATION BUS & SIGNAL ROUTING — CH32H417 POR (by Power Domain)
# ---------------------------------------------------------------------------
def draw_comm_bus():
    fig, ax = make_canvas(
        14.5, 9.0,
        "2. Communication Bus & Signal Routing Diagram — WCH CH32H417 POR (by Power Domain)",
        "KiCad schematic capture reference: exact buses, speeds, protocols, and power domains for the CH32H417QEU6 Plan of Record (+ MCX N947 Alt summary)."
    )

    # === TOP SECTION (y = 31.5..89): CH32H417 POR Communication & Signal Buses ===
    # Col 1: External Host Interfaces (USB3 + Isolated Ethernet)
    group_box(ax, 1.5, 31.5, 22.0, 57.5, "HOST INTERFACES", "blue")
    block(ax, 2.7, 68.0, 19.6, 16.5, "USB-C: 5 Gbps USB 3.0 + PD",
          "SSTX± (Pins 124/123 + 0.1uF)\nSSRX± (Pins 127/126) | 90R Diff\nCC1/CC2: PB3/PB4 (On-Chip PD)\nEP1: pw_rpc | EP2: 40MB/s Stream", "amber", title_size=7.9, body_size=6.7)
    block(ax, 2.7, 48.0, 19.6, 16.5, "RJ45: HR911105A (1.5 kV ISO)",
          "Integrated 1.5 kV Magnetics\nMDIT± / MDIR± (Pins 12-15)\nLink/Act LEDs: PF0/PF2 (AF10)\nIPv6 fe80:: + IPv4 :4441 + mDNS", "green", title_size=7.9, body_size=6.7)
    block(ax, 2.7, 33.5, 19.6, 11.5, "SWD / UART1 Debug Header",
          "SWCLK/SWDIO: PB8/PB9 (USBSS-\nOnly keeps SWD alive!)\nUSART1 IRQ: PA9/PA10 (115200)", "slate", title_size=7.9, body_size=6.6)

    # Col 2: CH32H417QEU6 Core + Digital Peripherals (3.3V / 1.2VA Domain)
    group_box(ax, 26.5, 31.5, 35.5, 57.5, "Domain: 3.3V_SYS / 1.2VA (CH32H417QEU6 QFN-128 — POR)", "green")
    block(ax, 27.8, 55.5, 32.9, 29.0, "WCH CH32H417QEU6 — Dual RISC-V (480 MHz / 120 MHz)",
          "• Cores: V5F @ 480 MHz (App, 255 KB DTCM) + V3F @ 120 MHz (Boot)\n"
          "• Shared AXI SRAM (DMA): DAC/ADC (0x20150000), ETH (0x20160000),\n"
          "  USBSS Burst Buffers (0x20168000, 96 KB)\n"
          "• USBSS (5 Gbps) + Internal 10/100M ETH MAC/PHY + On-Chip USB-PD\n"
          "• Analog: DAC1/2 (PA4/PA5), Dual ADC1/2 (PA6/PA7), HSADC0 (PC0),\n"
          "  DMM ADC (PA3), VREFINT (Ch17)\n"
          "• Digital: I2C (3x INA219), SPI (MCP4251), QSPI/SDIO (W25Q64 / SD),\n"
          "  8-ch DIO + SWDIO_DIR + OE# + Pull-Up Gate (PU/PD BIST Capable!)", "green", title_size=7.9, body_size=6.35)
    block(ax, 27.8, 34.0, 15.6, 17.5, "Storage: QSPI / MicroSD",
          "W25Q64 (8 MB QSPI) or SD\n(PB10/11, PE8-11 SDIO)\nUSB MSC Drag-Drop OTA,\nDeep Captures & Cal Backup", "teal", body_size=6.6)
    block(ax, 45.1, 34.0, 15.6, 17.5, "PSU Control (I2C & SPI)",
          "I2C -> 3x INA219 Monitors\n(0x40 V+, 0x41 V-, 0x44 VPWR)\nSPI -> MCP4251 Dual Digipot\n+ Hardware Foldback Sense", "orange", body_size=6.6)

    # Col 3: Analog Front-Ends (±6V / VBUS_HV) & DIO Level Shifter (VREF_OUT)
    group_box(ax, 65.0, 56.0, 33.5, 33.0, "Domain: ±6V_ANA / VBUS_HV (Front BNC & Banana)", "teal")
    block(ax, 66.3, 73.5, 30.9, 11.5, "2-Ch Scope AFE (CH1/CH2 BNC, ±15V Safe)",
          "1M||15pF -> OPA2350 -> Post-Buf Mux -> ADC1/2 (12b) & HSADC (20M)\n(Optional Rev2: 40 MSPS AD9288 via CH32H417 32-bit UHSIF)", "green", title_size=7.8, body_size=6.6)
    block(ax, 66.3, 58.0, 30.9, 13.5, "Dual AWG, ±30V DMM & BIST Loopback Mux",
          "DAC1/2 (PA4/PA5) -> 250kHz Sallen-Key LPF -> ±5V 50R BNC\nPA3 -> ±30V DMM (220R PTC + BAT54S) | TMUX1108 + REF3025", "teal", title_size=7.8, body_size=6.6)

    group_box(ax, 65.0, 31.5, 33.5, 22.5, "Domain: VREF_OUT (1.8 / 3.3 / 5.0V — Rear 2x6)", "purple")
    block(ax, 66.3, 33.5, 30.9, 16.5, "SN74LVC4T245 + Switchable B-Side Pull-Ups",
          "• A-Side BIST: OE#=HI -> MCU Internal PU/PD + Walking-1 Check\n"
          "• B-Side BIST & Bus Pirate 'P': 100k Pull-Down + Gated 4.7k Pull-Up\n"
          "• DIO0=SWCLK | DIO1=SWDIO | DIO2=nRST | DIO3/4=UART | SUMP/BP", "purple", title_size=7.8, body_size=6.55)

    # Arrows
    arrow(ax, 22.3, 76.2, 27.8, 76.2, "5G+PD", "#D97706", bidir=True, label_offset=(0, 2.0))
    arrow(ax, 22.3, 56.2, 27.8, 63.0, "100M ETH", "#16A34A", bidir=True, label_offset=(-0.4, 2.6))
    arrow(ax, 22.3, 39.2, 27.8, 59.0, "SWD/U1", "#475569", bidir=True, label_offset=(-0.5, -2.5))

    arrow(ax, 35.6, 55.5, 35.6, 51.5, "QSPI/SD", "#0D9488", bidir=True, label_offset=(-4.0, 0))
    arrow(ax, 52.9, 55.5, 52.9, 51.5, "I2C/SPI", "#EA580C", bidir=True, label_offset=(3.8, 0))

    arrow(ax, 66.3, 79.0, 60.7, 79.0, "ADC/HSADC", "#16A34A", label_offset=(0, 2.2))
    arrow(ax, 60.7, 65.0, 66.3, 65.0, "DAC/DMM", "#0D9488", bidir=True, label_offset=(0, 2.2))
    arrow(ax, 60.7, 57.5, 66.3, 43.0, "8b DIO\n+OE/PU", "#9333EA", bidir=True, label_offset=(-0.5, 1.5))

    # === BOTTOM SECTION (y = 3..28): Alternative Design Summary (NXP MCX N947) ===
    group_box(ax, 1.5, 3.0, 97.0, 25.0, "ALTERNATIVE DESIGN (LEGACY / OPTIONAL 1.5 kV USB-ISOLATED VARIANT) — NXP MCXN947VNL (HLQFP-100)", "slate", dashed=True)

    block(ax, 3.0, 5.5, 22.0, 17.5, "Why Demoted to Alternative",
          "• Higher BOM (~USD 55 vs ~28)\n• Requires ADuM3165 + 24M XTAL\n• Requires HUSB238 + ISO1640\n• Requires 30W Brick + AD9288", "slate", body_size=6.7)
    block(ax, 27.0, 5.5, 22.5, 17.5, "When To Pick MCX N947 Alt",
          "• Need on-board 1.5 kV USB\n  isolation without Ethernet LAN\n• Need 40 MSPS dual AD9288\n  via FlexIO0 + SmartDMA", "blue", body_size=6.7)
    block(ax, 51.5, 5.5, 22.0, 17.5, "Preserved Software Support",
          "• make fw-frdm still compiles!\n• 62/62 HLQFP-100 pins audited\n  in docs/PINOUT_MCXN947.md\n• Identical pw_rpc & GUI", "teal", body_size=6.7)
    block(ax, 75.5, 5.5, 21.5, 17.5, "CH32H417 POR Advantage",
          "• 480 MHz V5F + 5 Gbps USB3\n• Built-in 100M ETH (1.5 kV!)\n• Built-in USB-PD + DAC + HSADC\n• Proven on live silicon today!", "green", body_size=6.7)

    fig.savefig(OUT_DIR / "02_comm_bus_and_signals_diagram.png", dpi=200, bbox_inches="tight", facecolor=BG)
    plt.close(fig)


# ---------------------------------------------------------------------------
# Diagram 3: Software Control Hub, Trigger Pipeline & CH32H417 POR Roadmap
# ---------------------------------------------------------------------------
def draw_software_and_roadmap():
    fig, ax = make_canvas(
        14.5, 8.2,
        "3. Software Control Hub, Trigger Pipeline & CH32H417 POR Bring-Up Roadmap",
        "Zero-contention nb-app control hub (:8090), shared oscilloscope trigger engine (QEMU + CH32H417), and CH32H417 Plan-of-Record roadmap."
    )

    # Row 1: Software Stack
    group_box(ax, 1.5, 63.0, 97.0, 25.0, "A. End-to-End Software & Multi-Transport Control Stack", "blue")
    sw_stages = [
        (3.0,  20.5, "Human & AI Clients",
         "nb-app GUI (8 Tabs, Self-Test)\nhost/web (WebGL2 + WebUSB)\nnb CLI | AI MCP (nb-agent)", "blue"),
        (27.0, 20.5, "nb-app Hub (:8090)",
         "JSON-RPC 2.0 + REST + SSE\nself_test_guide.rs (AI Steps)\nSingle Tokio Pigweed Worker", "purple"),
        (51.0, 21.5, "4 Pluggable Transports",
         "• Zero-Config IPv6 Auto (:4441)\n• Direct USB3 Bulk (nusb 1209:4E42)\n• Paced Serial | QEMU VirtBus", "teal"),
        (76.0, 21.0, "Zephyr 4.5.99 Firmware",
         "Pigweed pw_rpc Services (9)\nShared Trigger Engine + BIST\nPOR: CH32H417 | Sim | Alt: N947", "orange"),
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

    # Row 3: Roadmap (CH32H417 POR!)
    group_box(ax, 1.5, 5.0, 97.0, 26.0, "C. CH32H417 Plan-of-Record Bring-Up & Production Roadmap (Dec 31, 2026)", "slate")
    phases = [
        (3.0,  "Phase 1: DONE", "CH32H417 Analog\nDAC1/2, ADC1/2, HSADC\nSelf-Cal + 8-Check BIST\nTrigger Modes (6/6 HW)", "green"),
        (22.2, "Phase 2: DONE", "10/100M Ethernet (J11)\nDual-Stack IPv6 fe80::\n+ IPv4 + mDNS + Auto\nPrusa Self-Test & AI GUI", "green"),
        (41.4, "Phase 3: ~Jan 2", "USB 3.0 SuperSpeed\n(Cable in Holiday Ship)\n5 Gbps USBSS Bulk (USB1)\nUSB-C PD (J3) + 40MB/s", "amber"),
        (60.6, "Phase 4: Jan '27", "CH32H417 KiCad PCB\nSubsystem Breakouts\nAFE/AWG/PSU/DIO Rev1\n4-Layer PCB + Al Case", "blue"),
        (79.8, "Phase 5: Spring", "Qty 25 PCBA Run\n~$25-32 At-Cost BOM\nJLCPCB Assembly\nAutomated EOL Suite", "purple"),
    ]
    for i, (px, title, body, th) in enumerate(phases):
        block(ax, px, 8.0, 17.2, 18.5, title, body, th)
        if i < len(phases) - 1:
            col = "#16A34A" if i < 1 else ("#D97706" if i == 1 else "#475569")
            arrow(ax, px + 17.2, 17.2, phases[i + 1][0], 17.2, "", col, dashed=(i >= 2))

    fig.savefig(OUT_DIR / "03_software_and_trigger_architecture.png", dpi=200, bbox_inches="tight", facecolor=BG)
    plt.close(fig)


if __name__ == "__main__":
    for old in OUT_DIR.glob("*.png"):
        old.unlink()
    draw_power_tree()
    draw_comm_bus()
    draw_software_and_roadmap()
    for p in sorted(OUT_DIR.glob("*.png")):
        print(f"Generated {p} ({p.stat().st_size} bytes)")
