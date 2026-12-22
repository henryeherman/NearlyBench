# NearlyBench Architecture & QEMU Simulator Design

## 1. Firmware Hardware Abstraction Layer (HAL)

To run identical RPC services, SUMP logic analyzer, Bus Pirate CLI, BIST/self-cal, and power-budgeting logic across **QEMU (`mps2/an521/cpu0`)**, **`native_sim`**, **`frdm_mcxn947`**, and the custom **NearlyBench Rev1 PCB**, all hardware access goes through `firmware/app/src/hal/nb_hal.h`.

| Layer | QEMU (`mps2/an521/cpu0`) | FRDM-MCXN947 / NearlyBench HW |
| --- | --- | --- |
| **CPU Core** | ARM Cortex-M33 (emulated by QEMU `mps2-an521`) | NXP MCX N947 dual ARM Cortex-M33 @ 150 MHz |
| **RPC Transport** | `UART1` (`pw_hdlc` + `pw_rpc`) → TCP `:4441` | USB1 HS Bulk EP1 (`udc_mcux_ehci`, WebUSB) |
| **SUMP Logic Analyzer** | `UART2` → TCP `:4442` (bridged to PTY for PulseView) | USB CDC-ACM #1 (EP2) |
| **Bus Pirate CLI** | `UART3` → TCP `:4443` (bridged to PTY / TCP) | USB CDC-ACM #2 (EP3) |
| **Console / Logs** | `UART0` → stdio / TCP `:4440` | SWD / UART / `pw_system` log channel |
| **Analog & Power Plant** | `nb_hal_sim.cpp` (virtual circuit physics engine) | `nb_hal_mcxn947.cpp` (AD9288 FlexIO/SmartDMA, DAC0/1, INA219/226, HUSB238, MCP4251, ADC0) |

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
