# NearlyBench — Hardware Power Tree, Communication Bus & System Diagrams (CH32H417 POR)

Visual engineering diagrams structured specifically for **KiCad schematic capture** and **live hardware inspection** under the **Plan of Record (POR): WCH CH32H417QEU6** (simpler, lower-BOM ~$25–$32 at Qty 25, 480 MHz dual RISC-V, 5 Gbps USB 3.0 + 1.5 kV isolated 10/100M Ethernet + on-chip USB-PD + DAC/ADC/20 MSPS HSADC). The earlier **NXP MCX N947** 1.5 kV USB-isolated architecture is preserved as the **Alternative Design**.

1. **Power-Only Diagram** (`CH32H417` POR direct USB-C PD power tree, 5V-USB reduced-power mode, `VREF_OUT` switchable pull-ups, 1.5 kV Ethernet isolation strategy, and live `nanoCH32H417` USB-A↔A VBUS safety).
2. **Communication Bus & Signal Routing Diagram (Grouped by Power Domain)** (`CH32H417QEU6` QFN-128 exact buses, speeds, protocols, shared AXI SRAM DMA map, `SN74LVC4T245` + switchable `4.7 kΩ` / `100 kΩ` B-side pull-up/pull-down BIST, plus the `MCX N947` Alternative Design summary).
3. **End-to-End Software Control Hub, Oscilloscope Trigger Engine & CH32H417 POR Roadmap**.

All diagrams include both **editable Mermaid blocks** and **high-DPI PNGs** in [`docs/diagrams/`](diagrams/) regenerated via [`scripts/generate-diagrams.py`](../scripts/generate-diagrams.py).

---

## 1. Power-Only Diagram (CH32H417 POR Power Tree & Live `nanoCH32H417` Map)

![Power Tree Diagram — CH32H417 POR](diagrams/01_power_tree_diagram.png)

### 1A. Plan of Record (POR) Rev1 PCB — WCH `CH32H417QEU6` Direct USB-C PD Power Tree

```mermaid
flowchart LR
    subgraph INPUT["INPUT & ON-CHIP USB-C PD"]
        USBC["Rear USB-C Port\n5V - 20V PD (up to 65W)\nTVS + Reverse-Block FET + LC EMI"]
        PDPHY["CH32H417 On-Chip PD PHY\nPB3 (CC1) / PB4 (CC2)\nNo External HUSB238 IC!"]
        GATE["VBUS Sense & Power Gate\n<11V = 5V Reduced Mode\n>=12V = Full Power Enabled"]
        USBC --> PDPHY --> GATE
    end

    subgraph CORE["CORE & ANALOG RAILS"]
        HV["VBUS_HV Rail (12-20V)\nActive when USB-PD >= 12V\nNo $15 Isolated Brick Needed!"]
        B5["+5V_SYS Buck (MP2315GJ)\n4.5-28V -> +5.0V @ 1.5A\nAlways Alive on 5V-Only Laptops"]
        L33["+3.3V_SYS & +1.2VA LDOs\nCH32H417 VDDIO/VDDA/ETH/QSPI\nInternal 1.2VA -> 5G USBSS"]
    end

    subgraph OUT["INSTRUMENT OUTPUTS & RAILS"]
        VPWR["V_PWR Buck (Banana, up to 45W!)\n0.8V - 18V @ 2.5A (Dynamic PD Cap)"]
        VPLUS["V+ Linear Reg (Banana)\n0V to +10V @ 300 mA | 330mA Foldback\nThermal Pad -> Al Enclosure"]
        VMINUS["-12V Inv. Buck -> V- Linear\n0V to -10V @ 300 mA | 330mA Foldback"]
        ANA6["±6V Low-Noise Analog Rails\nOPA2350 Scope AFE (±15V Safe)\n±5V Hi-Z / 50R AWG1/2"]
        VREF["VREF_OUT (1.8 / 3.3 / 5.0V)\nSN74LVC4T245 + P-FET Gated\n4.7 kOhm Pull-Ups (BIST & Bus Pirate)"]
        REF25["REF3025 (2.500V ±0.2%)\nBIST & Self-Cal + 10.00 kOhm Ref"]
    end

    USBC -->|"12-20V PD"| HV
    USBC -->|"5-20V Always On"| B5 --> L33
    HV --> VPWR
    HV --> VPLUS
    HV --> VMINUS
    HV --> ANA6
    B5 --> VREF
    L33 --> REF25
```

