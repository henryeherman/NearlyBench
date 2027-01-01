# NearlyBench

An open-source, student-proof, at-cost (**~$25–$32 target BOM @ Qty 25**) USB 3.0 + Ethernet test and measurement instrument for undergraduate circuits education — **Plan of Record (POR):** **WCH CH32H417QEU6** (dual RISC-V V5F @ 480 MHz + V3F @ 120 MHz, on-chip 5 Gbps USB 3.0 SuperSpeed, 1.5 kV isolated 10/100M Ethernet, USB-C PD, dual 12-bit DAC/ADC, and 20 MSPS HSADC), running **Zephyr 4.5.99 RTOS**, **Google Pigweed (`pw_rpc` / `pw_hdlc`)**, and a **Rust host SDK / Desktop App / WebGL2+WebUSB UI / AI-agent API**. *(The earlier **NXP MCX N947** 1.5 kV USB-isolated architecture is preserved as an Alternative Design.)*

## Features

- **2-Channel Oscilloscope (CH1, CH2) with Full Trigger Engine & Math Mode:** 1 MΩ || 15 pF, ±15V continuous fault tolerance, Rev1 POR locked to internal dual 12-bit synchronized `ADC1`/`ADC2` + `20 MSPS` `HSADC0` (external dual `AD9288`/UHSIF >10 MSPS/ch simultaneous ADC deferred to Rev2/Pro), internal AWG→Scope loopback vs. external probe input, hardware/firmware **Auto / Normal / Single** + **Rising / Falling / Either** triggers with Schmitt hysteresis/25% pre-trigger/holdoff, plus 10-operation **Math Mode**, Math FFT, and single/rolling waveform statistics.
- **2-Channel Arbitrary Waveform Generator (AWG1, AWG2):** 50 Ω output, ±5V Hi-Z, short-circuit safe (dual 12-bit DMA DAC1/2 on CH32H417, 250 kHz Sallen-Key LPF, Sine/Square/Triangle/Ramp/Arbitrary/Morse).
- **Triple Programmable Power Supply:**
  - `V+`: 0V to +10V @ 300 mA (linear, 330 mA foldback protected)
  - `V-`: 0V to -10V @ 300 mA (linear, 330 mA foldback protected)
  - `V_PWR`: 0.8V to 18V @ up to 2.5A (**up to 45W** direct from on-chip CH32H417 USB-C PD; dynamically capped to PD contract, with automatic `POWER_MODE_USB_5V_REDUCED` on 5V-only laptops)
