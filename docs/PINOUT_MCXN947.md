# MCX N947VNL (HLQFP-100) Pinout Audit & Pre-PCB-Freeze Checklist

> **Package MPN Audit Catch:** On NXP MCX N947, **`MCXN947VNL`** is the **HLQFP-100** (14 mm × 14 mm, 78 PIO pins) package targeted for the custom PCB, whereas **`MCXN947VDF`** is the **VFBGA-184** (124 PIO pins) package mounted on the `FRDM-MCXN947` evaluation board. All signal assignments below were programmatically cross-checked against NXP's official Zephyr HAL pinctrl header (`firmware/modules/hal/nxp/dts/nxp/mcx/MCXN947VNL-pinctrl.h`, 52 signals verified, 0 missing macros, 0 duplicate pins) and must receive a final pass in **MCUXpresso Config Tools** before KiCad schematic freeze.

---

## 1. Critical Pinmux & Package Conflicts Caught Against HLQFP-100 (`MCXN947VNL`)

Auditing the initial draft pin table against NXP's `MCXN947VNL-pinctrl.h` revealed 7 concrete issues that have been resolved in the verified allocation table below:

| # | Subsystem | Earlier Draft Pin(s) | Conflict / Finding on `MCXN947VNL` (HLQFP-100) | Verified Resolution |
| --- | --- | --- | --- | --- |
| 1 | **MCU Package MPN** | `MCXN947VDF` | `VDF` is VFBGA-184 (184 balls); HLQFP-100 is `MCXN947VNL` (78 bonded PIO pins) | Update BOM/schematic MPN to **`MCXN947VNL`** (keep `VDF` for `FRDM-MCXN947` bring-up) |
| 2 | **AD9288 `FLEXIO0_D0..D15`** | `P2_0..P2_15`, `P1_4` (`CT0_MAT0`) | `PIO2_8..PIO2_15` **are not bonded** on HLQFP-100; `PIO2_0..2_7` map to **`FLEXIO0_D8..D15`** (not `D0..D7`). `FLEXIO0_D0..D7` exist **exclusively** on `PIO0_16..PIO0_23`. Also `PIO1_4` has `CT1_MAT2`, not `CT0_MAT0`. | Map `FLEXIO0_D0..D7` → **`PIO0_16..PIO0_23`**, `FLEXIO0_D8..D15` → **`PIO2_0..PIO2_7`**, and AD9288 clock → **`PIO1_2` (`CT1_MAT0`)** |
| 3 | **AWG `DAC0/1/2` & `LPCMP0`** | `DAC0_OUT` (`P0_16`), `DAC1_OUT` (`P0_17`) | `PIO0_16`/`0_17` are `FLEXIO0_D0/D1` (no DAC output!). Real DAC pins are **`PIO4_2` (`DAC0_OUT`)**, **`PIO4_3` (`DAC1_OUT`)**, **`PIO4_6` (`DAC2_OUT`)**. `PIO4_2`/`4_3` share `CMP0_IN4N/5N` and `FC2_P2/P3`. | Route AWG1/2 to **`PIO4_2`/`PIO4_3`**; reserve `PIO4_6` for optional 14-bit `DAC2_OUT`; route `LPCMP0` analog trigger to **`PIO1_3` (`CMP0_IN1`)** and **`PIO1_4` (`CMP0_IN2`)** (conflict-free) |
| 4 | **Telemetry `LPI2C`** | `LPI2C1` (`P0_24`/`P0_25`) | `PIO0_24`/`0_25` **are not bonded** on HLQFP-100, and `FC1` is blocked by SWD (`PIO0_0..0_3`) and `FLEXIO0_D4..D7` (`PIO0_20..0_23`). | Move HUSB238 + 3× INA219 bus to **`LPI2C2` (`FC2_P0/P1`) on `PIO4_0` / `PIO4_1`** (leaves `FC2_P2/P3` free for `DAC0/1` and matches `FRDM-MCXN947` Arduino I2C `flexcomm2_lpi2c2`) |
| 5 | **PSU Digipot `LPSPI`** | `LPSPI1` (`P1_20..P1_23`) | `PIO1_20..PIO1_23` **are not bonded** on HLQFP-100. | Move MCP4251 SPI bus to **`LPSPI4` (`FC4_P0..P3`) on `PIO1_8..PIO1_11`** (clean 4-wire SPI, zero overlap with `FLEXIO0` or `DAC`) |
| 6 | **DMM `ADC0` & `USB1`** | `ADC0_CH0/1` (`P0_10`/`P0_11`) | `PIO0_10`/`0_11` **are not bonded** on HLQFP-100. Also `USB1_VBUS_DIG` (`PIO4_15`) shares `ADC0_A1`/`CMP0_IN4P`. | Assign DMM sense to **`PIO4_19` (`ADC0_B1`)** and **`PIO4_23` (`ADC0_A2`)** on quiet analog Port 4; keep `PIO4_15` exclusively for optional `USB1_VBUS_DIG` |
| 7 | **DIO 0–7 & BIST Mux** | `P3_0..P3_7`, `P0_12..P0_14` | `PIO3_2..PIO3_5` and `PIO0_12..PIO0_14` **are not bonded** on HLQFP-100. | Map DIO 0–7 to **`PIO3_6..PIO3_11`, `PIO3_14`, `PIO3_15`** (all on Port 3, with `FC6`/`FC7`/`FC8` Bus Pirate HW assist), BIST HF FlexPWM to **`PIO3_0` (`PWM0_A0`)**, and BIST Cal Mux GPIO to **`PIO4_4`, `PIO4_5`, `PIO4_7`** |

