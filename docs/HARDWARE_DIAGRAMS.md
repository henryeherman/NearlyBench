# NearlyBench — Hardware Power Tree, Communication Bus & System Diagrams

Visual engineering diagrams structured specifically for **KiCad schematic capture** and **live hardware inspection**:
1. **Power-Only Diagram** (isolation boundary, voltage/current budgets, 30W brick + 5V-USB reduced-power OR-ing, thermal paths, and `nanoCH32H417` USB-A↔A VBUS safety).
2. **Communication Bus & Signal Routing Diagram (with Power Domains)** (every audited MCU pin, bus protocol, clock rate, and voltage domain across `GND_HOST`, `1.5 kV Moat`, `3.3V_ISO`, `±6V_ISO`, and `VREF_OUT`, plus the live `nanoCH32H417` pin map).
3. **End-to-End Software, Trigger Engine & Hardware Roadmap Diagram**.

All diagrams include both **editable Mermaid blocks** and **high-DPI PNGs** in [`docs/diagrams/`](diagrams/) regenerated via [`scripts/generate-diagrams.py`](../scripts/generate-diagrams.py).

---

## 1. Power-Only Diagram (KiCad Power Tree & Isolation Domains)

![Power Tree and Isolation Domains](diagrams/01_power_tree_diagram.png)

### 1A. Target Rev1 PCB — 1.5 kV Galvanically Isolated Power Tree (`MCX N947`)

```mermaid
flowchart LR
    subgraph HOST_PWR["HOST POWER DOMAIN (GND_HOST)"]
        VBUS["USB-C VBUS\n5V - 20V (up to 65W)\nTVS + LC EMI Filter"]
        PD["HUSB238 PD Sink\nNegotiates 5V/9V/12V/15V/20V"]
        PRE5["MP2315GJ Buck\n4.5-28V -> 5V_HOST"]
        VBUS --> PD
        VBUS --> PRE5
    end

    subgraph MOAT_PWR["1.5 kV ISOLATION MOAT (2.5 - 3.0 mm Straight-Line Keepout)"]
        BRICK["Mornsun URB2424YMD-30WR3\n9-36V -> +24V_ISO @ 1.25A\n30W (~26W Net @ 89%)\nThermal Pad -> Al Roof"]
        AUX["B0505S-2WR3 (2W)\n5V_HOST -> +5V_AUX_ISO\n(Universal 5V Laptop Mode)"]
        YCAP["2.2 nF Class Y1/Y2\nEMI Return Cap"]
    end

    subgraph ISO_PWR["ISOLATED POWER DOMAIN (GND_ISO — Floating ±1500V)"]
        RAIL24["+24V_ISO Rail\nSense: PG_24V_ISO (PIO1_6)\nAbsent -> 5V Reduced Mode"]
        VPWR["V_PWR Buck Reg\n0.8V - 18V @ 2.5A\nCap: min(PD, 26W - rails)\n(~24-25W Continuous)"]
        VPLUS["V+ Linear Reg\n0V to +10V @ 300 mA\nR_sense=2.7R | 330mA Foldback\nThermal Pad -> Al Case"]
        INV["Inverting Buck-Boost\n+24V_ISO -> -12V_ISO"]
        VMINUS["V- Linear Reg\n0V to -10V @ 300 mA\n330mA Foldback"]
        ANALOG6["±6V_ISO Low-Noise Rails\n(OPA2350 Scope AFE &\n±5V AWG Output Stage)"]
        BUCK5["+24V -> +5V_MAIN_ISO\nIdeal-Diode OR w/ +5V_AUX"]
        LDO33["+3.3V_ISO LDO\nMCXN947 VDD/VDDA\nW25Q64 QSPI | AD9288"]
        REF25["REF3025 (2.500V ±0.2%)\nBIST & ADC/DAC Ref"]
        VREF_DIO["Selectable VREF_OUT\n1.8V / 3.3V / 5.0V\n(DIO0-7 / CMSIS-DAP)"]
    end

    VBUS -->|"12V-20V PD"| BRICK --> RAIL24
    PRE5 -->|"Always-On 5V"| AUX --> BUCK5
    RAIL24 --> VPWR
    RAIL24 --> VPLUS
    RAIL24 --> INV --> VMINUS
    RAIL24 --> ANALOG6
    RAIL24 --> BUCK5 --> LDO33 --> REF25
    BUCK5 --> VREF_DIO
```

