# Getting Started & Full Recreation Guide

This guide walks through recreating the entire **NearlyBench** build, ARM & RISC-V QEMU simulators, PySpice verification, physical **MuseLab `nanoCH32H417`** hardware bring-up, and Rust CLI / Desktop GUI / AI-Agent stack from a fresh clone on any Linux (or WSL2 / macOS) machine with Docker.

For a complete table of all **49 Make targets** and override variables, see [docs/MAKE_TARGETS.md](MAKE_TARGETS.md) (or run `make help`).

---

## 1. Prerequisites

Only three host tools are required — **no local Zephyr SDK, ARM cross-compiler, QEMU, Rust, or `protoc` installation is needed**:

- **Git**
- **GNU Make**
- **Docker** (daemon running; user in `docker` group or running with `sudo`)
- ~4–5 GB free disk space for the Docker image, Zephyr/Pigweed modules, and Cargo cache

Verify Docker works:

```bash
docker version
```

---

## 2. One-Command Recreation From a Fresh Clone

```bash
git clone https://github.com/henryeherman/NearlyBench.git
cd NearlyBench

# Builds the Docker image, fetches Zephyr 4.5.99 + Pigweed, builds ARM/RISC-V QEMU,
# FRDM-MCXN947 & nanoCH32H417 firmware, builds & unit-tests the Rust & Web workspaces,
# and runs all automated E2E, SPICE, Virtual Bus, RISC-V, Integration/HIL & EOL suites:
make setup
```

Or run each stage individually:

```bash
# 1. Build reproducible toolchain container (~2-3 min first time; cached afterwards)
make docker-build

# 2. Fetch Zephyr 4.5.99 + narrow HAL/Nanopb modules + Pigweed (~2-3 min first time)
make west-init

# 3. Build all firmware targets (ARM/RISC-V QEMU, virtbus, FRDM-MCXN947, nanoCH32H417), Rust & WebGL UI
make all

# 4. Run ALL test suites (Firmware ztest ASan+UBSan, PySpice+ngspice, Clippy, Rust unit, Web unit,
#    9-stage ARM QEMU E2E, 5-stage Option A virtbus, 5-stage RISC-V QEMU, Integration/HIL + EOL)
make test

# 5. Generate code coverage reports (Web V8 + Firmware native_sim gcov/lcov)
make coverage
```

### Expected Verification Output

`make verify-e2e` boots the real ARM Cortex-M33 Zephyr + Pigweed ELF inside QEMU (`mps2-an521`) and verifies:

1. QEMU boot + Pigweed `pw_rpc` over `pw_hdlc` + AI-Agent HTTP API health check.
2. `SystemService` (`GetDeviceInfo`, `Ping`) and `CalibrationService` (all 8 Section 9 BIST checks + CRC-32 self-calibration).
3. Virtual RC low-pass filter physics ($R = 1\text{ k}\Omega, C = 100\text{ nF}, f_c \approx 1.59\text{ kHz}$): CH2 attenuation at 500 Hz (~3.79 Vpp) vs 5 kHz (~1.19 Vpp).
4. Programmable PSU rails (`V+`, `V-`, `V_PWR`), short-circuit foldback breaker trip, ±30V DMM PTC polyfuse trip, BIST failure detection, and soft-toggle recovery.
5. SUMP logic analyzer on QEMU UART2 (`:4442`): responds `"1ALS"`, metadata, and 8-channel capture samples.
6. Bus Pirate CLI via both `BusPirateService` RPC and raw VT100 TCP on QEMU UART3 (`:4443`).
7. AI-Agent HTTP JSON API (`:8080`) and MCP JSON-RPC stdio server (`nb-agent --mcp`).

---

## 3. Running the Interactive QEMU Simulator

### Terminal 1 — Start QEMU + Multi-Client Bridge + HTTP API

```bash
make sim-up
```

This starts `qemu-system-arm -M mps2-an521 -cpu cortex-m33` and exposes:

| Port | Interface | Protocol / Purpose |
| --- | --- | --- |
| `4440` | QEMU `UART0` | Zephyr console / boot logs |
| `4441` | `nb-sim` Mux → `UART1` | Multi-client Pigweed `pw_rpc` over `pw_hdlc` |
| `4442` | QEMU `UART2` | SUMP / OpenBench Logic Sniffer (PulseView / sigrok) |
| `4443` | QEMU `UART3` | Bus Pirate interactive VT100 CLI |
| `8080` | `nb-sim` HTTP | AI-Agent REST/JSON API (`/api/v1/tools`) |

### Terminal 2 — Launch the Desktop Workbench GUI (`nb-app`)

