# NearlyBench Self-Hosting Programmer & Factory Clone Station (`NB-Programs-NB`)

> **Goal:** Any working NearlyBench unit (**Master NB**) can power, flash, unbrick, debug, and run automated 17-check EOL BIST + Self-Calibration on another NearlyBench unit (**Target NB**) — **with zero external WCH-LinkE dongle and \$0.00 added BOM** — while retaining full **CMSIS-DAP v2** support for student ARM Cortex-M and RISC-V target boards.

---

## 1. Why Self-Hosting (`NB-Programs-NB`) Matters

1. **Zero-Dongle Qty 25 Bring-Up & Classroom Unbricking:** Once Board #1 is flashed, Board #1 flashes and tests Boards #2–#25 (and any student can recover a bricked board from a classmate's NearlyBench).
2. **Short-Circuit-Safe First Power-Up:** Master NB powers the freshly assembled Target NB via its own programmable **`V_PWR` (`5.0 V @ 250 mA` electronic fuse via `INA226`)** before flashing, catching PCB solder shorts before smoking a single component.
3. **Single-Cable Flash + Automated EOL BIST:** Immediately after flashing, Master NB switches the exact same `DIO 4`/`DIO 5` lines from UART ISP to `115200` `pw_rpc`, runs Target NB's 17-check BIST + CRC-32 Self-Cal, reads its unique silicon UID, and logs a manufacturing pass/fail report.
4. **PC-Free Standalone Cloning & MicroSD Auto-Flasher Mode:** Storing the golden signed `nanoch32h417_dual.bin` image inside Master NB's **8 MB `W25Q64` QSPI Flash** — or on a swappable FAT32 microSD card via the **unpopulated (DNP, \$0.00 BOM) `J_SD` microSD slot** populated only on the Master unit (~\$0.35) — allows zero-laptop *"press pogo adapter → auto-flash + auto-increment serial + 17-check EOL BIST + log to CSV → green LED"* production runs.

---

## 2. Standardized Rev1 `J_PROG` (`2×4`, `2.54 mm` DNP / Unpopulated) Footprint & 1-to-1 `DIO` Map

On Rev1 (`CH32H417QEU6` POR), the preserved `PB8`/`PB9` SWD service port is locked to **Option 1: an unpopulated (DNP, \$0.00 BOM) 8-pin (`2×4`, `2.54 mm` / `0.1"` pitch) staggered friction-lock through-hole / pogo-pad footprint** with 2 alignment tooling holes (`1.0 mm` NPTH) — zero proprietary Tag-Connect cable required, and fully compatible with both the panelized `~\$0.30` passive pogo adapter PCB AND plain DuPont jumper wires:

```text
  ┌───────────────────────────┐                      ┌───────────────────────────┐
  │        MASTER NB          │                      │    BLANK TARGET NB #N     │
  │  (with SD card in J_SD)   │                      │   (bare PCB or open rear) │
  │                           │   1. SIGNAL LINK     │                           │
  │  Rear 2×6 Shrouded DIO ───┼══[ 2×6 IDC ribbon ]═►┼─[25×20mm Pogo Adapter]══► J_PROG (2×4 DNP)
  │   (DIO 0–5, VREF, GND)    │   (or DuPont wires)  │   SWCLK/SWDIO/NRST/BOOT0/ │
  │                           │                      │   UART TX/RX/3V3_SENSE/GND│
  │  Front V_PWR + GND ───────┼──[ banana→USB-C ]───►┼── J3 USB-C Power Port     │
  │   (5.0 V @ 250 mA limit)  │   2. SAFE POWER      │   (or any USB-C charger)  │
  └───────────────────────────┘                      └───────────────────────────┘
```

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
    C --> D["4. Boot, Provision FRU & Run EOL BIST\nDIO3 BOOT0=LO + NRST release\nDIO4/5 -> 115200 pw_rpc\nWrite FRU (NB-R1-00XX) + Factory Cal\nto Target W25Q64 SecReg #1/#2\nRun 17-Check BIST"]
    D --> E["5. Log & Verdict\nRecord Target Serial + UID + Cal CRC\nto Master QSPI / Host JSON\nLED GREEN (PASS) / RED (FAIL)"]