- **Student-Proof DMM (V / Ω / Diode):** ±30V tolerant even in Ω mode via 220 Ω PTC + blocking diode + BAT54S negative clamp.
- **8-Channel Logic Analyzer, Bus Pirate & CMSIS-DAP v2 Debug Probe (DIO 0–7):** 1.8V / 3.3V / 5.0V selectable `VREF_OUT` via `SN74LVC4T245` with `OE#` + switchable `4.7 kΩ` / `100 kΩ` B-side pull-up/pull-down resistors (for Bus Pirate I2C/1-Wire pull-ups AND zero-wire EOL pin-short/solder-bridge BIST), SUMP protocol (PulseView / sigrok), VT100 Bus Pirate CLI, and software-selectable CMSIS-DAP v2 SWD programmer/debugger.
- **Dual-Transport Connectivity & Optional 1.5 kV Floating Isolation:** **5 Gbps USB 3.0 SuperSpeed** (`USBSS`) for high-rate continuous streaming + integrated **10/100M Ethernet (`HR911105A` 1.5 kVrms MagJack)** with zero-config **IPv6 Link-Local (`fe80::`) + IPv4 + mDNS** (pair with an isolated USB-C wall-wart PD adapter for full floating measurements without a $15 isolated DC-DC brick or $4.50 USB isolator IC).
- **Built-In Self-Test (BIST) & Self-Calibration:** 2.500V reference, 10.00 kΩ reference resistor, zero-wire internal loopback, CRC-32 calibration storage, GPIO programmable pull-up/pull-down short/bridge tests, and an interactive **Prusa-style `Self-Test & Cal` GUI tab** with AI-driven step explanations.
- **Live Silicon + Dual-Architecture QEMU Simulators:** Running live today on **MuseLab `nanoCH32H417`** (`WCH CH32H417QEU6`, `make fw-ch32h417` / `make flash-ch32h417` / `make verify-ch32h417-eth` / `make verify-ch32h417-hw`), plus ARM Cortex-M33 QEMU (`make sim-up`), Option A Virtual Bus Plant (`make verify-virtbus`), RISC-V 32 QEMU (`make sim-up-riscv`), and preserved **NXP FRDM-MCXN947** Alternative Design (`make fw-frdm`).
- **Firmware OTA (`FirmwareService`) & Universal 5V-USB Mode:** Zero-extra-endpoint MCUboot A/B updates over existing `IF0` WebUSB Bulk (`nb fw`), 8 MB `W25Q64` QSPI USB Mass Storage drag-and-drop staging, and automatic `POWER_MODE_USB_5V_REDUCED` graceful degradation on 5V-only laptops.
- **Rust Desktop Workbench with Live Control RPC (`nb-app`) & Multi-Transport (`nusb` / IPv6 / Serial):** Native GPU-accelerated `egui` app with 8 tabs (Oscilloscope + Live FFT + Internal Loopback/External toggle, Bode Plotter, Dual AWG, Triple PSU + DMM, Prusa-style interactive **`Self-Test & Cal`** with educational walkthroughs & live ETH PHY status, Bus Pirate/FW, CMSIS-DAP Probe, QEMU Virtual Bench), supporting QEMU TCP (`127.0.0.1:4441`), **zero-config IPv6 Link-Local (`--rpc auto` / `Auto IPv6` button)**, direct High-Speed USB Bulk (`--rpc usb`), and `serial://`. Includes an embedded CORS-enabled **JSON-RPC 2.0 + SSE Control Server (`:8090`)**, AI-driven Self-Test/Self-Cal step explanations (`app.list_self_test_steps`, `app.inspect_self_test_step`), live Teaching Banners & plot markers, `nb app` CLI client, and `nb-agent --app-rpc --mcp` AI co-pilot mode.
- **Zero-Install WebGL2 + WebUSB Browser UI (`host/web/`):** Hardware-accelerated WebGL2 oscilloscope, live FFT spectrum, Guided IR Morse Decoder, AWG/PSU/DMM/BIST/CMSIS-DAP/FW controls, and dual transport (Live `nb-app` Control RPC over HTTP/SSE or direct Chromium WebUSB Bulk speaking wire-identical Pigweed `pw_hdlc` / `pw_rpc`).
- **Automated Testing, SPICE Verification, Coverage & HIL/EOL CI (`make test`):** Runs every firmware, analog SPICE, Rust, Web, ARM QEMU, RISC-V QEMU, HIL, streaming/mux, and EOL acceptance test in one reproducible Docker command.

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

See [docs/GETTING_STARTED.md](docs/GETTING_STARTED.md) for the complete step-by-step recreation guide, and [docs/MAKE_TARGETS.md](docs/MAKE_TARGETS.md) for the full reference of all **51 Make targets** and override variables (or run `make help`).

## Test Suites, Scripts & Make Targets

Run the entire verification matrix with **`make all && make test`** (all targets execute reproducibly inside Docker):

