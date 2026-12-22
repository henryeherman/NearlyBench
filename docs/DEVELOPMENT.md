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

The firmware already implements and cross-compiles the full MCX N947 hardware stack for `frdm_mcxn947/mcxn947/cpu0` (`make fw-frdm`, ~142 KB flash / ~88 KB RAM):

- **USB-next High-Speed Composite (`src/usb/nb_usb_composite.c`):** `udc-mcux-ehci` (`zephyr_udc0`) with Interface 0 WebUSB Vendor Bulk (512B HS / 64B FS, WebUSB BOS + MSOSv2 WinUSB zero-driver descriptors), Interfaces 1–2 CDC-ACM #1 (`nb-sump-uart`), and Interfaces 3–4 CDC-ACM #2 (`nb-bp-uart`).
- **NVS Flash Calibration (`src/storage/cal_storage.cpp`):** Magic + version + IEEE CRC-32 `CalibrationData` persistence on `storage_partition`.
- **Peripheral Drivers (`src/hal/drivers/`):** `ad9288_flexio.cpp` (MCUX `FLEXIO0` 16-bit parallel capture + 4096-sample SRAM burst buffer), `husb238_pd.cpp` (HUSB238 @ `0x08`), `ina219_mon.cpp` (3× INA219 @ `0x40`/`0x41`/`0x44`), `mcp4251_psu.cpp` (SPI digipot), plus Zephyr `dac` (`dac0`/`dac2`) and `adc` (`lpadc0`) integration in `nb_hal_mcxn947.cpp`.

When the FRDM-MCXN947 board arrives:

1. **Flash & Verify USB-HS Enumeration:**
   - Flash `firmware/build-frdm/zephyr/zephyr.elf` via MCU-Link (`west flash -d build-frdm`).
   - Verify all 3 USB interfaces enumerate cleanly (WebUSB Bulk Interface 0 + 2× CDC-ACM virtual COM ports) and confirm Pigweed `Ping` + `GetDeviceInfo` via `./host/rust/target/debug/nb --rpc usb info` (native `nusb`) and `host/web/` Direct WebUSB mode.
   - Launch `nb-app --rpc usb --control-http 127.0.0.1:8090` and run the hardware-in-the-loop suite (`NB_HIL=1 python3 tests/integration/test_instrument_hil.py`) plus the Qty-25 EOL manufacturing check (`make eol-check`).
   - Benchmark sustained bulk streaming > 35 MB/s into host `nusb` / WebUSB.
2. **External Peripheral Bring-Up:**
   - Wire HUSB238 + INA219 breakout onto Arduino I2C (`flexcomm2_lpi2c2`, `nb-i2c`) and MCP4251 onto Arduino SPI (`flexcomm1_lpspi1`, `nb-spi`) and run `RunSelfTest()` / `RunSelfCalibration()` to verify NVS persistence across power cycles.
   - Wire AD9288 breakout onto FlexIO0 (`P2_0..P2_15`) and load the SmartDMA burst capture routine into `ad9288_flexio.cpp` to replace the polled bring-up snapshot.
   - Add circular DMA ring output for `DAC0`/`DAC1` waveform playback.
3. **PCB Pinout Freeze:**
   - Re-verify all 100 pins in MCUXpresso Config Tools against `docs/PINOUT_MCXN947.md` before ordering the Qty 25 JLCPCB PCBA run.