```

### Locked Connection Method (Option 1 — Zero Proprietary Cables)
Because `J_PROG` is locked to a standard **`2.54 mm` (`0.1"`) `2×4` DNP footprint with staggered friction-lock through-holes** (SparkFun-style ±0.1 mm hole offset so an unsoldered header stays snug with zero solder) plus 2 alignment tooling holes (`1.0 mm` NPTH), you get fast factory cloning **and** zero-tool student recovery:
1. **Primary for Qty 25 — Tiny Passive Pogo Adapter PCB (`~\$2` total, panelized on the FR4 end-plate order):** A `~25 × 20 mm` 2-layer passive board with a shrouded `2×6` `0.1"` box header on one side (connects to Master NB's rear `2×6` DIO port using a standard `\$0.50` `2×6` `0.1"` IDC flat ribbon cable — the same ribbon cable shipped with every unit!) and `8×` `2.54 mm` spring-loaded pogo pins (`P50`/`P75`) + 2 alignment pegs on the other (~5 seconds per board, zero solder on Boards #2–#25).
2. **Dorm-Room / Field Fallback — Ordinary `2.54 mm` DuPont Jumpers (`\$0`, already on every bench):** Press a loose `2×4` pin header into Target's staggered `J_PROG` holes and wire 6–8 standard female-to-female DuPont jumpers from Master NB's rear `2×6` DIO header (or clip an off-the-shelf `~\$3` `2×4` `2.54 mm` pogo clothespin clip onto the pads).
3. **Powering Target Safely:** For brand-new unpowered PCBAs, connect Master NB's front `V_PWR` + `GND` banana jacks (`5.0 V`, `250 mA` `INA226` current limit) to Target's `J3` USB-C port via a banana-to-USB-C pigtail for automatic short-circuit screening; for re-flashing known-good boards, any standard USB-C cable/charger works.

### Operator / Student Modes
- **Host-Assisted CLI (`nb clone`):**
  ```bash
  # Program, provision Serial/FRU & EOL-verify Target NB #2 using Master NB #1 over IPv6 Ethernet:
  nb --rpc auto dap clone --image firmware/build-ch32h417/nanoch32h417_dual.bin --serial NB-R1-0002 --power-vpwr 5.0 --current-limit-ma 250 --run-eol-bist
  ```
- **Standalone PC-Free Field Cloning (QSPI Golden Slot):**
  1. Stage a verified `nanoch32h417_dual.bin` into Master NB's `W25Q64` QSPI (`/golden/nb_ch32h417.bin`) via USB MSC or `nb fw update --target qspi`.
  2. Connect Target NB via DuPont wires or a `\$3` `2×4` pogo clip on `J_PROG` (+ power via `V_PWR` or USB-C).
  3. Trigger clone from Master NB's `nb-app` **CMSIS-DAP & Cloner** tab (or hold Master's rear button 3 s when standalone) → Master executes Steps 1–5 autonomously and appends the target Serial, UID, and BIST summary to `/eol_logs/batch.jsonl` on QSPI!

---

## 5. Standalone MicroSD Auto-Flasher Mode (`J_SD`, DNP `\$0.00` BOM)

Every Rev1 PCB includes an **unpopulated (DNP, `\$0.00` BOM on student boards)** push-push microSD card slot footprint (**`J_SD`**, `TF-01A` / LCSC `C91145`, `~\$0.35` hand-soldered onto the 1 Master Auto-Flasher unit or any "Pro" offline data-logger unit).