### 1B. Current Live Bench Hardware — `nanoCH32H417` Power Tree & A-to-A Safety Rule

```mermaid
flowchart LR
    J4["J4: WCH-LinkE USB-C\n5V Input"] --> F1["F1 Fuse\nWL_5V"] --> U5["U5: CH217K Load Switch\n+ SB7 Solder Bridge"] --> RAIL5["Board 5V Rail\n(NO Diode to USB1!)"]
    U4["U4: ME6211 3.3V\n(WL_3V3 for CH32V305)"]
    F1 --> U4
    USB1["USB1: USB 3.0 Type-A\nPin 1 VBUS\n⚠ UNPLUG J4 or TAPE PIN 1!"] -. "Direct Tie!" .-> RAIL5
    J3["J3: USB-C PD\nVBUS_CC"] -. "J1 Jumper\n(Keep OPEN)" .-> RAIL5
    RAIL5 --> U2["U2: ME6211 3.3V LDO\n3V3 / VDDIO / VDDA / VREF"]
```

---

## 2. Communication Bus & Signal Routing Diagram (with Power Domains)

Designed for direct **KiCad schematic sheet partitioning** — every bus shows exact protocol, speed, pin assignment (`MCXN947VNL` HLQFP-100 62-pin zero-conflict audit), and power domain crossing.

![Communication Bus and Signal Routing Diagram](diagrams/02_comm_bus_and_signals_diagram.png)

```mermaid
flowchart LR
    subgraph DOM_HOST["Power Domain: GND_HOST / 5V_HOST"]
        USBC_BUS["USB-C Port\nD+/D- (480 Mbps HS)"]
        HUSB_BUS["HUSB238 PD Controller\nI2C Slave (0x08)"]
    end

    subgraph DOM_MOAT["1.5 kV Signal Isolators"]
        ADUM["ADuM3165 (480 Mbps)\n+ 24 MHz External XTAL"]
        ISO1640["ISO1640 Isolated I2C\n(400 kHz)"]
    end

    subgraph DOM_3V3["Power Domain: 3.3V_ISO / GND_ISO"]
        MCU["NXP MCXN947VNL (HLQFP-100, 150 MHz)\nAudited 62/62 Pins — Zero Conflicts\n• USB1_DP/DM (Dedicated HS PHY)\n• FLEXIO0_D0..7 (PIO0_16..23) + D8..15 (PIO2_0..7)\n• FLEXSPI0_A (PIO3_0, 3_6..11)\n• LPI2C2 (PIO4_0/4_1) | LPSPI4 (PIO1_8..11)\n• DAC0/1/2 (PIO4_2/4_3/4_6) | LPCMP0 (PIO1_3/1_4)\n• LPADC0 (PIO4_19/4_23) | GPIO3 (DIO0-7)\n• SWDIO_DIR (PIO1_5) | PG_24V_ISO (PIO1_6)"]
        QSPI["W25Q64JVSSIQ (8 MB)\nFLEXSPI0_A Quad-SPI\n(USB MSC Staging + Cal)"]
        INA["3x INA219 Monitors\nLPI2C2 (0x40, 0x41, 0x44)\nV+, V-, V_PWR Sense"]
        DIGIPOT["MCP4251 Dual Digipot\nLPSPI4 (PIO1_8..11)\nPSU Setpoint Control"]
    end

    subgraph DOM_ANALOG["Power Domain: ±6V_ISO & +24V_ISO"]
        AD9288["AD9288 Dual 8-bit ADC\n40 MSPS Parallel Bus (16-bit)\nCH1/CH2 OPA2350 AFE (±15V Safe)"]
        AWG_STG["Dual AWG Output Stage\n250 kHz Sallen-Key LPF\n±5V Hi-Z / 50R (1W Safe)"]
        DMM_STG["DMM Front-End (±30V Safe)\n220R PTC + Diode + BAT54S\n+ TMUX1108 BIST/Loopback Mux"]
    end

    subgraph DOM_VREF["Power Domain: Selectable VREF_OUT (1.8 / 3.3 / 5.0V)"]
        LVL["SN74LVC4T245 Level Shifters\nDir Ctrl: PIO1_5 (SWDIO_DIR)"]
        HDR["Rear 2x6 Header (DIO 0-7)\nDIO0=SWCLK | DIO1=SWDIO\nDIO2=nRST | DIO3/4=Target UART\nSUMP Logic | Bus Pirate | CMSIS-DAP"]
    end

    USBC_BUS <-->|"USB 2.0 HS 480M"| ADUM <-->|"USB1"| MCU
    HUSB_BUS <-->|"I2C"| ISO1640 <-->|"LPI2C2 400kHz"| MCU
    MCU <-->|"LPI2C2"| INA
    MCU <-->|"LPSPI4"| DIGIPOT
    MCU <-->|"FLEXSPI0_A"| QSPI
    AD9288 -->|"FLEXIO0_D0..15 (40MHz)"| MCU
    MCU -->|"DAC0/1 + FlexPWM"| AWG_STG
    DMM_STG <-->|"LPADC0 + GPIO Mux"| MCU
    MCU <-->|"GPIO3 + SWDIO_DIR"| LVL <-->|"1.8-5V IO"| HDR
```

