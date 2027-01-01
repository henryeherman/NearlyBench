# NearlyBench Self-Hosting Programmer & Factory Clone Station (`NB-Programs-NB`)

> **Goal:** Any working NearlyBench unit (**Master NB**) can power, flash, unbrick, debug, and run automated 17-check EOL BIST + Self-Calibration on another NearlyBench unit (**Target NB**) — **with zero external WCH-LinkE dongle and \$0.00 added BOM** — while retaining full **CMSIS-DAP v2** support for student ARM Cortex-M and RISC-V target boards.

---

## 1. Why Self-Hosting (`NB-Programs-NB`) Matters

1. **Zero-Dongle Qty 25 Bring-Up & Classroom Unbricking:** Once Board #1 is flashed, Board #1 flashes and tests Boards #2–#25 (and any student can recover a bricked board from a classmate's NearlyBench).
2. **Short-Circuit-Safe First Power-Up:** Master NB powers the freshly assembled Target NB via its own programmable **`V_PWR` (`5.0 V @ 250 mA` electronic fuse via `INA226`)** before flashing, catching PCB solder shorts before smoking a single component.
3. **Single-Cable Flash + Automated EOL BIST:** Immediately after flashing, Master NB switches the exact same `DIO 4`/`DIO 5` lines from UART ISP to `115200` `pw_rpc`, runs Target NB's 17-check BIST + CRC-32 Self-Cal, reads its unique silicon UID, and logs a manufacturing pass/fail report.
4. **PC-Free Standalone Cloning Mode:** Storing the golden signed `nanoch32h417_dual.bin` image inside Master NB's **8 MB `W25Q64` QSPI Flash** allows standalone *"plug ribbon cable → press button → green LED = flashed & verified"* operation with no laptop attached.

---

## 2. Standardized Rev1 `J_PROG` (`2×4`, DNP / Unpopulated) Footprint & 1-to-1 `DIO` Map

On Rev1 (`CH32H417QEU6` POR), the preserved `PB8`/`PB9` SWD service port is laid out as an **unpopulated (DNP) 8-pin (`2×4`, `50-mil` or `100-mil`) `J_PROG` through-hole / pogo-pad footprint** (\$0.00 BOM & zero PCBA placement cost on production units — flash Targets #2–#25 using a spring-loaded pogo-pin probe/Tag-Connect-style clip or press-fit header from Master NB's rear `2×6` protected DIO header):

| `J_PROG` Pin (Target NB) | Target `CH32H417` Signal | Master NB Rear `2×6` Pin | Direction & Function |
| --- | --- | --- | --- |
| **1** | `PB8` (`SWCLK`) | `DIO 0` (`PD0` via `SN74LVC4T245`) | Master → Target: 2-wire WCH RV-SWD clock (or ARM `SWCLK`) |
| **2** | `PB9` (`SWDIO`) | `DIO 1` (`PD1` via `SN74LVC4T245` + `SWDIO_DIR`) | Bidirectional: WCH RV-SWD data (or ARM `SWDIO`) |
| **3** | `NRST` (Active-Low Reset) | `DIO 2` (`PD2`, open-drain emulated) | Master → Target: hardware reset pulse |
| **4** | `BOOT0` (`10 kΩ` PD on Target) | `DIO 3` (`PD3`) | Master → Target: hold `HIGH` across `NRST` to enter WCH ROM ISP bootloader |
| **5** | `PA10` (`USART1_RX`) | `DIO 4` (`PD4`, Master `UART_TX`) | Master → Target: WCH UART ISP flashing & post-flash `pw_rpc` commands |
| **6** | `PA9` (`USART1_TX`) | `DIO 5` (`PD5`, Master `UART_RX`) | Target → Master: WCH UART ISP ACK/verify & post-flash `pw_rpc` BIST replies |
| **7** | `3V3_SENSE` (`1 kΩ` series) | `VREF_OUT` (`3.3V` sense / target ref) | Level-shifter reference verify (Target powered via `J3` from Master `V_PWR = 5.0V @ 250 mA` limit!) |
| **8** | `GND` | `GND` (Pins 10–12 on Master `2×6`) | Common reference return (interleave ≥2 GND conductors in `≤15 cm` ribbon cable) |

### Electrical & Signal-Integrity Verification Across `DIO 0–7` Protection
- **Series `220 Ω` PTC + `BAT54S` Bandwidth:** Each Master `DIO` line passes through a `0603` `220 Ω` PTC and `SN74LVC4T245`. With `C_load ≈ 15 pF` on a `≤15 cm` cable, `τ = 220 Ω × 15 pF = 3.3 ns` (`f_-3dB ≈ 48 MHz`), easily supporting **`4–8 MHz` WCH RV-SWD / ARM SWD** and **`115200–921600` baud UART1 ISP**.
- **Boot Safety (`BOOT0` Pull-Down):** Place a **`10 kΩ` pull-down to `GND`** on Target `BOOT0` (`J_PROG` Pin 4) so unplugged boards always boot normally from internal Flash (`0x08000000`), while driving `DIO 3 = 3.3V` overrides the pull-down cleanly to enter WCH ROM ISP.
- **Separate Safe Power Path:** Do **not** draw Target board supply current through `VREF_OUT` (level-shifter reference rail). Power Target NB's `J3` USB-C port from Master NB's **`V_PWR` banana jack (`5.0 V`, `250 mA` current limit)** using a simple banana-to-USB-C pigtail so Master NB's `INA226` monitors real inrush/short current before enabling programming.

---

## 3. Dual Programming Protocols (Zero Extra Hardware!)

Master NB's `DapService` supports **three software-selectable target modes** over the exact same `SN74LVC4T245` (`DIO 0–5`) hardware:

| Protocol Mode | Pins Used | Target Devices | Key Advantages |
| --- | --- | --- | --- |
| **Mode 1: `TARGET_WCH_UART_ISP`** *(Primary NB-to-NB Factory Flusher)* | `DIO 2` (`NRST`), `DIO 3` (`BOOT0`), `DIO 4/5` (`USART1`) | **NearlyBench `CH32H417`**, CH32V/CH32X | 100% open WCH ROM ISP protocol (matches `wchisp`); recovers completely blank or bricked chips, clears read-protection, streams `277 KB` dual-core `.bin` in ~3–4 s @ `460800` baud, then switches immediately to `115200` `pw_rpc` over the **same wires** for automated EOL BIST! |
| **Mode 2: `TARGET_WCH_RVSWD`** *(Built-In WCH-LinkE Replacement)* | `DIO 0` (`SWCLK`), `DIO 1` (`SWDIO` + `SWDIO_DIR`), `DIO 2` (`NRST`) | **NearlyBench `CH32H417`**, CH32V003/V203/V307 | Native WCH 2-wire RISC-V Debug Module (`DM`) flashing, halt/resume, register inspect, and fast `4–6 MHz` programming (<1.5 s) without touching `BOOT0`. |
| **Mode 3: `TARGET_ARM_CMSIS_DAP`** *(Existing Classroom Probe)* | `DIO 0` (`SWCLK`), `DIO 1` (`SWDIO` + `SWDIO_DIR`), `DIO 2` (`NRST`), `DIO 4/5` (UART bridge) | STM32, RP2040, nRF52, **NXP MCX N947** | Standard CMSIS-DAP v2 (`probe-rs`, `pyOCD`, OpenOCD) at `1.8V / 3.3V / 5.0V` via `VREF_OUT`. |

---

## 4. Automated "NB-Programs-NB" Factory Clone & EOL Workflow

```mermaid
flowchart LR
    A["1. Safe Power-Up\nMaster V_PWR = 5.0V @ 250mA\nINA226 short-circuit screen"] --> B["2. Enter ROM ISP / RV-SWD\nDIO3 BOOT0=HI + DIO2 NRST pulse\n(or 2-wire RV-SWD on DIO0/1)"]
    B --> C["3. Stream Golden Image\nRead nanoch32h417_dual.bin\nfrom Master W25Q64 QSPI\n(or Host RPC) -> Erase/Flash/CRC"]
    C --> D["4. Boot & Run EOL BIST\nDIO3 BOOT0=LO + NRST release\nDIO4/5 -> 115200 pw_rpc\nRun Self-Cal + 17-Check BIST"]
    D --> E["5. Log & Verdict\nRecord Target UID + Cal CRC\nto Master QSPI / Host JSON\nLED GREEN (PASS) / RED (FAIL)"]
```

### Operator / Student Modes
- **Host-Assisted CLI (`nb clone`):**
  ```bash
  # Program & EOL-verify Target NB #2 using Master NB #1 over IPv6 Ethernet:
  nb --rpc auto dap clone --image firmware/build-ch32h417/nanoch32h417_dual.bin --power-vpwr 5.0 --current-limit-ma 250 --run-eol-bist
  ```
- **Standalone PC-Free Field Cloning (QSPI Golden Slot):**
  1. Stage a verified `nanoch32h417_dual.bin` into Master NB's `W25Q64` QSPI (`/golden/nb_ch32h417.bin`) via USB MSC or `nb fw update --target qspi`.
  2. Connect Target NB via the `J_PROG` ribbon cable (+ `V_PWR` pigtail).
  3. Trigger clone from Master NB's `nb-app` **CMSIS-DAP & Cloner** tab (or hold Master's rear button 3 s when standalone) → Master executes Steps 1–5 autonomously and appends the target UID + BIST summary to `/eol_logs/batch.jsonl` on QSPI!

