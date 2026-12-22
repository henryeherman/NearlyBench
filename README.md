# NearlyBench

An open-source, student-proof, at-cost (~$38.50 BOM) USB test and measurement instrument for undergraduate circuits education — built around the **NXP MCX N947** (dual ARM Cortex-M33), **Zephyr RTOS**, **Google Pigweed (`pw_rpc` / `pw_hdlc`)**, and a **Rust host SDK & AI-agent API**.

## Features

- **2-Channel Oscilloscope (CH1, CH2):** 1 MΩ || 15 pF, ±15V continuous fault tolerance, 40 MSPS dual-channel AD9288 (burst + continuous streaming).
- **2-Channel Arbitrary Waveform Generator (AWG1, AWG2):** 50 Ω output, ±5V Hi-Z, short-circuit safe.
- **Triple Programmable Power Supply:**
  - `V+`: 0V to +10V @ 300 mA (linear, foldback protected)
  - `V-`: 0V to -10V @ 300 mA (linear, foldback protected)
  - `V_PWR`: 0.8V to 18V @ up to 2.5A (dynamically power-budgeted to negotiated USB-C PD + 30W isolated DC-DC brick)
- **Student-Proof DMM (V / Ω / Diode):** ±30V tolerant even in Ω mode via PTC + blocking diode.
- **8-Channel Logic Analyzer & Bus Pirate (DIO 0–7):** 1.8V / 3.3V / 5.0V selectable `VREF_OUT`, SUMP protocol (PulseView / sigrok compatible), and VT100 interactive Bus Pirate CLI.
- **1.5 kV Galvanic Isolation:** ADuM3165 (480 Mbps USB) + ISO1640 (HUSB238 PD I2C) + 30W isolated DC-DC brick.
- **Built-In Self-Test (BIST) & Self-Calibration:** 2.500V reference, 10.00 kΩ reference resistor, internal loopback mux, and NVS flash calibration storage.
- **QEMU Dual Cortex-M33 Simulator:** Run real ARM Cortex-M33 Zephyr + Pigweed firmware in QEMU with a simulated analog/digital circuit plant before hardware arrives.
- **Rust Host SDK, CLI & AI Agent API:** Scriptable CLI, WebSocket/PTY simulator bridge, HTTP JSON API, and Model Context Protocol (MCP) server for AI-assisted lab experiments.

## Quick Start (Docker)

All firmware, QEMU simulator, and Rust host builds run inside a reproducible Docker image:

```bash
# 1. Build the Docker toolchain image (Zephyr SDK, QEMU, Rust, protoc)
make docker-build

# 2. Fetch Zephyr + Pigweed west workspace (cached in Docker volume / local dir)
make west-init

# 3. Build Cortex-M33 QEMU firmware + compile-check FRDM-MCXN947 + build Rust workspace
make all

# 4. Run end-to-end automated verification against live QEMU firmware
make verify-e2e

# 5. Launch interactive QEMU simulator + Rust bridge (RPC, SUMP, Bus Pirate, AI Agent HTTP/MCP)
make sim-up
```

## Repository Structure

| Path | Description |
| --- | --- |
| `proto/` | Protobuf service schemas (`lab_instrument.proto`, `sim_bench.proto`) + Nanopb `.options` |
| `firmware/` | Zephyr RTOS + Pigweed (`pw_rpc`, `pw_hdlc`) firmware, HAL (`sim` & `mcxn947`), SUMP, Bus Pirate |
| `host/rust/` | Rust workspace (`nearlybench-proto`, `nearlybench-core`, `nearlybench-sim`, `nearlybench-cli`, `nearlybench-agent`) |
| `docker/` | Reproducible Docker build & simulation environment |
| `hardware/` | BOM, MCX N947 pinout matrix, KiCad workspace & PCB layout rules |
| `docs/` | Concept spec, architecture, and bring-up documentation |

## Licensing

- **Software & Firmware:** [Apache-2.0](LICENSE-APACHE)
- **Hardware Designs & BOM:** [CERN-OHL-P v2](LICENSE-HARDWARE)