| Make Target | Underlying Script / Command | What It Verifies |
| --- | --- | --- |
| **`make test`** | All suites below in sequence | Full CI gate (firmware, SPICE, Rust, Web, ARM QEMU, RISC-V QEMU, HIL, streaming, EOL) |
| **`make fw-test`** | `west build -b native_sim/native/64 tests` | 11 Zephyr `ztest` C++ unit tests under **ASan + UBSan** (drivers, NVS CRC, 5V mode, OTA/MSC, DAP, BIST, Bus Pirate) |
| **`make spice-test`** | [hardware/sim/test_analog_circuits.py](hardware/sim/test_analog_circuits.py) | 5 `PySpice` + `ngspice 42` analog simulations (Scope AFE Bode/clamps, AWG LPF/50 Ω, DMM ±30V, PSU foldback/100 µF) |
| **`make spice-plots`** | [hardware/sim/generate_plots.py](hardware/sim/generate_plots.py) | Regenerates high-res PNG simulation plots & `sim_summary.json` in [hardware/sim/plots/](hardware/sim/plots/) |
| **`make rust-lint`** | `cargo clippy --workspace --all-targets -- -D warnings` | Zero-warning Rust static analysis across all 6 crates |
| **`make rust-test`** | `cargo test` | Rust HDLC, Pigweed wire-vector, DSP/FFT/Bode, and `nb-app` Control RPC router unit tests |
| **`make web-test`** | `npm test` (`vitest run`) | 11 TypeScript unit tests (HDLC, FFT, Morse decoder, WebUSB & AppRPC transports) |
| **`make verify-e2e`** | [scripts/verify-e2e.sh](scripts/verify-e2e.sh) | 9-stage **ARM Cortex-M33 QEMU** E2E (RPC, RC physics, faults, SUMP, Bus Pirate, AI HTTP/MCP, Bode, teaching lab) |
| **`make verify-virtbus`** | [scripts/verify-virtbus.sh](scripts/verify-virtbus.sh) | 5-stage **Option A Virtual Bus Bridge** E2E: real C++ production drivers (`Husb238Pd`, `Ina219Monitor`, `Mcp4251Digipot`, ADC, DAC) in QEMU → UART4 → Rust **`nearlybench-plantsim`** (closed-loop SPI→I2C physics, short-circuit OC trip, 5V-USB lockout, I2C NACK fault injection) |
| **`make verify-riscv`** | [scripts/verify-riscv-qemu.sh](scripts/verify-riscv-qemu.sh) | 5-stage **RISC-V 32 QEMU (`qemu_riscv32`)** E2E (RPC, BIST, RC physics, 5V mode, FirmwareService OTA/MSC, DAP) |
| **`make test-integration`** | [scripts/run-integration.sh](scripts/run-integration.sh) | 11 Python HIL tests ([tests/integration/test_instrument_hil.py](tests/integration/test_instrument_hil.py)), 2 live Rust streaming/mux concurrency tests, and EOL acceptance ([tests/eol_acceptance.py](tests/eol_acceptance.py)) |
| **`make coverage`** | `lcov` + `vitest --coverage` | Firmware C++ (`gcov`/`lcov`) and Web TypeScript (V8) coverage reports |

### Firmware Build & Hardware Bring-Up Targets

| Make Target | Board / Artifact | Usage |
| --- | --- | --- |
| **`make fw-qemu`** | ARM `mps2/an521/cpu0` → `firmware/build-qemu/zephyr/zephyr.elf` | Run with `make sim-up` |
| **`make fw-qemu-virtbus`** | ARM `mps2/an521/cpu0` (real I2C/SPI/ADC/DAC drivers) → `firmware/build-qemu-virtbus/zephyr/zephyr.elf` | Run with `make sim-up-virtbus` (`nb-sim --virtbus`, `/api/v1/plant/*`) |
| **`make fw-qemu-riscv`** | RISC-V `qemu_riscv32` → `firmware/build-qemu-riscv/zephyr/zephyr.elf` | Run with `make sim-up-riscv` |
| **`make fw-frdm`** | NXP `frdm_mcxn947/mcxn947/cpu0` (`MCXN947` USB-HS + CMSIS-DAP) | Verify MCX N947 hardware build |
| **`make fw-ch32h417`** | MuseLab `nanoch32h417` (`V3F` + `V5F` merged `firmware/build-ch32h417/nanoch32h417_dual.bin`) | Dual-core WCH CH32H417QEU6 (480 MHz) build |
| **`make probe-ch32h417`** | Docker `wlink status` (`1a86:8010`) | Probe connected `nanoCH32H417` chip ID, UID & flash status |
| **`make flash-ch32h417`** | [scripts/flash-ch32h417.sh](scripts/flash-ch32h417.sh) | Flash `nanoch32h417_dual.bin` via Docker `wlink` (`--build` to rebuild first; `USE_OPENOCD=1` fallback) |
| **`make reset-ch32h417`** | Docker `wlink reset` | Hardware reset connected `nanoCH32H417` |
| **`make nb-ch32h417 ARGS='info'`** | [scripts/nb-ch32h417.sh](scripts/nb-ch32h417.sh) | Run any `nb` CLI command over auto-detected WCH-LinkE serial port (`info`, `ping`, `bist`, `scope`, `fw info`, `awg`, `dmm`, `psu`, `cal`, `dap`) |
| **`make app-ch32h417`** | `nb-app --rpc serial://...` | Launch desktop GUI connected directly to physical `nanoCH32H417` over serial |
| **`make nb-ipv6 ARGS='info'`** | `nb --rpc auto ...` | Zero-config IPv6 Link-Local auto-discovery (`fe80::...` + mDNS) CLI over 10/100M Ethernet |
| **`make app-ipv6`** | `nb-app --rpc auto` | Launch desktop GUI over zero-config IPv6 Link-Local Ethernet (no static IPv4 or DHCP required) |
| **`make verify-ch32h417-hw`** | [scripts/verify-ch32h417-hw.sh](scripts/verify-ch32h417-hw.sh) | 6-stage real-silicon serial HIL acceptance test on connected `nanoCH32H417` (480 MHz/120 MHz, 8-check BIST, Self-Cal, multi-waveform FFT harmonics, 20 MSPS HSADC, DMM/PSU/DAP) |
| **`make verify-ch32h417-eth`** | [scripts/verify-ch32h417-eth.sh](scripts/verify-ch32h417-eth.sh) | 6-stage dual-stack IPv6 Link-Local (`--rpc auto`) + IPv4 100M Ethernet HIL suite on `nanoCH32H417` (`J11` `HR911105A`) |

