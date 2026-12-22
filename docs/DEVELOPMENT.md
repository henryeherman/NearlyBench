# Developer & Hardware Bring-Up Guide

## 1. Repository & Codegen Flow

`proto/lab_instrument.proto` and `proto/sim_bench.proto` are the **single source of truth** shared by firmware and host software:

```text
proto/lab_instrument.proto (+ .options)
proto/sim_bench.proto      (+ .options)
        │
        ├──▶ Firmware (CMake + Pigweed pw_proto_library + Nanopb)
        │      generates lab_instrument.pb.h, lab_instrument.rpc.pb.h
        │      bounded statically by *.options (no dynamic heap allocations)
        │
        └──▶ Host Rust (nearlybench-proto/build.rs + prost-build)
               generates Rust structs with serde Serialize/Deserialize
               framed with wire-identical pw_hdlc + pw_rpc_packet.proto
```

### Important Embedded Limits

- **Nanopb `.options` files** (`proto/*.options`) bound every string, `bytes`, and `repeated` field so Cortex-M33 firmware uses zero dynamic allocation for RPC messages.
- **`PW_RPC_ENCODING_BUFFER_SIZE_BYTES=2048`** is set in `firmware/app/CMakeLists.txt` so Pigweed's Nanopb encoder can serialize full dual-channel 512-sample `ScopeFrame` payloads. If you increase `ScopeFrame.ch1_samples` / `ch2_samples` `max_size` beyond 512 bytes, bump `PW_RPC_ENCODING_BUFFER_SIZE_BYTES` and `CONFIG_NEARLYBENCH_RPC_BUFFER_SIZE` accordingly.

---

## 2. Adding a New RPC Method End-to-End

1. **Schema:** Add request/response messages and `rpc` method in `proto/lab_instrument.proto` (plus max sizes in `proto/lab_instrument.options`).
2. **HAL:** Add the C++ function declaration to `firmware/app/src/hal/nb_hal.h` and implement it in both `nb_hal_sim.cpp` (virtual circuit plant) and `nb_hal_mcxn947.cpp` (real silicon backend).
3. **Pigweed RPC Service:** Implement the handler in `firmware/app/src/rpc/services.cpp`.
4. **Rust Client:** Add the typed async method to `NearlyBenchClient` in `host/rust/crates/nearlybench-core/src/client.rs` (using the exact `package.ServiceName` and `MethodName` strings for `pw_rpc_hash`).
5. **CLI & AI Agent:** Expose a subcommand in `nearlybench-cli/src/main.rs` and a JSON-schema tool + dispatcher entry in `nearlybench-agent/src/tools.rs` (and optional REST route in `http_api.rs`).
6. **Test:** Add an assertion in `scripts/verify-e2e.sh` and run `make all && make rust-test && make verify-e2e`.

---

## 3. Adding a New Virtual DUT to the QEMU Simulator

Virtual circuit topologies live in `firmware/app/src/hal/nb_hal_sim.cpp`:

1. Add the enum entry to `VirtualDutType` in `proto/sim_bench.proto`.
2. Add the transfer-function / time-domain circuit model inside `ScopeCaptureFrame()` (and any corresponding DMM/DIO behavior in `DmmMeasure()` / `DioSampleLogic()`).
3. Wire the enum name into `nearlybench-cli` (`SimDut`) and `nearlybench-agent` (`nb_sim_configure_dut`).

---

## 4. FRDM-MCXN947 Hardware Bring-Up Plan (Feb 2027)

The firmware already cross-compiles cleanly for `frdm_mcxn947/mcxn947/cpu0` (`make fw-frdm`). When the evaluation board arrives:

1. **Initial Sanity Flash (UART RPC):**
   - Flash `firmware/build-frdm/zephyr/zephyr.elf` via MCU-Link (`west flash -d build-frdm`).
   - Connect `nb-sim` / `nb` over the board's LPUART4 serial port (`nb-rpc-uart` in `boards/frdm_mcxn947_mcxn947_cpu0.overlay`) to confirm Pigweed `Ping` and `GetDeviceInfo` on physical MCX N947 silicon.
2. **High-Speed USB 2.0 Composite Bring-Up (`udc-mcux-ehci`):**
   - Enable Zephyr `CONFIG_USB_DEVICE_STACK_NEXT=y` with 3 composite interfaces:
     - Interface 0: WebUSB Bulk (EP `0x01`/`0x81`) → swap `rpc_server.cpp` transport from UART to Bulk ring buffer.
     - Interface 1–2: CDC-ACM #1 → wire `nb-sump-uart` (`sump_engine.cpp`).
     - Interface 3–4: CDC-ACM #2 → wire `nb-bp-uart` (`bp_cli.cpp`).
   - Benchmark sustained bulk streaming > 35 MB/s into host `nusb` / WebUSB.
3. **Peripheral Bring-Up in `nb_hal_mcxn947.cpp`:**
   - **Scope:** AD9288BSTZ-40 parallel capture via FlexIO0 (`P2_0..P2_15`) + SmartDMA circular SRAM buffers + CTIMER0 sample clock (`P1_4`).
   - **AWG:** `DAC0` (`P0_16`) and `DAC1` (`P0_17`) circular DMA output rings.
   - **Telemetry & PD:** `LPI2C1` (`P0_24`/`P0_25`) driver for HUSB238 (`0x08` across ISO1640) and 3× INA219/INA226 (`0x40`, `0x41`, `0x44`).
   - **PSU Setpoints:** `LPSPI1` (`P1_20..P1_23`) driver for MCP4251 + V_PWR buck setpoint & foldback comparator ISR.
   - **DMM & BIST:** `ADC0` 16-bit SAR (`P0_10`/`P0_11`), calibration mux GPIOs, and Zephyr NVS flash storage for CRC-32 `CalibrationData`.
4. **PCB Pinout Freeze:**
   - Re-verify all 100 pins in MCUXpresso Config Tools against `docs/PINOUT_MCXN947.md` before ordering the Qty 25 JLCPCB PCBA run.