With `make sim-up` running in Terminal 1, launch the GPU-accelerated Rust `egui` workbench (Oscilloscope + Live FFT, Bode Plotter, Dual AWG, Triple PSU + Foldback Breakers, DMM, Bus Pirate CLI, BIST/Self-Cal, and QEMU Virtual Bench).

`nb-app` owns the single device/USB connection (eliminating USB bus contention when a human and AI agent collaborate on the same bench) and exposes a **Live Control RPC Server** on `http://127.0.0.1:8090`:

- `POST /rpc` — JSON-RPC 2.0 (`app.get_state`, `app.set_tab`, `app.set_awg`, `app.set_psu`, `app.run_bode_sweep`, `app.set_teaching_banner`, etc.)
- `GET /api/v1/state` — Full live GUI & hardware state snapshot JSON
- `GET /api/v1/events` — Server-Sent Events (SSE) live state stream
- `GET /api/v1/methods` — Self-describing method catalog

```bash
# On Linux X11 desktop (run `xhost +local:` once if Docker needs X11 access):
make app

# Or run the native binary directly on Linux/macOS/Windows:
./host/rust/target/debug/nb-app --rpc 127.0.0.1:4441 --control-http 127.0.0.1:8090
```

### Terminal 3 — Script / Co-Pilot the Live GUI (`nb app`, Python Teaching Demo, or MCP)

Every command below updates the **live open `nb-app` window** in real time so a student can watch sliders move, tabs switch, waveforms update, and teaching banners + plot markers appear:

```bash
# Run the built-in 4-step guided undergraduate RC Low-Pass Filter & Foldback Protection lab:
make teach-demo

# Control the live GUI from the CLI:
make nb ARGS='app state'
make nb ARGS='app tab scope'
make nb ARGS='app teach --step "Step 1/3" --severity tip --title "Check Cutoff" --message "Notice CH2 drops to 70.7% at fc = 1.59 kHz" --marker-hz 1591.5 --marker-label "fc"'
make nb ARGS='app bode --start 100 --stop 20000 --steps 16 --vpp 4.0'
make nb ARGS='app rpc app.set_awg --params "{\"channel\":0,\"waveform\":\"sine\",\"frequency_hz\":1591.5,\"amplitude_vpp\":4.0}"'

# Or connect an AI Tutor / Agent via MCP routed THROUGH nb-app (zero USB contention!):
make mcp-app
```

### Terminal 3 (Alternative) — Zero-Install WebGL2 + WebUSB Browser Workbench

```bash
# Launch the Vite dev server on http://127.0.0.1:5173
make web-dev
```

Open `http://127.0.0.1:5173` in Chrome/Firefox/Edge:
- **Live App RPC mode (`http://127.0.0.1:8090`):** Connects immediately to `nb-app` over CORS-enabled JSON-RPC 2.0 + SSE (works with QEMU or shared USB), displaying the WebGL2 2-channel oscilloscope, live FFT spectrum, Guided IR Morse Decoder, Teaching Banners, AWG, Triple PSU/DMM, and Section 9 BIST.
- **Direct WebUSB mode (`VID 0x1209`, `PID 0x4E42`):** In Chrome/Edge over `localhost` or HTTPS, connects straight to physical MCX N947 hardware on Interface 0 Bulk endpoints (`EP 0x01`/`0x81`) using wire-identical Pigweed `pw_hdlc` + `pw_rpc`.

### Connecting to Physical MCX N947 Hardware via USB (`nusb`)

All Rust host tools accept `--rpc usb` (or `--rpc usb://SERIAL`) in place of `127.0.0.1:4441`:

```bash
./host/rust/target/debug/nb-app --rpc usb --control-http 127.0.0.1:8090
./host/rust/target/debug/nb --rpc usb info
./host/rust/target/debug/nb-agent --rpc usb --mcp

# Run the HIL integration suite & Qty-25 EOL acceptance against real silicon:
NB_HIL=1 NB_APP_URL=http://127.0.0.1:8090 python3 tests/integration/test_instrument_hil.py
make eol-check
```

### Terminal 2 (Alternative) — Control the Virtual Bench Directly via CLI (`nb`)

```bash
# Query device info & run 8-check Built-In Self-Test
make nb ARGS="info"
make nb ARGS="bist"

# Select virtual RC low-pass filter (1 kOhm, 100 nF) and drive 1 kHz 4 Vpp sine on AWG1
make nb ARGS="sim-dut rc_lowpass --r-ohms 1000 --c-farads 1e-7"
make nb ARGS="awg --ch 0 --wave sine --freq 1000 --vpp 4.0"

# Capture oscilloscope frame with hardware stats + top FFT peaks
make nb ARGS="scope --rate 100000 --samples 256 --fft"

# Enable programmable power supplies (+5V, -5V, +12V V_PWR)
make nb ARGS="psu --vplus 5.0 --vminus -5.0 --vpwr 12.0"

# Inject a student short on V+ and verify foldback protection, then recover
make nb ARGS="sim-fault --short-vplus"
make nb ARGS="psu"
make nb ARGS="sim-fault"
make nb ARGS="psu --vplus 5.0 --clear-faults"

# Probe SUMP logic analyzer (UART2) and Bus Pirate (UART3)
make nb ARGS="sump --samples 64"
make nb ARGS='bp "m i2c"'
make nb ARGS='bp "[0x08 r:2]"'
```

