# NearlyBench Architecture & QEMU Simulator Design

> For full visual **Mermaid & high-DPI hardware block diagrams** (live `nanoCH32H417` pinout/power map, Rev1 1.5 kV isolated PCB architecture, trigger pipeline, and bring-up roadmap), see [`docs/HARDWARE_DIAGRAMS.md`](HARDWARE_DIAGRAMS.md).

## 0. High-Level System Block Diagram

```mermaid
flowchart LR
    A["Desktop GUI (nb-app)\nWebGL2 UI | CLI (nb) | AI MCP"] -->|"JSON-RPC :8090 / SSE"| B["nearlybench-core\nIPv6 Auto | USB Bulk | Serial | QEMU"]
    B -->|"Pigweed pw_rpc / pw_hdlc"| C["Zephyr 4.5.99 Firmware\nServices + Trigger Engine"]
    C --> D["nb_hal.h\nQEMU Sim | VirtBus PlantSim\nMCX N947 | CH32H417 Silicon"]
```

## 1. Firmware Hardware Abstraction Layer (HAL)

To run identical RPC services, SUMP logic analyzer, Bus Pirate CLI, BIST/self-cal, CMSIS-DAP, and power-budgeting logic across **ARM QEMU (`mps2/an521/cpu0`, both built-in plant and Option A `virtbus`)**, **RISC-V 32 QEMU (`qemu_riscv32`)**, **`native_sim`**, **`frdm_mcxn947`**, **`nanoch32h417`**, and custom **NearlyBench PCBs**, all hardware access goes through `firmware/app/src/hal/nb_hal.h`.

| Layer | QEMU (`mps2/an521` & `qemu_riscv32`) | FRDM-MCXN947 / Isolated USB-HS | MuseLab `nanoCH32H417` / CH32H417 (USB 3.0 + Ethernet) |
| --- | --- | --- | --- |
| **CPU Core** | ARM Cortex-M33 / RISC-V 32 (`qemu_riscv32`) | NXP MCX N947 dual ARM Cortex-M33 @ 150 MHz | WCH CH32H417QEU6 dual RISC-V (V5F @ 480 MHz + V3F @ 120 MHz) |
| **RPC Transport** | `UART1` (`pw_hdlc` + `pw_rpc`) → TCP `:4441` | USB1 HS Bulk EP1 (`udc_mcux_ehci`, WebUSB) | Bring-up: `USART1` (`serial:///dev/ttyACM*`); Prod: **USB 3.0 Bulk (5 Gbps)** + **10/100M Ethernet TCP `:4441` / WS `:8080`** |
| **SUMP Logic Analyzer** | `UART2` → TCP `:4442` (bridged to PTY for PulseView) | USB CDC-ACM #1 (EP2) | USB CDC-ACM / Ethernet TCP `:4442` |
| **Bus Pirate CLI** | `UART3` → TCP `:4443` (bridged to PTY / TCP) | USB CDC-ACM #2 (EP3) | USB CDC-ACM / Ethernet TCP `:4443` |
| **Console / Logs** | `UART0` → stdio / TCP `:4440` | SWD / UART / `pw_system` log channel | WCH-LinkE SWD / `pw_system` |
| **Analog & Power Plant** | `nb_hal_sim.cpp` (or Option A `virt_bus.cpp` → Rust `nearlybench-plantsim` over `UART4`) | `nb_hal_mcxn947.cpp` (AD9288 FlexIO/SmartDMA, DAC0/1, INA219/226, HUSB238, MCP4251, ADC0) | `nb_hal_ch32h417.cpp` (on-chip 10/100M ETH PHY, 20 MSPS HSADC / UHSIF, DAC1/2, USBSS, USB-PD) |

### Planned 10/100M Ethernet Transport (CH32H417 Option 1)
- Uses the **integrated CH32H417 10/100M MAC + PHY** + single RJ45 MagJack (`HR911105A`, ~$1.20 BOM, 1500 Vrms galvanic isolation, zero external PHY IC).
- Reuses the exact TCP port layout (`:4441` `pw_rpc`, `:4442` SUMP, `:4443` Bus Pirate, `:8080` HTTP/WS WebGL UI + AI REST API) plus mDNS (`nearlybench-XXXX.local`), so `nb`, `nb-app`, `nb-agent`, and `host/web` work over LAN with zero protocol changes.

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

## 3. Scope Acquisition Modes (AD9288 Bandwidth Alignment)

Because AD9288-40 dual 8-bit @ 40 MSPS produces 80 MB/s (exceeding the ~35–42 MB/s practical USB 2.0 HS bulk ceiling):
- **Triggered Burst Mode (`MODE_BURST`):** Up to 40 MSPS into SRAM capture buffers, then read out as `ScopeFrame` chunks.
- **Continuous Stream Mode (`MODE_STREAM`):** Decimated streaming up to 15 MSPS dual-channel (or 30 MSPS single-channel) for live roll/FFT view.

## 4. Wire Protocol Compatibility

The Rust host crate `nearlybench-proto` speaks the **exact upstream Pigweed wire protocol**:
- **HDLC framing (`pw_hdlc`):** `0x7E` frame delimiters, `0x7D` byte-stuffing, varint address (`1` for RPC), control byte (`0x03`), payload, IEEE 802.3 CRC-32 FCS.
- **RPC envelope (`pw.rpc.internal.Packet`):** Standard Pigweed packet protobuf (`REQUEST`, `RESPONSE`, `SERVER_STREAM`, `CLIENT_STREAM`, `SERVER_ERROR`, `CLIENT_ERROR`) with FNV-1a 32-bit service/method IDs (`pw_rpc` hash algorithm).

This guarantees full interoperability between the Rust SDK/CLI/AI-Agent API, future `pw_web` TypeScript browser UI, and upstream `pw_console`.