> **Galvanic Isolation Strategy (POR vs. Alternative Design):**
> - **POR (`CH32H417`):** Built-in **1.5 kVrms isolated 10/100M Ethernet** (`HR911105A` MagJack, ~$1.20 BOM) paired with an isolated USB-C wall-wart PD adapter provides full floating lab isolation whenever needed — while dropping ~$20+ of BOM (`URB2424YMD-30WR3`, `B0505S-2WR3`, `ADuM3165`, `ISO1640`, `HUSB238`).
> - **Alternative Design (`NXP MCX N947`):** Preserved in [`docs/PINOUT_MCXN947.md`](PINOUT_MCXN947.md) and `make fw-frdm` for an optional on-board 1.5 kV USB-isolated variant (~$54.65 BOM).

### 1B. Current Live Bench Dev Board — `nanoCH32H417` Power Map & A-to-A Safety Rule

```mermaid
flowchart LR
    J4["J4: WCH-LinkE USB-C\n5V -> F1 -> U5 (CH217K) -> SB7"] -->|"SB7"| RAIL5["Board 5V Rail (SHARED!)\nNO diode from USB1 Pin 1!\nUnplug J4 or tape Pin 1 for USB3"]
    USB1["USB1 (Type-A 5G Pin 1)\n& J3 PD (J1 Keep OPEN)"] -. "Direct 5V Tie!" .-> RAIL5
    RAIL5 -->|"5V"| U2["U2: ME6211 3.3V LDO\n3V3 / VDDIO / VDDA / ETH"] -->|"3.3V"| MCU["CH32H417QEU6 Silicon\n480 MHz V5F + 120 MHz V3F"]
```

---

## 2. Communication Bus & Signal Routing Diagram — `CH32H417` POR (Grouped by Power Domain)

Designed for direct **KiCad schematic sheet partitioning** — every bus lists exact protocol, speed, pin assignment, and power domain crossing.

![Communication Bus & Signal Routing Diagram — CH32H417 POR](diagrams/02_comm_bus_and_signals_diagram.png)

```mermaid
flowchart LR
    subgraph HOST_IF["HOST INTERFACES"]
        USB3["USB-C: 5 Gbps USB 3.0 + PD\nSSTX± (Pins 124/123 + 0.1uF)\nSSRX± (Pins 127/126) | 90R Diff\nCC1/CC2: PB3/PB4 (On-Chip PD)\nEP1: pw_rpc | EP2: 40MB/s Stream"]
        ETH["RJ45: HR911105A (1.5 kV ISO)\nMDIT± / MDIR± (Pins 12-15)\nLEDs: PF0/PF2 (AF10)\nIPv6 fe80:: + IPv4 :4441 + mDNS"]
        DBG["SWD / UART1 Debug Header\nSWCLK/SWDIO: PB8/PB9 (Preserved!)\nUSART1 IRQ: PA9/PA10 (115200)"]
    end

    subgraph CORE_3V3["Domain: 3.3V_SYS / 1.2VA (CH32H417QEU6 QFN-128 — POR)"]
        MCU["WCH CH32H417QEU6 (480 MHz V5F + 120 MHz V3F)\n• Shared AXI SRAM DMA: DAC/ADC (0x20150000),\n  ETH (0x20160000), USBSS (0x20168000, 96 KB)\n• On-Chip 5G USBSS + 100M ETH PHY + USB-PD\n• DAC1/2 (PA4/PA5) | ADC1/2 (PA6/PA7) | HSADC0 (PC0)\n• DMM (PA3) | VREFINT | I2C | SPI | QSPI/SDIO\n• 8-ch DIO + OE# + SWDIO_DIR + Pull-Up Gate"]
        STORE["W25Q64 (8 MB QSPI) / MicroSD\nUSB MSC Drag-Drop OTA,\nDeep Captures & Cal Backup"]
        PSUCTL["I2C -> 3x INA219 (0x40/41/44)\nSPI -> MCP4251 Dual Digipot\n+ Hardware Foldback Sense"]
    end

    subgraph ANA["Domain: ±6V_ANA / VBUS_HV (Front BNC & Banana)"]
        SCOPE["2-Ch Scope AFE (CH1/CH2 BNC, ±15V Safe)\n1M||15pF -> OPA2350 -> Post-Buf Mux\n-> ADC1/2 (12b) & HSADC (20 MSPS)\n(Opt. Rev2: AD9288 40M via 32-bit UHSIF)"]
        AWGDMM["Dual AWG, ±30V DMM & BIST Loopback\nDAC1/2 -> 250kHz LPF -> ±5V 50R BNC\nPA3 -> ±30V DMM (220R PTC + BAT54S)\nTMUX1108 + REF3025 + 10.00 kOhm Ref"]
    end

    subgraph DIO_DOM["Domain: VREF_OUT (1.8 / 3.3 / 5.0V — Rear 2x6)"]
        LVL["SN74LVC4T245 + Switchable B-Side Pull-Ups\n• A-Side BIST: OE#=HI -> MCU Internal PU/PD + Walking-1\n• B-Side BIST & Bus Pirate 'P': 100k PD + Gated 4.7k PU\n• DIO0=SWCLK | DIO1=SWDIO | DIO2=nRST | DIO3/4=UART"]
    end

    USB3 <-->|"5G USBSS + PD"| MCU
    ETH <-->|"100M MDI±"| MCU
    DBG <-->|"SWD/UART1"| MCU
    MCU <-->|"QSPI/SDIO"| STORE
    MCU <-->|"I2C/SPI"| PSUCTL
    SCOPE -->|"ADC1/2 + HSADC"| MCU
    MCU <-->|"DAC1/2 + DMM + Mux"| AWGDMM
    MCU <-->|"8b DIO + OE/DIR/PU"| LVL
```

