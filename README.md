# NearlyBench

An open-source, student-proof, at-cost (~$38.85 BOM @ Qty 25) USB test and measurement instrument for undergraduate circuits education — built around the **NXP MCX N947** (`MCXN947VNL` HLQFP-100, dual ARM Cortex-M33), **Zephyr RTOS**, **Google Pigweed (`pw_rpc` / `pw_hdlc`)**, and a **Rust host SDK / Desktop App / WebGL2+WebUSB UI / AI-agent API**.

## Features

- **2-Channel Oscilloscope (CH1, CH2):** 1 MΩ || 15 pF, ±15V continuous fault tolerance, 40 MSPS dual-channel AD9288 (**Burst Mode** up to 40 MSPS into SRAM; **Stream Mode** up to 15 MSPS continuous over USB-HS).
- **2-Channel Arbitrary Waveform Generator (AWG1, AWG2):** 50 Ω output, ±5V Hi-Z, short-circuit safe (internal 12-bit DACs, 100 Hz–200 kHz sine; FlexPWM square-wave step/harmonic check for HF BIST).
- **Triple Programmable Power Supply:**
  - `V+`: 0V to +10V @ 300 mA (linear, foldback protected)
  - `V-`: 0V to -10V @ 300 mA (linear, foldback protected)
  - `V_PWR`: 0.8V to 18V @ up to 2.5A (**~24W–25W continuous**, dynamically capped to `min(PD_contract, 26W - rail_overhead)` by the 30W isolated DC-DC brick)
- **Student-Proof DMM (V / Ω / Diode):** ±30V tolerant even in Ω mode via 220 Ω PTC + blocking diode.
- **8-Channel Logic Analyzer, Bus Pirate & CMSIS-DAP v2 Debug Probe (DIO 0–7):** 1.8V / 3.3V / 5.0V selectable `VREF_OUT`, SUMP protocol (PulseView / sigrok), VT100 Bus Pirate CLI, and a software-selectable **1.5 kV isolated CMSIS-DAP v2 SWD programmer/debugger** (`DIO0=SWCLK`, `DIO1=SWDIO`, `DIO2=nRESET`, `DIO3/4=Target UART`) compatible with OpenOCD, `probe-rs`, `pyocd`, VS Code, and built right into `nb-app` & `host/web/`.
- **1.5 kV Galvanic Isolation:** ADuM3165 (480 Mbps USB + dedicated 24 MHz clock) + ISO1640 (HUSB238 PD I2C) + 30W isolated DC-DC brick (~26W net @ ~87% efficiency).
- **Built-In Self-Test (BIST) & Self-Calibration:** 2.500V reference, 10.00 kΩ reference resistor, internal loopback mux (100 Hz–200 kHz DAC sweep + FlexPWM HF step/harmonic check), and CRC-32 NVS calibration storage.
- **QEMU Dual Cortex-M33 Simulator:** Run real ARM Cortex-M33 Zephyr + Pigweed firmware in QEMU (`mps2-an521`) with a simulated analog/digital circuit plant before hardware arrives.
- **Rust Desktop Workbench with Live Control RPC (`nb-app`) & Direct USB (`nusb`):** Native GPU-accelerated `egui` app (Scope, Live FFT, Bode Plotter, AWG, PSU/DMM, Bus Pirate, BIST, QEMU Virtual Bench) supporting both QEMU TCP (`127.0.0.1:4441`) and direct High-Speed USB Bulk (`--rpc usb` / `usb://SERIAL`), with an embedded CORS-enabled **JSON-RPC 2.0 + SSE Control Server (`:8090`)**, live Teaching Banners & plot markers, `nb app` CLI client, and `nb-agent --app-rpc --mcp` AI co-pilot mode — eliminating USB bus contention so humans and AI tutors share one live instrument.
- **Zero-Install WebGL2 + WebUSB Browser UI (`host/web/`):** Hardware-accelerated WebGL2 oscilloscope, live FFT spectrum, Guided IR Morse Decoder, AWG/PSU/DMM/BIST controls, and dual transport (Live `nb-app` Control RPC over HTTP/SSE or direct Chromium WebUSB Bulk speaking wire-identical Pigweed `pw_hdlc` / `pw_rpc`).
- **Automated Testing, SPICE Verification, Coverage & HIL/EOL CI (`make test`, `make spice-test`, `make coverage`, GitHub Actions):** Zephyr `ztest` firmware unit suite on `native_sim` (ASan+UBSan, `9/9` passing, `60.4%` line / `74.0%` function coverage), **PySpice + `ngspice` analog circuit verification (`5/5` passing: Scope AFE, AWG LPF/50 Ω, DMM ±30V, PSU foldback/100 µF stability)**, `cargo clippy -D warnings`, 13 Rust unit/contract tests, 11 Web unit/transport tests (`84–96%` V8 coverage), 9-stage QEMU E2E suite, 10-test Python Integration/HIL suite (incl. CMSIS-DAP), 2 live streaming/mux tests, and Qty-25 EOL runner.