## Documentation

| Document | Contents |
| --- | --- |
| [docs/GETTING_STARTED.md](docs/GETTING_STARTED.md) | Zero-to-running Docker recreation, CLI examples, `nanoCH32H417` HW bring-up, PulseView/Bus Pirate, HTTP & MCP AI API |
| [docs/MAKE_TARGETS.md](docs/MAKE_TARGETS.md) | Complete reference of all 51 Make targets, configurable variables (`ARGS`, `SERIAL_DEV`, `BOARD_IP`, ports), and common one-liners |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | HAL boundary, QEMU multi-UART mapping, virtual circuit plant, and Pigweed wire compatibility |
| [docs/HARDWARE_DIAGRAMS.md](docs/HARDWARE_DIAGRAMS.md) | Visual Mermaid & high-DPI block diagrams for software stack, live `nanoCH32H417` hardware/power map, Rev1 PCB architecture, trigger pipeline, SI-01 watchlist, and bring-up roadmap |
| [docs/PINOUT_CH32H417.md](docs/PINOUT_CH32H417.md) | **POR Pinout & `UHSIF` Audit:** WCH `CH32H417QEU6` QFN-128 87-signal zero-conflict pinmap + 50-mil (`1.27 mm`) `J_EXT_ADC` DNP 28-pin external ADC header |
| [docs/SCHEMATIC_CHECKLIST_CH32H417.md](docs/SCHEMATIC_CHECKLIST_CH32H417.md) | **Rev1 KiCad Schematic Capture & Pre-Layout Checklist** (`CH32H417QEU6` POR: USBSS 90 Ω, J3 PD, J11 ETH, LM74700-Q1 ideal diode, post-buffer AFE, SN74LVC4T245 DIO, 50-mil `J_EXT_ADC`, BIST loads/step/temp, SWD & thermals) |
| [docs/SELF_TEST_AND_CALIBRATION.md](docs/SELF_TEST_AND_CALIBRATION.md) | **Self-Test (BIST) & Self-Calibration Guide:** 17-item coverage matrix, 3-decade DMM cal, RC-guarded dummy loads, `PA8` fast-edge step BIST, `TMP102`/`VBUS` diagnostics, & \$0-BOM test ideas |
| [docs/SELF_HOSTING_PROGRAMMER.md](docs/SELF_HOSTING_PROGRAMMER.md) | **Self-Hosting Programmer (`NB-Programs-NB`):** Design plan for one NearlyBench to safely power (`V_PWR` current-limited), flash (`BOOT0+USART1` ISP / WCH RV-SWD), and EOL-test other units via unpopulated (DNP) `2×4` `J_PROG` |
| [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md) | Protobuf codegen flow, adding RPCs/DUTs, and FRDM-MCXN947 hardware bring-up plan |
| [docs/CONCEPT_SPEC.md](docs/CONCEPT_SPEC.md) | Full hardware, protection, power, pinout, BOM, and BIST engineering specification |
| [docs/PINOUT_MCXN947.md](docs/PINOUT_MCXN947.md) | **Alternative Design (Legacy):** NXP MCX N947VNL HLQFP-100 62-pin audit (preserved for optional 1.5 kV USB-isolated variant) |
| [hardware/README.md](hardware/README.md) | PCB layout guardrails, [CH32H417 POR Qty 25 BOM (~\$30.30)](hardware/bom/bom_qty25.csv), and [Archived Legacy MCX N947 BOM](hardware/bom/bom_mcxn947_legacy.csv) |

## Repository Structure

| Path | Description |
| --- | --- |
| `proto/` | Protobuf service schemas (`lab_instrument.proto`, `sim_bench.proto`) + Nanopb `.options` |
| `firmware/` | Zephyr 4.5.99 + Pigweed (`pw_rpc`, `pw_hdlc`) firmware, HAL (`sim`, `virtbus`, `mcxn947`, `ch32h417`), SUMP, Bus Pirate |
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