### Live `nanoCH32H417` Silicon Bus Map (Active Bench Prototype)

| Bus / Interface | Power Domain | Exact Pins (`U1` QFN-128) | Speed / Protocol | Status |
| --- | --- | --- | --- | --- |
| **WCH-LinkE SWD + UART1** | `3V3` (`WL_3V3` / `VDDIO`) | `PB8/PB9` (via `SB5/SB6`), `PA9/PA10` | SWD + `115200` IRQ `pw_rpc` | **LIVE** |
| **10/100M Ethernet (`J11`)** | `3V3` ↔ **1.5 kV MagJack** | `MDIT±`/`MDIR±` (12–15), `PF0`/`PF2` LEDs | Dual-Stack IPv6 `fe80::` + IPv4 `:4441`, mDNS | **LIVE** |
| **Analog Loopback / Scope / AWG** | `3.3V` (`VDDA` / `1.65V` mid) | `PA4/PA5` (DAC1/2 ↔ ADC1/2), `PA6/PA7` (`J10` Ext), `PA3` (DMM), `PC0` (HSADC0) | Dual 12-bit 800 kSPS DMA + 10-bit 20 MSPS HSADC | **LIVE** |
| **USB 3.0 SuperSpeed (`USB1`)** | `5V` (direct tie) / `1.2VA` | `SSTX±` (124/123 via `C39/C40`), `SSRX±` (127/126) | **5 Gbps USBSS-Only** (preserves `PB8/PB9` SWD!) | **Phase 3 (~Jan 2)** |
| **USB-C PD Sink (`J3`)** | `VBUS_CC` (`J1` open) / `3V3` | `PB3` (`CC1`), `PB4` (`CC2`), `PA11/PA12` (`OTG_FS`) | On-chip USB-PD BMC PHY | **Phase 3 (~Jan 2)** |

---

## 3. Software Control Hub, Trigger Pipeline & CH32H417 POR Roadmap

![Software, Trigger Pipeline, and CH32H417 POR Roadmap](diagrams/03_software_and_trigger_architecture.png)

```mermaid
flowchart LR
    P1["Phase 1: DONE\nCH32H417 Analog\nDAC1/2, ADC1/2, 20M HSADC\nSelf-Cal + 8-Check BIST\nTrigger Modes (6/6 HW)"]
    P2["Phase 2: DONE\n10/100M Ethernet (J11)\nDual-Stack IPv6 fe80::\n+ IPv4 + mDNS + Auto\nPrusa Self-Test & AI GUI"]
    P3["Phase 3: ~Jan 2\nUSB 3.0 SuperSpeed\n(Cable in Holiday Ship)\n5 Gbps USBSS Bulk (USB1)\nUSB-C PD (J3) + 40MB/s"]
    P4["Phase 4: Jan 2027\nCH32H417 KiCad PCB\nSubsystem Breakouts\nAFE/AWG/PSU/DIO Rev1\n4-Layer PCB + Al Case"]
    P5["Phase 5: Spring 2027\nQty 25 PCBA Run\n~$25-32 At-Cost BOM\nJLCPCB Assembly\nAutomated EOL Suite"]

    P1 --> P2 --> P3 --> P4 --> P5
```