## Quick Start (Docker Only — Zero Local Tooling)

Only `git`, `make`, and `docker` are needed on your machine:

```bash
# Full one-command setup, build, and all test suites (or run `make test` anytime)
make setup
make test

# Terminal 1: Launch QEMU Cortex-M33 simulator
make sim-up

# Terminal 2: Launch the desktop GUI workbench (with Live Control RPC on :8090)
# (When physical MCX N947 hardware arrives, connect directly via `--rpc usb`)
make app

# Terminal 3 (Option A): Run the guided Python RC Low-Pass Filter & Safety Lab live inside nb-app:
make teach-demo

# Terminal 3 (Option B): Serve the zero-install WebGL2 + WebUSB browser workbench on http://127.0.0.1:5173
make web-dev
```

See [docs/GETTING_STARTED.md](docs/GETTING_STARTED.md) for the complete step-by-step recreation guide, PulseView SUMP bridge, Bus Pirate terminal, and MCP AI-agent setup.

## Documentation

| Document | Contents |
| --- | --- |
| [docs/GETTING_STARTED.md](docs/GETTING_STARTED.md) | Zero-to-running Docker recreation, CLI examples, PulseView/Bus Pirate, HTTP & MCP AI API |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | HAL boundary, QEMU multi-UART mapping, virtual circuit plant, and Pigweed wire compatibility |
| [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md) | Protobuf codegen flow, adding RPCs/DUTs, and FRDM-MCXN947 hardware bring-up plan |
| [docs/CONCEPT_SPEC.md](docs/CONCEPT_SPEC.md) | Full hardware, protection, power, pinout, BOM, and BIST engineering specification |
| [docs/PINOUT_MCXN947.md](docs/PINOUT_MCXN947.md) | MCX N947VDF HLQFP-100 pin allocation and pre-layout verification checklist |
| [hardware/README.md](hardware/README.md) | PCB layout guardrails and [Qty 25 BOM CSV](hardware/bom/bom_qty25.csv) |

## Repository Structure

| Path | Description |
| --- | --- |
| `proto/` | Protobuf service schemas (`lab_instrument.proto`, `sim_bench.proto`) + Nanopb `.options` |
| `firmware/` | Zephyr 4.4 + Pigweed (`pw_rpc`, `pw_hdlc`) firmware, HAL (`sim` & `mcxn947`), SUMP, Bus Pirate |
| `host/rust/` | Rust workspace (`nearlybench-proto`, `nearlybench-core` with TCP + `nusb` USB Bulk, `nearlybench-sim`, `nearlybench-cli`, `nearlybench-agent`, `nearlybench-app`) |
| `host/web/` | TypeScript + Vite + WebGL2 + WebUSB browser instrument UI (`make web-dev`, `make web-build`, `make web-test`) |
| `tests/` | Python Integration / HIL test suite (`test_instrument_hil.py`) and Qty-25 EOL manufacturing acceptance runner (`eol_acceptance.py`) |
| `docker/` | Reproducible Docker build & simulation environment (Zephyr SDK, QEMU, Rust, Node.js/npm) |
| `hardware/` | BOM, MCX N947 pinout matrix, KiCad workspace & PCB layout rules |
| `scripts/` | Docker runner helper, 9-stage QEMU E2E suite (`verify-e2e.sh`), and HIL/EOL runner (`run-integration.sh`) |
| `docs/` | Recreation, architecture, developer, and hardware specifications |

## Licensing

- **Software & Firmware:** [Apache-2.0](LICENSE-APACHE)
- **Hardware Designs & BOM:** [CERN-OHL-P v2](LICENSE-HARDWARE)