### Why SPI-Mode on `SPI3` (Conflict-Free Pin Audit)
- **4-bit `SDMMC` (`PC8–PC12`, `PD2`) & 4-bit `SDIO` (`PB10–PB11`, `PE8–PE11`)** directly collide with our audited 16-bit `UHSIF` bus (`J_EXT_ADC`) and `DIO2`.
- **SPI-mode microSD on existing `SPI3`** uses shared `PC10` (`SCK`, `22 Ω` series near `U1`), `PC11` (`MISO`), `PC12` (`MOSI`) plus just two spare GPIOs: **`PE15` (`CS_SD#`)** and **`PC13` (`SD_CD#` card-detect)** — **0 conflicts** and **15 spare GPIOs** still free!
- At 24–30 MHz SPI (`~2–3 MB/s`), `SPI3` reads the entire `277 KB` firmware image in **`~0.1 s`**, uses Zephyr's native `zephyr,sdhc-spi-slot` + `ELM FatFs` driver, and requires zero stub loading when DNP (all `10 kΩ` pull-ups and local decoupling caps are also DNP on student units).

### Storage Priority & FAT32 Card Layout
At boot (or when Auto-Flasher Mode is entered), Master NB checks **`J_SD` microSD first** and automatically falls back to its built-in **8 MB `W25Q64` QSPI** slot if no SD card is installed:

```text
SD:/
├── autoflash.toml            # prefix="NB-R1-", next_serial=2, end_serial=25, hw_rev="1.0", fw_sha256="...", run_eol_bist=true
├── firmware.bin              # golden nanoch32h417_dual.bin verified against fw_sha256 before flashing
└── eol_logs/
    ├── summary.csv           # auto-appended: serial, w25q64_uid, fw_sha256, bist_mask, cal_crc, pass_fail
    └── NB-R1-0002.json       # full per-board 17-check EOL BIST & self-calibration JSON report
```

### Zero-Laptop Auto-Flasher Loop (~8–10 s per Board)
1. **Boot Ready:** Power Master NB from any USB-C power bank or wall brick (hold user button at boot or auto-detect `SD:/autoflash.toml`). Master verifies `firmware.bin` SHA-256 and pulses a slow READY heartbeat LED.
2. **Touch & Screen:** Press the passive pogo adapter onto blank Board #N (`J_PROG`) and press Go (or auto-trigger on `3V3_SENSE` / target detect). Master ramps `V_PWR = 5.0 V @ 250 mA` via `INA226` (instant short-circuit abort + rapid red blink if a solder bridge exists).
3. **Flash → FRU → EOL BIST → Log:** Master flashes `firmware.bin` over `BOOT0+USART1` ISP (or RV-SWD), boots Target, writes & locks `W25Q64` **Security Register #1 OTP FRU** with `next_serial` (`NB-R1-0002`), atomically increments `next_serial` in `autoflash.toml`, runs the **17-check EOL BIST & Golden Cal** (`Security Register #2`), and flushes `/eol_logs/NB-R1-0002.json` + `/eol_logs/summary.csv` directly to the microSD card.
4. **Green = Next Board:** Solid green LED → lift pogo adapter and repeat for Boards #3–#25. Pull the microSD card at the end of the run to archive the entire batch CSV/JSON audit trail!

> **Bonus "Pro" Feature:** Any unit populated with `J_SD` also unlocks **multi-GB offline oscilloscope, logic-analyzer, and overnight DMM/power-supply data logging** directly to FAT32 CSV/binary captures without a PC.

---

## 6. Serial Number & Board FRU Storage Architecture (`\$0.00` Extra BOM)

Every NearlyBench Rev1 board uses the **three hardware OTP-lockable 256-byte Security Registers (`0x1000`, `0x2000`, `0x3000`)** built into the **`W25Q64JVSSIQ`** 8 MB QSPI Flash already on the BOM — completely immune to MCU full-chip erase, SWD reflashing, or formatting the main QSPI USB Mass Storage drive:

