# NearlyBench Architecture & QEMU Simulator Design

> For full visual **Mermaid & high-DPI hardware block diagrams** (live `nanoCH32H417` pinout/power map, Rev1 1.5 kV isolated PCB architecture, trigger pipeline, and bring-up roadmap), see [`docs/HARDWARE_DIAGRAMS.md`](HARDWARE_DIAGRAMS.md).

## 0. High-Level System Block Diagram

```mermaid
flowchart LR
    A["Desktop GUI (nb-app)\nWebGL2 UI | CLI (nb) | AI MCP"] -->|"JSON-RPC :8090 / SSE"| B["nearlybench-core\nIPv6 Auto | USB Bulk | Serial | QEMU"]
    B -->|"Pigweed pw_rpc / pw_hdlc"| C["Zephyr 4.5.99 Firmware\nServices + Trigger Engine"]
    C --> D["nb_hal.h\nPOR: CH32H417 Silicon\nQEMU Sim | VirtBus | Alt: MCX N947"]
```

## 1. Firmware Hardware Abstraction Layer (HAL)

To run identical RPC services, oscilloscope trigger engine, SUMP logic analyzer, Bus Pirate CLI, BIST/self-cal, CMSIS-DAP, and power-budgeting logic across the **Plan of Record (POR) WCH CH32H417QEU6** (`nanoch32h417` & Rev1 PCB), **ARM QEMU (`mps2/an521/cpu0`, built-in plant & Option A `virtbus`)**, **RISC-V 32 QEMU (`qemu_riscv32`)**, **`native_sim`**, and the **Alternative Design NXP MCX N947** (`frdm_mcxn947`), all hardware access goes through `firmware/app/src/hal/nb_hal.h`.

| Layer | **POR: WCH CH32H417QEU6 (`nanoch32h417` / Rev1 PCB)** | QEMU (`mps2/an521` & `qemu_riscv32`) | Alternative Design: NXP MCX N947 (`frdm_mcxn947`) |
| --- | --- | --- | --- |
| **CPU Core** | Dual RISC-V (QingKe V5F @ 480 MHz + V3F @ 120 MHz) | ARM Cortex-M33 / RISC-V 32 (`qemu_riscv32`) | Dual ARM Cortex-M33 @ 150 MHz |
| **RPC Transport** | **10/100M Ethernet** Dual-Stack IPv6 `fe80::` + IPv4 `:4441` + mDNS (LIVE), **5 Gbps USB 3.0 Bulk** (Phase 3), & USART1 IRQ | `UART1` (`pw_hdlc` + `pw_rpc`) → TCP `:4441` | USB1 HS Bulk EP1 (`udc_mcux_ehci`, WebUSB + ADuM3165) |
| **Isolation Strategy** | **1.5 kVrms via on-board `HR911105A` Ethernet MagJack** (~$1.20) + isolated USB-C wall brick; direct USB-C PD (~$25–$32 BOM) | Simulated 1.5 kV isolated plant | On-board 1.5 kV USB (`ADuM3165` + `ISO1640` + 30W brick, ~$54.65 BOM) |
| **Analog & Power** | `nb_hal_ch32h417.cpp`: on-chip DAC1/2 DMA, dual 12-bit ADC1/2, 20 MSPS HSADC0, on-chip USB-PD (`PB3/PB4`), VREFINT, GPIO PU/PD BIST | `nb_hal_sim.cpp` (or Option A `virt_bus.cpp` → Rust `nearlybench-plantsim` over `UART4`) | `nb_hal_mcxn947.cpp` (AD9288 FlexIO/SmartDMA, DAC0/1, HUSB238, INA219, MCP4251) |

### Integrated 10/100M Ethernet Transport (CH32H417 POR — LIVE)
- Uses the **integrated CH32H417 10/100M MAC + PHY** + single RJ45 MagJack (`HR911105A`, ~$1.20 BOM, 1500 Vrms galvanic isolation, zero external PHY IC).
- Runs **concurrent dual-stack IPv6 Link-Local (`fe80::`) + IPv4** TCP `:4441` `pw_rpc`, mDNS/DNS-SD (`nearlybench.local` / `_nearlybench._tcp.local`), and dedicated UDPv6 `:4442` zero-config auto-discovery (`make app-ipv6`, `make nb-ipv6`, firewall-resilient via multicast wake + Linux Netlink `RTM_GETNEIGH`).

