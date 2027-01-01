# NearlyBench Make Targets Reference

Complete reference for all **51 targets** and configurable variables in [`Makefile`](../Makefile). Every build, simulator, SPICE verification, Rust/Web test, and WCH-LinkE hardware flash command runs reproducibly inside Docker via [`scripts/docker-run.sh`](../scripts/docker-run.sh).

Run `make help` anytime for the quick CLI summary.

---

## 1. Bootstrap & Workspace Lifecycle

| Target | Dependencies / Script | Description |
| --- | --- | --- |
| `make help` | — | Prints the categorized summary of all Make targets and override variables. |
| `make setup` | `docker-build west-init all test` | Full one-command bootstrap from a fresh clone (builds container, fetches Zephyr/Pigweed, builds all targets, runs full CI suite). |
| `make docker-build` | [`docker/Dockerfile`](../docker/Dockerfile) | Builds `nearlybench-dev:latest` (Zephyr SDK ARM + RISC-V, QEMU, Rust, `protoc`, `wlink`, PySpice + `ngspice`, Node.js) and initializes the `nearlybench-cargo-cache` Docker volume. |
| `make west-init` | `west init` + `west update` | Initializes and updates the pinned Zephyr 4.5.99 + Pigweed + `hal_wch` + `hal_nxp` west workspace under `firmware/`. |
| `make all` | `fw-qemu fw-qemu-virtbus fw-qemu-riscv fw-frdm fw-ch32h417 rust-build web-build` | Builds all firmware images, the Rust workspace, and the WebGL2/WebUSB browser bundle. |
| `make shell` | `docker-run.sh bash` | Opens an interactive shell inside the reproducible toolchain container at `/workspace`. |
| `make clean` | — | Removes `firmware/build-*`, `firmware/flash.bin`, `host/rust/target`, `host/web/dist`, `host/web/coverage`, and `build/`. |
| `make distclean` | `clean` | Runs `clean` and also removes downloaded west modules (`firmware/zephyr`, `firmware/modules`, `firmware/deps`), `host/web/node_modules`, and the Cargo cache Docker volume. |

---

## 2. Firmware Builds

| Target | Board / Architecture | Output Artifact | Description |
| --- | --- | --- | --- |
| `make fw-qemu` | `mps2/an521/cpu0` (ARM Cortex-M33) | `firmware/build-qemu/zephyr/zephyr.elf` | Simulator firmware using the built-in virtual circuit plant (`nb_hal_sim.cpp`). |
| `make fw-qemu-virtbus` | `mps2/an521/cpu0` (ARM Cortex-M33) | `firmware/build-qemu-virtbus/zephyr/zephyr.elf` | Option A virtual-bus firmware running **unmodified production C++ drivers** (`Husb238Pd`, `Ina219Monitor`, `Mcp4251Digipot`, ADC, DAC) bridged over QEMU `UART4` to Rust `nearlybench-plantsim`. |
| `make fw-qemu-riscv` | `qemu_riscv32` (RISC-V 32) | `firmware/build-qemu-riscv/zephyr/zephyr.elf` | RISC-V 32 QEMU firmware for architecture parity verification. |
| `make fw-frdm` | `frdm_mcxn947/mcxn947/cpu0` (ARM Cortex-M33) | `firmware/build-frdm/zephyr/zephyr.elf` | Cross-compiles full NXP MCX N947 hardware firmware (USB-HS WebUSB/CDC/CMSIS-DAP + I2C/SPI/ADC/DAC drivers). |
| `make fw-ch32h417` | `nanoch32h417/ch32h417/{v3f,v5f}` (Dual RISC-V) | `firmware/build-ch32h417/nanoch32h417_dual.bin` | Builds the V3F boot waker (`0x00000000`) and V5F application (`0x08010000`, 480 MHz, real `DAC1/2` + `ADC1/2` + `HSADC`) and merges them into one flashable binary. |
| `make fw-native` | `native_sim` (Host POSIX) | `firmware/build-native/zephyr/zephyr.exe` | Builds the application for Zephyr `native_sim`. |

---

## 3. Physical Hardware Bring-Up (MuseLab `nanoCH32H417`)

Requires one-time Linux udev permission for the on-board WCH-LinkE (`1a86:8010` / `1a86:8012`) and membership in the `dialout` group:

