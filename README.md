# NearlyBench

An open-source, student-proof, at-cost (~$38.50 BOM) USB test and measurement instrument for undergraduate circuits education — built around the **NXP MCX N947** (dual ARM Cortex-M33), **Zephyr RTOS**, **Google Pigweed (`pw_rpc` / `pw_hdlc`)**, and a **Rust host SDK & AI-agent API**.

## Features

- **2-Channel Oscilloscope (CH1, CH2):** 1 MΩ || 15 pF, ±15V continuous fault tolerance, 40 MSPS dual-channel AD9288 (burst + continuous streaming).
- **2-Channel Arbitrary Waveform Generator (AWG1, AWG2):** 50 Ω output, ±5V Hi-Z, short-circuit safe.
- **Triple Programmable Power Supply:**
  - `V+`: 0V to +10V @ 300 mA (linear, foldback protected)
  - `V-`: 0V to -10V @ 300 mA (linear, foldback protected)
  - `V_PWR`: 0.8V to 18V @ up to 2.5A (dynamically power-budgeted to negotiated USB-C PD + 30W isolated DC-DC brick)
- **Student-Proof DMM (V / Ω / Diode):** ±30V tolerant even in Ω mode via 220 Ω PTC + blocking diode.
- **8-Channel Logic Analyzer & Bus Pirate (DIO 0–7):** 1.8V / 3.3V / 5.0V selectable `VREF_OUT`, SUMP protocol (PulseView / sigrok compatible), and VT100 interactive Bus Pirate CLI.
- **1.5 kV Galvanic Isolation:** ADuM3165 (480 Mbps USB) + ISO1640 (HUSB238 PD I2C) + 30W isolated DC-DC brick.
- **Built-In Self-Test (BIST) & Self-Calibration:** 2.500V reference, 10.00 kΩ reference resistor, internal loopback mux, and CRC-32 calibration storage.
- **QEMU Dual Cortex-M33 Simulator:** Run real ARM Cortex-M33 Zephyr + Pigweed firmware in QEMU (`mps2-an521`) with a simulated analog/digital circuit plant before hardware arrives.
- **Rust Desktop Workbench with Live Control RPC (`nb-app`):** Native GPU-accelerated `egui` app (Scope, Live FFT, Bode Plotter, AWG, PSU/DMM, Bus Pirate, BIST, QEMU Virtual Bench) with an embedded **JSON-RPC 2.0 + SSE Control Server (`:8090`)**, live Teaching Banners & plot markers, `nb app` CLI client, and `nb-agent --app-rpc --mcp` AI co-pilot mode — eliminating USB bus contention so humans and AI tutors share one live instrument.

## Quick Start (Docker Only — Zero Local Tooling)

Only `git`, `make`, and `docker` are needed on your machine:

```bash
# Full one-command setup, build, unit tests, and 9-stage live QEMU E2E verification
make setup

# Terminal 1: Launch QEMU Cortex-M33 simulator
make sim-up

# Terminal 2: Launch the desktop GUI workbench (with Live Control RPC on :8090)
make app

# Terminal 3: Run the guided Python RC Low-Pass Filter & Safety Lab live inside nb-app,
# or control it via CLI (`make nb ARGS='app state'`) or MCP (`make mcp-app`):
make teach-demo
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
| `host/rust/` | Rust workspace (`nearlybench-proto`, `nearlybench-core`, `nearlybench-sim`, `nearlybench-cli`, `nearlybench-agent`) |
| `docker/` | Reproducible Docker build & simulation environment |
| `hardware/` | BOM, MCX N947 pinout matrix, KiCad workspace & PCB layout rules |
| `scripts/` | Docker runner helper and automated 7-stage E2E verification suite |
| `docs/` | Recreation, architecture, developer, and hardware specifications |

## Licensing

- **Software & Firmware:** [Apache-2.0](LICENSE-APACHE)
- **Hardware Designs & BOM:** [CERN-OHL-P v2](LICENSE-HARDWARE)