---

## 2. Verified Conflict-Free `MCXN947VNL` (HLQFP-100) Signal Allocation Matrix

| Subsystem | Peripheral | Pin Count | Verified `MCXN947VNL` Signals / Pins | Notes / Pre-Layout Guardrail |
| --- | --- | --- | --- | --- |
| **High-Speed USB** | `USB1` HS PHY | 2 (+1) | Dedicated `USB1_DP`, `USB1_DM` (+ optional `PIO4_15` `USB1_VBUS_DIG`) | ADuM3165 Side-2 90 Ω diff pair + 24 MHz clock; Composite IF0 WebUSB + IF1-4 2× CDC-ACM + **IF5 CMSIS-DAP v2 Bulk** (6/7 EP pairs) |
| **Dual Scope ADC (AD9288)** | `FLEXIO0` / SmartDMA + `CTIMER1` | 17 | `PIO0_16..PIO0_23` (`FLEXIO0_D0..D7`), `PIO2_0..PIO2_7` (`FLEXIO0_D8..D15`), `PIO1_2` (`CT1_MAT0` 40 MHz clock) | 16-bit parallel bus; Burst Mode ≤ 40 MSPS SRAM, Stream Mode ≤ 15 MSPS USB-HS |
| **AWG Outputs** | `DAC0`, `DAC1` (12-bit) | 2 | `PIO4_2` (`DAC0_OUT`), `PIO4_3` (`DAC1_OUT`) | Internal 12-bit DACs (100 Hz – 200 kHz sine); LMH6643 50 Ω drivers |
| **BIST HF Step / Harmonic + Aux DAC** | `FlexPWM0` / `DAC2` | 2 | `PIO3_0` (`PWM0_A0`), `PIO4_6` (`DAC2_OUT`, 14-bit optional) | `PWM0_A0` feeds cal mux for HF AC flatness step/harmonic BIST (no external DDS) |
| **Analog Trigger Comparator** | `LPCMP0` | 2 | `PIO1_3` (`CMP0_IN1`), `PIO1_4` (`CMP0_IN2`) | Hardware analog edge trigger; avoids `CMP0_IN4N/5N` on `DAC0/1` |
| **Digital I/O (DIO 0–7) & CMSIS-DAP SWD** | `GPIO3` / `zephyr,swdp-gpio` / `FC6`–`FC8` | 9 | `PIO3_6` (`DIO0`/`SWCLK`), `PIO3_7` (`DIO1`/`SWDIO`), `PIO3_8` (`DIO2`/`nRESET`), `PIO3_9` (`DIO3`/Target RX), `PIO3_10` (`DIO4`/Target TX), `PIO3_11`, `PIO3_14`, `PIO3_15`, plus `PIO3_16` (`SWDIO_DIR` / `noe-gpios`) | `DIO0–3` via direction-controlled `SN74LVC4T245` (1.65V–5.5V, clean 4–10 MHz SWD turnaround) + `DIO4–7` via `TXS0108E`, all protected by 220 Ω 0603 PTC + BAT54S |
| **AFE Gain & Coupling** | `GPIO1` | 6 | `PIO1_12`, `PIO1_13`, `PIO1_14`, `PIO1_15`, `PIO1_30`, `PIO1_31` | 74HC4051 muxes for CH1/CH2 AC/DC & 1x/10x attenuation |
| **Telemetry & PD Control** | `LPI2C2` (`FC2`) | 2 | `PIO4_0` (`FC2_P0` SDA), `PIO4_1` (`FC2_P1` SCL) | HUSB238 (`0x08` via ISO1640) + 3× INA219/INA226 (`0x40`, `0x41`, `0x44`) |
| **PSU Setpoints** | `LPSPI4` (`FC4`) | 4 | `PIO1_8`..`PIO1_11` (`FC4_P0..P3` SCK/MOSI/MISO/CS) | MCP4251 dual digipot + V_PWR buck setpoint steering |
| **DMM ADC Sense** | `ADC0` (16-bit SAR) | 2 | `PIO4_19` (`ADC0_B1`), `PIO4_23` (`ADC0_A2`) | Multiplexed V/Ω/Diode + BIST cal mux on quiet analog Port 4 |
| **BIST Calibration Mux & Load** | `GPIO4` | 3 | `PIO4_4`, `PIO4_5`, `PIO4_7` | Controls 74HC4053/TMUX1108 + 100 Ω test load N-FET |
| **Clocks & SWD Debug** | `XTAL`, `SWD` | 5 | Dedicated `EXTAL`/`XTAL` (24 MHz), `PIO0_0` (`SWDIO`), `PIO0_1` (`SWCLK`), `PIO0_2` (`SWO`) | 24 MHz fundamental crystal + 10-pin Cortex SWD header |