```bash
sudo tee /etc/udev/rules.d/99-wch-link.rules <<'EOF'
SUBSYSTEM=="usb", ATTR{idVendor}=="1a86", ATTR{idProduct}=="8010", MODE="0666"
SUBSYSTEM=="usb", ATTR{idVendor}=="1a86", ATTR{idProduct}=="8012", MODE="0666"
EOF
sudo udevadm control --reload-rules && sudo udevadm trigger
```

All serial targets automatically locate the WCH-LinkE port via [`scripts/find-ch32h417-port.sh`](../scripts/find-ch32h417-port.sh) (override anytime with `SERIAL_DEV=/dev/ttyACMx`).

| Target | Underlying Script / Tool | Description |
| --- | --- | --- |
| `make probe-ch32h417` | Docker `wlink status` | Probes connected `nanoCH32H417` over SWD (prints chip ID, UID, 960 KB flash size, protection status). |
| `make reset-ch32h417` | Docker `wlink reset` | Performs a hardware reset on the connected `nanoCH32H417`. |
| `make flash-ch32h417` | [`scripts/flash-ch32h417.sh`](../scripts/flash-ch32h417.sh) | Flashes `nanoch32h417_dual.bin` at `0x08000000` via Docker `wlink` and resets. Auto-builds if the `.bin` is missing (`./scripts/flash-ch32h417.sh --build` forces rebuild; `USE_OPENOCD=1` uses OpenOCD fallback). |
| `make nb-ch32h417 ARGS='...'` | [`scripts/nb-ch32h417.sh`](../scripts/nb-ch32h417.sh) | Runs any `nb` CLI command over the auto-detected WCH-LinkE serial port (`info`, `ping`, `bist`, `scope --fft`, `awg ...`, `dmm --mode volts_dc`, `psu`, `cal`, `fw info`, `dap status`). |
| `make app-ch32h417` | `nb-app --rpc serial://...` | Launches the desktop `egui` workbench GUI connected directly to physical `nanoCH32H417` hardware (with Live Control RPC on `http://127.0.0.1:8090`). |
| `make verify-ch32h417-hw` | [`scripts/verify-ch32h417-hw.sh`](../scripts/verify-ch32h417-hw.sh) | Runs the automated 6-stage real-silicon HIL acceptance test: SWD probe/reset, `info`/`ping`, 480 MHz/120 MHz clock + `VREFINT`, 11-check hardware BIST (including GPIO PU/PD, walking-bridge, and tri-state checks), live `200 kSPS` dual-channel waveform loopback + FFT harmonics + trigger modes + Math calculus/glitch checks + `20 MSPS` `HSADC` burst, and DMM/PSU/Cal/DAP checks. |
| `make nb-eth ARGS='...'` | `nb --rpc $(BOARD_IP):$(BOARD_RPC_PORT)` | Runs any `nb` CLI command over 100 Mbps Ethernet IPv4 (`192.168.7.2:4441` on `J11` `HR911105A`). |
| `make app-eth` | `nb-app --rpc $(BOARD_IP):$(BOARD_RPC_PORT)` | Launches the desktop `egui` workbench GUI connected over 100 Mbps Ethernet IPv4 (`192.168.7.2:4441`). |
| `make nb-ipv6 ARGS='...'` | `nb --rpc auto` | Zero-config IPv6 Link-Local (`[fe80::...%iface]:4441`) CLI auto-discovery — no static IPv4 or DHCP setup required. |
| `make app-ipv6` | `nb-app --rpc auto` | Launches the desktop `egui` workbench GUI using zero-config IPv6 Link-Local auto-discovery. |
| `make verify-ch32h417-eth` | [`scripts/verify-ch32h417-eth.sh`](../scripts/verify-ch32h417-eth.sh) | Runs the automated dual-stack IPv6 Link-Local (`--rpc auto`) + IPv4 100 Mbps Ethernet HIL test (11-check BIST, live Self-Cal, multi-waveform FFT harmonics, trigger modes, Math calculus checks, external probe mode, and 10-frame burst throughput). |
| `make verify-si-hsadc` | [`scripts/verify-si-hsadc.sh`](../scripts/verify-si-hsadc.sh) | Runs the **SI-01** `20 MSPS` `HSADC0` (`PC0`) signal-integrity stress test over Ethernet (`SI_BURSTS=30`, `SI_STRICT=1` to gate Rev1 / low-Z bench tests) using Scope Math `deriv_ch1` glitch detection and `lpf_ch1` noise-floor comparison. |