---

## 5. Phased Implementation Plan

| Phase | Target Window | Scope & Verification |
| --- | --- | --- |
| **Phase A — Hardware Lock (Done Now)** | **Rev1 Schematic (Jan 2027)** | Lock the unpopulated (**DNP, \$0 BOM**) 8-pin (`2×4`) `J_PROG` pogo/press-fit footprint (`SWCLK/PB8`, `SWDIO/PB9`, `NRST`, `BOOT0` + `10 kΩ` PD, `PA10/RX`, `PA9/TX`, `3V3_SENSE`, `GND`) into [`PINOUT_CH32H417.md`](PINOUT_CH32H417.md), [`SCHEMATIC_CHECKLIST_CH32H417.md`](SCHEMATIC_CHECKLIST_CH32H417.md), and [`bom_qty25.csv`](../hardware/bom/bom_qty25.csv). |
| **Phase B — `BOOT0` + `USART1` ISP Cloner Engine** | **Early Rev1 Bring-Up** | Add `TARGET_WCH_UART_ISP` + `CloneTarget()` RPC to `DapService` (`lab_instrument.proto`): drives `DIO 2/3` (`NRST`/`BOOT0`), implements open WCH UART ISP erase/program/verify over `DIO 4/5`, switches `DIO 4/5` to `pw_rpc` client to invoke `RunSelfCalibration()` + `RunSelfTest()` on the target. Verify end-to-end between two `nanoCH32H417` boards (or QEMU target mock in `ztest` + HIL!). |
| **Phase C — Standalone QSPI Cloner + WCH RV-SWD (`DIO 0/1`)** | **Pre-Qty-25 PCBA Run** | Add WCH 2-wire RV-SWD bitbang/SPI engine on `DIO 0/1` (`SWDIO_DIR` on `PE5`), standalone QSPI golden image flashing + `/eol_logs/` JSONL writer, and one-click **"Clone & EOL Test Another NB"** panel in `nb-app`! |