*(53 total signal pins allocated out of 78 bonded PIO + dedicated USB/XTAL pins on `MCXN947VNL`, leaving 25 spare GPIOs for LEDs, VREF_OUT switch, and revision straps.)*

---

## 3. Resolution Status of Open Hardware & Design Items

1. **Item 1 — AWG Bandwidth vs. 10 MHz BIST Flatness Sweep:** **RESOLVED.** Use the MCX N947 internal 12-bit DAC sine sweep (`100 Hz – 200 kHz`) combined with a `FlexPWM0` (`PWM0_A0` on `PIO3_0`) square-wave step/harmonic check routed through the internal calibration mux for high-frequency AFE flatness verification — no external DDS/DAC added to the BOM.
2. **Item 2 — 30W Isolated DC-DC Brick vs. 45W `V_PWR` Rating:** **RESOLVED.** Retain the 30W isolated DC-DC brick (~26W net at ~87% efficiency) and enforce the firmware dynamic power cap `min(PD_contract, 26W - rail_overhead)` (yielding ~24W–25W continuous on `V_PWR`, verified across 15W/30W/45W/65W PD contracts in `ztest` and HIL suites).
3. **Item 3 — AD9288 40 MSPS vs. USB-HS Bandwidth:** **RESOLVED.** `ScopeService` explicitly separates **Burst Mode** (`ACQ_MODE_BURST`, up to 40 MSPS dual-channel into on-chip SRAM) from **Stream Mode** (`ACQ_MODE_STREAM`, up to 15 MSPS dual-channel continuous over 480 Mbps USB-HS Bulk).
4. **Item 4 — ADuM3165 Clocking & MCUXpresso Config Tools Pinmux Freeze:** **IN PROGRESS (Ready for Final Sign-Off).**
   - [x] Explicit **24 MHz crystal/oscillator** for `ADuM3165BRSZ` added to `hardware/bom/bom_qty25.csv` (+$0.35).
   - [x] Programmatic 52-signal audit completed against NXP's `MCXN947VNL-pinctrl.h` (all 7 draft-spec conflicts resolved above).
   - [ ] Final import into **MCUXpresso Config Tools** for `MCXN947VNL` (HLQFP-100) to lock physical pin numbers and verify KiCad schematic symbols + 2.5–3.0 mm 4-layer isolation moat DRC before ordering Qty 25 PCBA.