---

## 4. Host Builds (Rust & WebGL2/WebUSB UI)

| Target | Command | Description |
| --- | --- | --- |
| `make rust-build` | `cargo build` | Builds all Rust crates (`nearlybench-proto`, `nearlybench-core`, `nearlybench-plantsim`, `nearlybench-sim`, `nearlybench-cli` (`nb`), `nearlybench-agent` (`nb-agent`), `nearlybench-app` (`nb-app`)). |
| `make web-install` | `npm install` | Installs `host/web` TypeScript/Vite/Vitest dependencies. |
| `make web-build` | `npm run build` | Type-checks and bundles the `host/web` WebGL2 + WebUSB browser instrument into `host/web/dist/`. |
| `make web-dev` | `npm run dev` | Serves the live Vite dev server on `http://127.0.0.1:5173` (override port via `WEB_PORT`). |

---

## 5. Interactive Simulators, Desktop GUI, CLI & AI MCP

| Target | Ports / Endpoint | Description |
| --- | --- | --- |
| `make sim-up` | `:4440..4443`, HTTP `:8080` | Launches ARM QEMU (`fw-qemu`) + multi-client `pw_rpc` mux (`:4441`), SUMP (`:4442`), Bus Pirate (`:4443`), and AI HTTP API (`:8080`). |
| `make sim-up-virtbus` | `:4440..4444`, HTTP `:8080` | Launches ARM QEMU (`fw-qemu-virtbus`) bridged to Rust `nearlybench-plantsim` on `UART4` (`:4444`) with `/api/v1/plant/*` fault/physics endpoints. |
| `make sim-up-riscv` | `:4440..4443`, HTTP `:8080` | Launches RISC-V 32 QEMU (`fw-qemu-riscv`) with the same RPC mux & AI HTTP API. |
| `make app` | Connects `:4441`, serves `:8090` | Launches the GPU-accelerated Rust `nb-app` desktop GUI against the running simulator with Live Control RPC (`POST /rpc`, `GET /api/v1/state`, SSE `/api/v1/events`). |
| `make teach-demo` | Targets `:8090` | Runs the 4-step guided Python RC low-pass filter & foldback safety lab (`examples/teach_rc_filter.py`) against a live `nb-app` window. |
| `make nb ARGS='...'` | `:4441` / `:8090` | Runs the `nb` CLI against the simulator (or `ARGS='app ...'` to control live `nb-app`). |
| `make mcp-app` | Targets `:8090` | Runs the MCP JSON-RPC stdio AI-agent server co-piloting live `nb-app` (eliminates USB bus contention). |
| `make mcp` | Targets `:4441` | Runs the MCP JSON-RPC stdio AI-agent server directly against `nb-sim` (`:4441`). |

---

## 6. Verification, SPICE, Coverage & EOL Acceptance