### Connect PulseView / sigrok to QEMU SUMP (`:4442`)

Bridge TCP `:4442` to a local virtual serial port with `socat`, then select **OpenBench Logic Sniffer & SUMP compatibles (ols)** in PulseView:

```bash
socat PTY,link=/tmp/nb-sump,raw,echo=0 TCP:127.0.0.1:4442
# In PulseView: Connect to Device -> ols -> Serial Port /tmp/nb-sump @ 115200
```

### Connect to the Interactive Bus Pirate VT100 CLI (`:4443`)

```bash
nc 127.0.0.1 4443
# Try typing: ?, i, v, m i2c, [0x08 r:2], vref 1.8
```

---

## 4. Connecting an AI Agent (HTTP API or MCP)

### Option A: HTTP JSON API (already running with `make sim-up`)

```bash
# Discover all available tools & JSON schemas
curl -s http://127.0.0.1:8080/api/v1/tools | python3 -m json.tool

# Capture a scope frame with stats & FFT peaks
curl -s -X POST http://127.0.0.1:8080/api/v1/scope/capture \
  -H 'Content-Type: application/json' \
  -d '{"sample_rate_hz": 100000, "num_samples": 256}' | python3 -m json.tool
```

### Option B: Model Context Protocol (MCP over stdio)

Start `make sim-up`, then point any MCP-compatible AI client at:

```bash
make mcp
# or directly inside Docker / native binary:
# host/rust/target/debug/nb-agent --rpc 127.0.0.1:4441 --mcp
```

Exposed MCP tools:
`nb_get_device_info`, `nb_configure_awg`, `nb_capture_scope`, `nb_set_power_rails`, `nb_get_power_telemetry`, `nb_measure_dmm`, `nb_run_bist`, `nb_run_self_calibration`, `nb_bus_pirate`, `nb_sim_configure_dut`, `nb_sim_inject_fault`.

---

## 5. Physical Hardware Bring-Up (MuseLab `nanoCH32H417`)

If you have a MuseLab `nanoCH32H417` (`WCH CH32H417QEU6`, 480 MHz V5F + V3F) plugged in via its on-board WCH-LinkE USB-C port (`1a86:8010`), install the one-time Linux udev rule and run:

```bash
sudo tee /etc/udev/rules.d/99-wch-link.rules <<'EOF'
SUBSYSTEM=="usb", ATTR{idVendor}=="1a86", ATTR{idProduct}=="8010", MODE="0666"
SUBSYSTEM=="usb", ATTR{idVendor}=="1a86", ATTR{idProduct}=="8012", MODE="0666"
EOF
sudo udevadm control --reload-rules && sudo udevadm trigger

# Build merged V3F+V5F image, flash via Docker wlink, and run the 6-stage real-silicon HIL test:
make fw-ch32h417 && make flash-ch32h417 && make verify-ch32h417-hw

# Interact directly via CLI (auto-detects WCH-LinkE /dev/ttyACM*):
make nb-ch32h417 ARGS='info'
make nb-ch32h417 ARGS='bist'
make nb-ch32h417 ARGS='awg --ch 0 --wave sine --freq 2500 --vpp 2.4'
make nb-ch32h417 ARGS='scope --rate 200000 --samples 512 --fft'

# Or launch the live desktop oscilloscope GUI directly on real hardware:
make app-ch32h417
```

---

## 6. Troubleshooting & Clean Rebuilds

| Issue | Fix |
| --- | --- |
| List all Make targets & variables | `make help` (or see [docs/MAKE_TARGETS.md](MAKE_TARGETS.md)) |
| Clean firmware & Rust build artifacts | `make clean` |
| Full clean including west modules, `node_modules`, and Cargo cache | `make distclean` |
| Force fresh Docker image rebuild (no cache) | `docker build --no-cache -t nearlybench-dev:latest -f docker/Dockerfile .` |
| Re-sync Zephyr + Pigweed modules | `rm -rf firmware/.west firmware/zephyr firmware/modules firmware/deps && make west-init` |
| Reset Cargo crate cache volume | `docker volume rm nearlybench-cargo-cache && make docker-build` |
| Open an interactive shell inside the build container | `make shell` |