| Storage Layer | Location | Mutability | Contents |
| --- | --- | --- | --- |
| **1. Immutable Board FRU** | `W25Q64` Security Reg #1 (`0x1000`, 256 B) | Written by Master NB at factory EOL (optional hardware OTP lock `LB1`) | Magic (`"NBFR"`), schema ver, assigned **Serial Number** (`NB-R1-0001`..`0025`), `hw_rev` (`Rev1.0`), `bom_variant` (`CH32H417-POR`), mfg date/batch, factory MAC, MCU 96-bit UID (`0x1FFFF7E8`), IEEE CRC-32 |
| **2. Factory Golden Cal** | `W25Q64` Security Reg #2 (`0x2000`, 256 B) | Written by Master NB after first EOL self-cal (optional OTP lock `LB2`) | Factory EOL `CalibrationData` baseline (enables PTC / clamp / AFE drift alerts vs. current classroom self-cal) |
| **3. Working Cal & Logs** | Internal Flash NVS (`storage_partition`) + reserved 64 KB QSPI mirror | Rewritable anytime | Active student `CalibrationData` (CRC-32), calibration drift history, and Master NB `/eol_logs/batch.jsonl` |
| **4. Unprovisioned Fallback** | `CH32H417` ROM UID (`0x1FFFF7E8`) | Read-only silicon | Auto-generates unique fallback serial `NB-H417-<UID>` (e.g., `NB-H417-AD710128`) prior to factory FRU provisioning |

> *Rev2/Pro Mezzanine Note:* If swappable `J_EXT_ADC` daughterboards (`AD9288` vs. `AD9226`) are built later, placing a `\$0.12` `AT24C02` I2C FRU EEPROM (`0x50`) on the daughterboard allows HAT-style auto-identification without changing the Rev1 mainboard BOM.

---

## 7. Phased Implementation Plan

| Phase | Target Window | Scope & Verification |
| --- | --- | --- |
| **Phase A — Hardware Lock (Done Now)** | **Rev1 Schematic (Jan 2027)** | Lock the unpopulated (**DNP, \$0 BOM**) 8-pin (`2×4`) staggered `J_PROG` pogo/press-fit footprint (`SWCLK/PB8`, `SWDIO/PB9`, `NRST`, `BOOT0` + `10 kΩ` PD, `PA10/RX`, `PA9/TX`, `3V3_SENSE`, `GND`) AND unpopulated (**DNP, \$0 BOM**) SPI-mode microSD slot **`J_SD`** (`SPI3` `PC10–PC12` + `PE15` `CS_SD#` + `PC13` `SD_CD#`) into [`PINOUT_CH32H417.md`](PINOUT_CH32H417.md), [`SCHEMATIC_CHECKLIST_CH32H417.md`](SCHEMATIC_CHECKLIST_CH32H417.md), and [`bom_qty25.csv`](../hardware/bom/bom_qty25.csv). |
| **Phase B — `BOOT0` + `USART1` ISP Cloner Engine** | **Early Rev1 Bring-Up** | Add `TARGET_WCH_UART_ISP` + `CloneTarget()` RPC to `DapService` (`lab_instrument.proto`): drives `DIO 2/3` (`NRST`/`BOOT0`), implements open WCH UART ISP erase/program/verify over `DIO 4/5`, switches `DIO 4/5` to `pw_rpc` client to invoke `RunSelfCalibration()` + `RunSelfTest()` on the target. Verify end-to-end between two `nanoCH32H417` boards (or QEMU target mock in `ztest` + HIL!). |
| **Phase C — Standalone SD/QSPI Auto-Flasher + WCH RV-SWD (`DIO 0/1`)** | **Pre-Qty-25 PCBA Run** | Add WCH 2-wire RV-SWD bitbang/SPI engine on `DIO 0/1` (`SWDIO_DIR` on `PE5`), Zephyr `sdhc-spi-slot` + FatFs `autoflash.toml` reader (with `W25Q64` fallback) + `/eol_logs/summary.csv` writer, and one-click **"Clone & EOL Test Another NB"** panel in `nb-app`! |