| Target | Underlying Script / Runner | Description |
| --- | --- | --- |
| `make test` | All CI suites below | Master CI gate: runs `fw-test`, `spice-test`, `rust-lint`, `rust-test`, `web-test`, `verify-e2e`, `verify-virtbus`, `verify-riscv`, and `test-integration` in sequence. |
| `make fw-test` | `west build -b native_sim/native/64 tests` | Runs 11 Zephyr `ztest` C++ unit tests under **ASan + UBSan** (drivers, NVS CRC, 5V reduced-power mode, FirmwareService OTA/MSC, CMSIS-DAP, BIST, Bus Pirate). |
| `make spice-test` | [`hardware/sim/test_analog_circuits.py`](../hardware/sim/test_analog_circuits.py) | Runs 5 `PySpice` + `ngspice 42` analog circuit verification tests (Scope AFE Bode & ±15V/±30V clamps, AWG LPF & 50 Ω short, DMM ±30V PTC survival, PSU 300 mA foldback & 100 µF stability). |
| `make spice-plots` | [`hardware/sim/generate_plots.py`](../hardware/sim/generate_plots.py) | Regenerates the 4 PNG simulation plots and `sim_summary.json` in `hardware/sim/plots/`. |
| `make rust-lint` | `cargo clippy --workspace --all-targets -- -D warnings` | Enforces zero-warning Clippy static analysis across all Rust crates and tests. |
| `make rust-test` | `cargo test` | Runs Rust unit tests (HDLC, Pigweed hashes, DSP/FFT/Bode, `nearlybench-plantsim`, `nb-app` Control RPC router, MCP schemas) plus live QEMU mux/streaming tests. |
| `make web-test` | `npm test` (`vitest run`) | Runs 11 TypeScript unit tests (HDLC, FFT, Morse decoder, WebUSB & AppRPC transports). |
| `make web-coverage` | `npm run coverage` | Generates the `host/web` V8 coverage report. |
| `make verify-e2e` | [`scripts/verify-e2e.sh`](../scripts/verify-e2e.sh) | 9-stage ARM Cortex-M33 QEMU end-to-end suite (RPC, RC physics, faults, SUMP, Bus Pirate, AI HTTP/MCP, Bode sweep, teaching lab). |
| `make verify-virtbus` | [`scripts/verify-virtbus.sh`](../scripts/verify-virtbus.sh) | 5-stage Option A Virtual Bus Bridge E2E (real C++ I2C/SPI/ADC/DAC drivers in QEMU → Rust `nearlybench-plantsim`: closed-loop SPI→I2C physics, V+ dead-short OC trip, 5V-USB lockout, I2C NACK fail-safe, DMM/AWG). |
| `make verify-riscv` | [`scripts/verify-riscv-qemu.sh`](../scripts/verify-riscv-qemu.sh) | 5-stage RISC-V 32 QEMU (`qemu_riscv32`) E2E verification. |
| `make test-integration` | [`scripts/run-integration.sh`](../scripts/run-integration.sh) | Boots QEMU and runs 11 Python HIL tests (`tests/integration/test_instrument_hil.py`), live Rust streaming/mux concurrency tests, and Qty-25 EOL acceptance (`tests/eol_acceptance.py`). |
| `make coverage` | `web-coverage` + `lcov` | Generates both Web (V8) and Firmware C++ (`gcov`/`lcov`) coverage reports (`firmware/build-ztest-cov/firmware.lcov`). |
| `make eol-check` | [`tests/eol_acceptance.py`](../tests/eol_acceptance.py) | Runs the Qty-25 manufacturing End-Of-Line acceptance check against a running `nb-app` instance (`:8090`) and writes the JSON/CSV test certificate to `build/`. |

---

## 7. Configurable Variables & Quick Examples

Pass any variable inline on the `make` command line:

| Variable | Default | Used By |
| --- | --- | --- |
| `ARGS` | `--help` | `make nb`, `make nb-ch32h417` |
| `SERIAL_DEV` | *(auto-detected via `1a86:8010`)* | `make nb-ch32h417`, `make app-ch32h417`, `make verify-ch32h417-hw` |
| `SERIAL_BAUD` | `115200` | `make nb-ch32h417`, `make app-ch32h417`, `make verify-ch32h417-hw` |
| `BOARD_IP` | `192.168.7.2` | `make nb-eth`, `make app-eth`, `make verify-ch32h417-eth` |
| `BOARD_RPC_PORT` | `4441` | `make nb-eth`, `make app-eth`, `make verify-ch32h417-eth` |
| `BASE_PORT` | `4440` | `make sim-up*`, `make app`, `make mcp` |
| `HTTP_PORT` | `8080` | `make sim-up*` |
| `APP_RPC_PORT` | `8090` | `make app`, `make app-ch32h417`, `make teach-demo`, `make mcp-app`, `make nb`, `make eol-check` |
| `WEB_PORT` | `5173` | `make web-dev` |
| `IMAGE` | `nearlybench-dev:latest` | `make docker-build` |

### Common One-Liners

```bash
# Build, flash, and verify physical nanoCH32H417 hardware end-to-end:
make fw-ch32h417 && make flash-ch32h417 && make verify-ch32h417-hw

# Drive a 2.5 kHz 2.4 Vpp sine on DAC1 (PA4) and capture real ADC1/ADC2 FFT on physical hardware:
make nb-ch32h417 ARGS='awg --ch 0 --wave sine --freq 2500 --vpp 2.4'
make nb-ch32h417 ARGS='scope --rate 200000 --samples 512 --fft'

# Open live desktop oscilloscope GUI on physical nanoCH32H417:
make app-ch32h417

# Run the entire CI test matrix (no physical hardware needed):
make all && make test
```