### 2B. Current Live Silicon Bus Map — `nanoCH32H417` (`WCH CH32H417QEU6`)

| Bus / Interface | Power Domain | Exact Pins (`U1` QFN-128) | Speed / Protocol | Status |
| --- | --- | --- | --- | --- |
| **WCH-LinkE SWD + UART1** | `3V3` (`WL_3V3` / `VDDIO`) | `PB8/PB9` (via `SB5/SB6`), `PA9/PA10` | SWD + `115200` IRQ `pw_rpc` | **LIVE** |
| **10/100M Ethernet (`J11`)** | `3V3` ↔ **1.5 kV MagJack** | `MDIT±`/`MDIR±` (12–15), `PF0`/`PF2` LEDs | Dual-Stack IPv6 `fe80::` + IPv4 `:4441`, mDNS | **LIVE** |
| **Analog Loopback / Scope / AWG** | `3.3V` (`VDDA` / `1.65V` mid) | `PA4/PA5` (DAC1/2 ↔ ADC1/2), `PA6/PA7` (`J10` Ext), `PA3` (DMM), `PC0` (HSADC0) | Dual 12-bit 800 kSPS DMA + 10-bit 20 MSPS HSADC | **LIVE** |
| **USB 3.0 SuperSpeed (`USB1`)** | `5V` (direct tie) / `1.2VA` | `SSTX±` (124/123 via `C39/C40`), `SSRX±` (127/126) | **5 Gbps USBSS-Only** (preserves `PB8/PB9` SWD!) | **Phase 3 (~Jan 2)** |
| **USB-C PD Sink (`J3`)** | `VBUS_CC` (`J1` open) / `3V3` | `PB3` (`CC1`), `PB4` (`CC2`), `PA11/PA12` (`OTG_FS`) | On-chip USB-PD BMC PHY | **Phase 3 (~Jan 2)** |

---

## 3. Software Control Hub, Trigger Pipeline & Hardware Roadmap

![Software, Trigger Pipeline, and Hardware Roadmap](diagrams/03_software_and_trigger_architecture.png)

```mermaid
flowchart LR
    subgraph Clients["Clients (Zero Bus Contention)"]
        GUI["nb-app GUI (8 Tabs)\nLive FFT, Triggers, Self-Test"]
        WEB["host/web WebGL2 + WebUSB"]
        AI["AI Tutor / MCP + nb CLI"]
    end

    subgraph Hub["nb-app Control Hub (:8090)"]
        RPC["JSON-RPC 2.0 + SSE\nself_test_guide.rs"]
        TR["Transports: IPv6 Auto | USB Bulk | Serial | QEMU VirtBus"]
    end

    subgraph Pipeline["Firmware Trigger & HAL (Zephyr 4.5.99)"]
        DMA["3x Oversized DMA\n(AXI SRAM 0x20151000)"]
        TRIG["scope_trigger.cpp\nSchmitt ±30mV | Holdoff\nAUTO / NORMAL / SINGLE"]
        HAL["HAL: Sim | VirtBus | MCXN947 | CH32H417"]
    end

    GUI --> TR
    WEB --> RPC --> TR
    AI --> RPC
    TR -->|"pw_rpc / pw_hdlc"| DMA --> TRIG --> HAL
```