## 2. Virtual Circuit Plant (`nb_hal_sim.cpp`)

The in-firmware simulator models the complete analog/digital bench so host apps, AI agents, and students can develop and test real lab workflows without hardware:

- **Selectable Virtual DUTs (`SimBenchService`):**
  1. `DUT_LOOPBACK`: AWG1 → CH1, AWG2 → CH2 (clean amplitude/frequency verification).
  2. `DUT_RC_LOWPASS`: AWG1 → 1 kΩ + 100 nF RC filter ($f_c \approx 1.59\text{ kHz}$) → CH2 (CH1 monitors input, CH2 monitors attenuated/phase-shifted output).
  3. `DUT_RLC_RESONATOR`: Series RLC bandpass/notch response driven by AWG1.
  4. `DUT_MORSE_IR`: Simulated IR LED Morse code beacon ("CQ NEARLYBENCH") on CH1 + DIO0.
  5. `DUT_DIODE_CLIPPER`: 0.68V silicon diode clamp / forward-drop test for Scope & DMM.
  6. `DUT_BIST_CAL`: Internal calibration mux routing GND_ISO, 2.500V REF3025, 10.00 kΩ reference resistor, and loopback traces.
- **Fault Injection:**
  - Short-circuit `V+`, `V-`, or `V_PWR` to trigger 300 mA / PD-budgeted foldback & electronic fuse recovery.
  - Inject ±15V / ±30V student wiring mistakes on DMM Ω mode or Scope inputs.
  - Simulate USB-C PD charger tiers (15W / 30W / 45W / 65W) to verify `V_PWR` power-cap behavior against both PD contract and the 30W isolated DC-DC brick ceiling.

## 3. Scope Acquisition Modes (Rev1 Internal ADC Lock vs. Rev2/Pro)

- **Rev1 POR (`WCH CH32H417QEU6` — Locked for ~\$25–\$32 BOM):**
  - **Dual-Channel Synchronized Mode:** Uses on-chip simultaneous 12-bit **`ADC1`/`ADC2`** (`PA6`/`PA7` external probe or `PA4`/`PA5` internal DAC loopback) paced by `TIM3` TRGO + `DMA1_Channel1` (up to `800 kSPS` dual-channel, verified live on `nanoCH32H417` silicon).
  - **High-Speed Single-Channel Burst Mode (`MODE_BURST`):** Uses on-chip 10-bit **`20 MSPS` `HSADC0`** (`PC0`) via dedicated burst DMA into shared AXI SRAM (`0x20154000`), verified live on `nanoCH32H417`.
- **Rev2 / Pro Expansion (Deferred):** True simultaneous dual-channel `>10 MSPS/ch` capture (e.g., external **`AD9288BSTZ-40`** or faster dual ADC over the CH32H417's **32-bit `UHSIF`** parallel bus + 5 Gbps `USBSS` continuous streaming) is deferred to a future Rev2/Pro variant so Rev1 hits the ~\$29.90 BOM target.
- **Alternative Design (`NXP MCX N947` Legacy):** Separates `AD9288-40` Burst Mode (up to 40 MSPS into SRAM) from Stream Mode (up to 15 MSPS dual-channel over 480 Mbps USB-HS Bulk).

## 4. Wire Protocol Compatibility

The Rust host crate `nearlybench-proto` speaks the **exact upstream Pigweed wire protocol**:
- **HDLC framing (`pw_hdlc`):** `0x7E` frame delimiters, `0x7D` byte-stuffing, varint address (`1` for RPC), control byte (`0x03`), payload, IEEE 802.3 CRC-32 FCS.
- **RPC envelope (`pw.rpc.internal.Packet`):** Standard Pigweed packet protobuf (`REQUEST`, `RESPONSE`, `SERVER_STREAM`, `CLIENT_STREAM`, `SERVER_ERROR`, `CLIENT_ERROR`) with FNV-1a 32-bit service/method IDs (`pw_rpc` hash algorithm).

This guarantees full interoperability between the Rust SDK/CLI/AI-Agent API, future `pw_web` TypeScript browser UI, and upstream `pw_console`.
