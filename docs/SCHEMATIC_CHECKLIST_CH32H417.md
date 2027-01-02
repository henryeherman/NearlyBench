# NearlyBench Rev1 KiCad Schematic Capture & Pre-Layout Checklist (`WCH CH32H417QEU6` POR)

> **Plan of Record (POR):** **WCH `CH32H417QEU6`** (QFN-128, dual RISC-V QingKe V5F @ 480 MHz + V3F @ 120 MHz)
> **Target Qty 25 BOM:** **~\$30.00** ([`hardware/bom/bom_qty25.csv`](../hardware/bom/bom_qty25.csv)) — *external Class II 30W–65W USB-C PD wall brick is user-supplied and excluded from the BOM.*
> **Rev1 Scope ADC Architecture:** **Internal `20 MSPS` 10-bit `HSADC0` (`PC0`) + dual synchronized 12-bit `ADC1`/`ADC2` (`PA4–PA7`)** (already verified live on `nanoCH32H417` silicon). An external dual ADC (e.g., `AD9288BSTZ-40` or faster on the 32-bit `UHSIF` bus) is explicitly **deferred to Rev2/Pro** for simultaneous dual-channel `>10 MSPS/ch` streaming.
> **Legacy Archive:** Earlier NXP `MCX N947` 1.5 kV USB-isolated BOM and pinout are preserved in [`hardware/bom/bom_mcxn947_legacy.csv`](../hardware/bom/bom_mcxn947_legacy.csv) and [`docs/PINOUT_MCXN947.md`](PINOUT_MCXN947.md).

Use this checklist as a hard gate before freezing the Rev1 KiCad schematic and starting 4-layer PCB routing (`~140 × 95 mm`, `Sig / GND / PWR / Sig`).

---

## 1. MCU Core, Clocks, Flash & Preserved SWD (`U1`: `CH32H417QEU6`)

- [ ] **HSE Crystal = `25 MHz ±50 ppm` (NOT 24 MHz!):** Verify `X2` on `XI`/`XO` is **`25.000 MHz`** (`±50 ppm` or better, with matched load capacitors) — mandatory for the `CH32H417` integrated 100M Ethernet PHY reference (`HSE_VALUE = 25000000`) and 480 MHz V5F / USBSS PLL. *(Legacy 24 MHz crystal belonged to MCX N947 / ADuM3165.)*
- [ ] **Dedicated Low-Noise Analog Rail (`3.3VA` / `VDDA` & `VREFP`) — `SI-01` Mitigation:** Do **not** short `VDD_3.3A` (`VDDA`) or `VREFP` directly to noisy digital `3V3` with `0 Ω` jumpers (root cause of `SI-01` on `nanoCH32H417`). Feed `VDD_3.3A` from a dedicated ultra-low-noise LDO (`LP5907-3.3` or `TPS7A2033`) + `BLM18PG121SN1` ferrite bead + local `10 µF + 100 nF + 1 nF` at `VDD_3.3A`/`VSSA`; filter `VREFP` cleanly (`REF3033` or RC-filtered `3.3VA`).
- [ ] **Preserved `2×4` `J_PROG` (DNP / Unpopulated) Self-Hosting (`NB-Programs-NB`) Footprint (`PB8`/`PB9` + `NRST`/`BOOT0`/`USART1`):**
  - Lay out an **unpopulated (DNP, \$0 BOM)** 8-pin (`2×4`) pogo-pad / press-fit footprint (`Pin 1: PB8/SWCLK`, `Pin 2: PB9/SWDIO`, `Pin 3: NRST`, `Pin 4: BOOT0` with **`10 kΩ` pull-down to GND**, `Pin 5: PA10/USART1_RX`, `Pin 6: PA9/USART1_TX`, `Pin 7: 3V3_SENSE` via `1 kΩ`, `Pin 8: GND`) so **any working NearlyBench can program, unbrick, and run automated EOL BIST on another NearlyBench** via a pogo clip / press-fit header from its rear `DIO 0–5` port (`WCH-LinkE` / `wlink` also connects directly to Pins 1/2/3/8). See [`docs/SELF_HOSTING_PROGRAMMER.md`](SELF_HOSTING_PROGRAMMER.md).
  - Keep `USBHS` (`USB 2.0` D+/D- muxed onto `PB8`/`PB9`) **unconnected** on `USB1` — run **`USBSS`-only (5 Gbps SuperSpeed)** so SWD is never hijacked or shorted by USB traffic.
- [ ] **8 MB `W25Q64JVSSIQ` QSPI NOR Flash (MSC Staging + OTP FRU & Factory Cal):** Connect to `CH32H417` QSPI pins (`PB2`, `PB6`, `PF6–PF9`) with `10 kΩ` pull-up on `CS#`, `WP#`, and `HOLD#` for USB MSC drag-and-drop firmware staging, MCUboot backup, offline waveform storage, and chip-erase-proof **Board FRU (Security Reg #1 `0x1000`: Serial Number, HW rev, batch, MAC/UID, CRC-32)** + **Factory Golden Calibration Baseline (Security Reg #2 `0x2000`)**.
- [ ] **Unpopulated (DNP, \$0.00 BOM) SPI-Mode MicroSD Slot (`J_SD`) for Master Auto-Flasher & Offline Logging:**
  - Lay out a DNP push-push microSD holder footprint (`TF-01A` / LCSC `C91145`, ~\$0.35 hand-soldered only on the Master Auto-Flasher unit or "Pro" logger boards) wired in **SPI mode on existing `SPI3`** (`PC10` `SCK` w/ `22 Ω` series near `U1`, `PC11` `MISO`, `PC12` `MOSI`) + **`PE15` (`CS_SD#`)** + **`PC13` (`SD_CD#`)** — **do NOT use 4-bit `SDMMC` (`PC8–PC12`/`PD2`) or `SDIO` (`PB10–PB11`/`PE8–PE11`)**, which collide with `UHSIF` and `DIO2`!
  - Mark `J_SD`, its `10 kΩ` pull-ups (`MISO`/`CS_SD#`/`SD_CD#`), and local `10 µF + 100 nF` decoupling caps **DNP** so student units pay \$0 BOM and incur negligible stub capacitance on `SPI3`. See [`docs/SELF_HOSTING_PROGRAMMER.md`](SELF_HOSTING_PROGRAMMER.md) Section 5.
- [x] **`VIO18` Shorted to `3V3_DIG` (`VDDIO`) via `R216` (`0 Ω`) & Firmware LDO Disable:** Per `CH32H417DS0.PDF` V1.9 Section 1.4.45 & `CH32H417RM.PDF` V1.8 p. 15 Note 1, **57 GPIOs** (including `PC0` `HSADC0`, `SPI3`, `DIO0–7`, `I2C4` `PF12`/`PF13`, `UHSIF`) are powered by `VIO18` (defaults to `1.8 V` at power-on!). Short Pins 63/81/105 (`VIO18`) directly to `3V3_DIG` via populated `R216` (`0 Ω 0603`) + `2.2 µF + 3× 100 nF` decoupling, and disable the internal `VIO18` LDO in `SystemInit()` (`PWR_CTLR.VIO_SW_CR=1, VSEL_VIO18=111b`).
- [x] **Decoupling & Exposed Pad:** Place `10 µF + 100 nF` at main `VDD33` (Pin 16) and main `VDDIO` (Pin 64), `2.2 µF + 100 nF` at main `VDDK` (Pin 11), `VDD12A` (Pin 125), and `VIO18` (Pin 63), plus `100 nF` `<2 mm` from every remaining `VDDIO`/`VDD33`/`VDD33A`/`VREFP`/`VBAT`/`VDDK`/`VIO18` pin; stitch the QFN-128 `9.0 × 9.0 mm` EP thermal pad with a `4×4` via array and ~55% windowed stencil paste mask to L2 `GND`.

---

## 2. `USB1` SuperSpeed (5 Gbps) Data Port & Pin 1 `VBUS` Safety Rule

- [ ] **90 Ω ±10% Differential Routing (`USBSS`):**
  - Route `SSTX_P`/`SSTX_N` (pins 124/123) and `SSRX_P`/`SSRX_N` (pins 127/126) as tightly coupled **`90 Ω ±10%`** differential pairs over a continuous, unbroken L2 `GND` reference plane.
  - Match intra-pair skew `<0.15 mm` (`<5 mil`); minimize layer transitions (place paired `GND` return vias adjacent to any differential via pair); keep ESD diode stubs `<1.5 mm` using flow-through ultra-low-capacitance (`<0.3 pF`) SuperSpeed ESD arrays.
- [ ] **Mandatory TX AC-Coupling Capacitors:** Place `100 nF` (`0402` X7R) series AC-coupling capacitors on `SSTX_P` and `SSTX_N` close to the `USB1` receptacle (matching `C39`/`C40` on `nanoCH32H417`).
- [ ] **Pin 1 `VBUS` Safety Rule (Zero Host Back-Feed):**
  - **Never** tie `USB1` `VBUS` directly to the `J3` PD `VBUS` rail or board `5V` rail (critical hazard observed on `nanoCH32H417` with USB-A↔USB-A SuperSpeed cables and when `J3` negotiates 15V–20V PD!).
  - Gate `USB1` `VBUS` through an ideal-diode / reverse-blocking ORing path (`VBUS_SENSE` divider to MCU + reverse-blocking P-FET/Schottky to `5V_LOGIC` only when `J3` is unplugged) so:
    1. Connecting `J3` (PD wall brick) + `USB1` (laptop) never back-feeds power into the laptop USB port.
    2. Running laptop-only on `USB1` (5V/500 mA–900 mA) cleanly powers logic/Scope/DMM/DIO/DAP in `POWER_MODE_USB_5V_REDUCED` while locking out high-power `V_PWR`.

---

## 3. `J3` Power-Only USB-C PD 3.1 + PPS Sink (`U105` `HUSB238A`) + Surge & Soft-Start

- [x] **Dedicated Hardware PD 3.1 + PPS Sink Controller (`U105`: `HUSB238A-BB001-QN16R`, `C24833806`):**
  - Route `J3` `CC1`/`CC2` directly to `U105` (`25 V` VBUS-to-CC fault tolerant, integrated `5.1 kΩ` dead-battery `Rd`, autonomous PPS keep-alive).
  - Control over shared **`I2C4` (`PF12` `AF2` `SCL`, `PF13` `AF2` `SDA`, addr `0x42` via `R123 = 900 kΩ`)** + active-LOW **`PB3` (`USB_PD_INT_N`, `10 kΩ` PU)**; `PB4` is freed as a spare GPIO.
  - `U105.GATE` drives `Q101` (`AO3401A` w/ `BZT52C10` 10 V Vgs clamp) for hardware UVP/OVP & soft-start; decouple `U105.VDD` (internal LDO) with `1 µF` to `GND`.
- [ ] **`SMBJ24CA` Surge Clamp & `AO3401A` Soft-Start:**
  - Place `SMBJ24CA` (bidirectional 24V TVS) immediately at `J3` `VBUS` entry (`<5 mm` from connector) to clamp hot-plug inductive cable ringing.
  - Follow with an `AO3401A` (or 30V/4A P-FET rated for `Vds ≥ 30V`, `Vgs` clamped with `12V` Zener + `100 kΩ` / `100 nF` RC gate network) soft-start switch to limit bulk capacitor inrush current (`<500 mA` peak) per USB-C PD spec.
- [ ] **Floating Operation Note (Excluded Brick):** Document on the schematic & rear FR4 end-plate silkscreen: *"Power via Class II (double-insulated, 2-prong) 30W–65W USB-C PD wall brick on `J3` + Ethernet on `J11` for 1.5 kVrms floating measurements."*
- [ ] **`VBUS_5V` (`USB1`) & `VBUS_PD` (`J3`) 11:1 ADC Sense Dividers (`PC4`/`PC5`):**
  - Place matched `100 kΩ / 10 kΩ` (`1%`, `0402`) dividers + `100 nF` filter caps from `USB1` `VBUS` → **`PC4`** and `J3` `VBUS` → **`PC5`** (`20 V → 1.82 V`, safe up to `36 V`) to independently verify negotiated PD tier (`5/9/12/15/20 V`), select `POWER_MODE_USB_5V_REDUCED`, and measure cable/charger voltage sag under the `10 Ω` BIST pulse.

---

## 4. `J11` `HR911105A` 1.5 kV Isolated 10/100M Ethernet (`PF0`/`PF2` LEDs)

- [ ] **Differential Pair & Termination Network:**
  - Route `MDIT_P`/`MDIT_N` (pins 15/14) and `MDIR_P`/`MDIR_N` (pins 13/12) as **`100 Ω ±10%`** differential pairs directly outward/left toward `J11` (`HR911105A`).
  - Place `49.9 Ω 1%` termination resistors and center-tap `100 nF` bypass capacitors tightly at `J11` transformer primary pins; place the `1 nF / 2 kV` Bob Smith isolation capacitor on the cable-side shield/common termination.
- [ ] **1.5 kV Isolation Boundary around `J11`:**
  - Maintain a clean **`≥2.5 mm`** copper keepout across all 4 PCB layers between the RJ45 cable-side (`CHASSIS/MAG_SEC`) pins/shield and board `GND`. Do **not** bridge `J11` metal shell directly to `GND` (couple only via `1 nF / 2 kV` safety cap or leave isolated on FR4 rear end-plate).
- [ ] **PHY Status LEDs (`PE2`/`PE3` SW-Driven to Preserve `UHSIF`):**
  - **Pin Conflict Catch (Audited in [`docs/PINOUT_CH32H417.md`](PINOUT_CH32H417.md)):** On `nanoCH32H417`, `J11` Ethernet hardware LEDs sit on `PF0`/`PF2`, which are hard-wired **`UHSIF` 16-bit data pins (`DATA[6]`/`DATA[8]`)**!
  - On Rev1 PCB, connect `HR911105A` Link/Activity LEDs to free GPIOs **`PE2`/`PE3`** (with `1 kΩ` series resistors to `3V3`, toggled in `ch32h417_eth.c`'s existing PHY poll loop) so `PF0–PF2` remain 100% unloaded for `125 MHz` `UHSIF` expansion on `J_EXT_ADC`.
- [ ] **`SI-01` Analog Separation Check:** Keep `MDIT±`/`MDIR±` traces physically routed **away** from `PC0` (`HSADC0`) and `VREFP`; place stitched L1 `GND` guard traces between the Ethernet edge (pins 12–15) and `PC0–PC3` (see [`docs/HARDWARE_DIAGRAMS.md`](HARDWARE_DIAGRAMS.md) Section 4).

---

## 5. Programmable Power Rails (`V_PWR`, `V+`, `V-`) & Reverse-Bias Protection

- [x] **`V_PWR` (0.8V–18V @ up to 3A) `LM5050MK-1` Ideal-Diode Reverse-Bias Protection:**
  - Place an **`LM5050MKX-1/NOPB`** (`C473393`, `TSOT-23-6`) ideal-diode controller powered on `VS` (Pin 1) from `VBUS_MAIN` (`9–20 V`) driving a single **`AO3404A`** (`±20 Vgs`, `30 V / 5.8 A`) N-FET (`S = V_PWR_BUCK`, `D = V_PWR_ISO`) — operates down to `0.8–1.0 V` with `<20 mV` drop (replaces `LM74700-Q1`, which had a `3.9 V` startup floor and didn't support back-to-back FETs).
  - Purpose: blocks 100% of reverse current when a student connects an external battery, charged bulk cap, or higher-voltage supply to `V_PWR` (even when `V_PWR` is disabled or unpowered!).
- [x] **`-12V_ANA` (`U604` `TPS5430DDAR` `SLVA257`) Input Bypass & 60 V Diode:**
  - Place `C624` (`10 µF 50V`) + `C625` (`100 nF 50V`) `<1 mm` directly across `U604.VIN` (Pin 7) ↔ `U604.GND` (`-12V_ANA`, Pin 6) per TI `SLVA257` & `tps5430.pdf` p. 3, and use a `60 V / 3 A` Schottky (`B360A`, `C94193`) for `28 V` headroom above `20 V + 12 V = 32 V`.
- [x] **Bipolar `V+`/`V-` Cold-Boot `0.00 V` Safety Mute (`PB4` `V_BIP_MUTE`):**
  - Clamp `U605.1IN+` to `GND` via `Q605` (`2N7002`) with `R637` (`100 kΩ` PU to `3V3_DIG`) so `MCP4251` mid-scale POR (`1.25 V`) never outputs `±5.0 V` onto student circuits at reset; firmware sets `P1W` then drives `PB4 = LOW` to enable `V+`/`V-`. Note: `OPA2544T` metal tab is internally connected to **`V-` (`-12V_ANA`)** — **insulating silicone thermal pad + bushing mandatory!**
- [ ] **Rail Output TVS Clamps (`SMBJ18CA` & `SMBJ12CA`):**
  - Place **`SMBJ18CA`** on the `V_PWR` banana output (clamping external inductive kickback / >18V student faults).
  - Place **`SMBJ12CA`** on both `V+` (`0..+10V`) and `V-` (`0..-10V`) banana outputs before the `OPA2544T` linear foldback stage.
- [ ] **High-Side Telemetry (`3× INA219/INA226`) & Digipot Steering (`MCP4251`):**
  - Verify distinct I2C addresses on `V+`, `V-`, and `V_PWR` `INA219`/`INA226` monitors (`0x40`, `0x41`, `0x44`) with Kelvin-routed shunt sense pairs (`0.1 Ω 1%` on `V+`/`V-`, `0.05 Ω 1%` on `V_PWR`).
  - Confirm `V_PWR` buck feedback divider + `MCP4251` defaults to a **safe low output voltage (`≤1.2 V`)** at cold boot before MCU initialization.
- [ ] **Thermal Pad Coupling to Extruded Aluminum Enclosure & `TMP102`/`LM75A` Sensor:**
  - Place `OPA2544T` (`V+`/`V-` linear stage, up to ~3–4W worst-case dissipation during short-circuit foldback) and the `V_PWR` 3A buck + inductor along a clear top-side thermal zone with exposed copper/thermal vias sized for **`1–2 mm` electrically insulating silicone thermal pads** pressed firmly against the extruded aluminum enclosure wall/ceiling.
  - Place a **`TMP102` or `LM75A`** I2C temperature sensor (`0x48`, sharing the `INA219`/`INA226` I2C bus — 0 extra pins) `<5 mm` from `OPA2544T` / `V_PWR` for real closed-loop thermal derating (`>70 °C` throttle, `>85 °C` cutoff) and EOL missing-thermal-pad soak detection.
- [ ] **Switched BIST Pulse Dummy Loads (`PE0` `100 Ω`, `PE1` `10 Ω` w/ Hardware RC Pulse Guard):**
  - `V+`/`V-` dummy load: `100 Ω` (`0.5W` `1206`) switched by `2N7002` on **`PE0`** (`50 mA` @ `5.0 V` = `0.25 W`) to verify closed-loop `INA219` shunt & regulation under load.
  - `V_PWR` high-current pulse load: `10 Ω` (`2W` `2512` pulse-rated) switched by `AO3400A` on **`PE1`** through a **mandatory AC-coupled hardware RC one-shot (`1 µF` + `47 kΩ` to GND, max ~30–50 ms hardware pulse)** — pulsed strictly at `V_PWR = 5.0 V` (`0.50 A`, `~50 mJ` per 20 ms pulse) so a firmware crash or SWD breakpoint can **never** latch `10 Ω` on continuously!

---

## 6. Scope, AWG & DMM Analog Front-End (`Rev1` Internal ADC Architecture)

- [ ] **Rev1 Locked ADC Routing (No External `AD9288` on Rev1):**
  - Route buffered CH1/CH2 signals into `CH32H417` internal **`ADC1`/`ADC2`** (`PA6`/`PA7`, 12-bit simultaneous DMA) and **`HSADC0`** (`PC0`, 10-bit 20 MSPS burst DMA) via a tight charge-bucket anti-aliasing RC (`22–47 Ω + 47–100 pF` C0G `<3 mm` from QFN-128 pins).
  - Keep `PA4`/`PA5` (`DAC1`/`DAC2`) routed to both the AWG reconstruction filters and internal ADC loopback capability. *(External `AD9288BSTZ-40` or higher-speed ADC via 32-bit `UHSIF` is reserved for Rev2/Pro.)*
- [ ] **Post-Buffer `74HC4051` Mux Placement on Scope AFE:**
  - Place the `1 MΩ || 15 pF` ±15V-tolerant resistive divider + `BAT54S` clamp **directly into the `OPA2350UA` high-impedance unity-gain buffer first**.
  - Place the **`74HC4051D`** coupling/attenuation mux **strictly post-buffer (low-impedance output side of `OPA2350`)** so mux `R_on` (`~60–100 Ω`) and stray capacitance (`~10 pF`) never load the `1 MΩ` probe node or distort 10× probe compensation (validated in `make spice-test`).
- [ ] **AWG ≥1W `50 Ω` Output Termination:**
  - Follow each `LMH6643MA` AWG line driver with a **`50 Ω` resistor rated `≥1W`** (single `2512` 1W or `2× 100 Ω` `1206` 0.5W in parallel) so a student shorting AWG1/AWG2 continuously to `GND` or `±15V` cannot smoke the termination resistor (verified in PySpice `test_analog_circuits.py`).
- [ ] **DMM ±30V Protection & Excitation `BAT54S` Negative Clamp:**
  - Include the `220 Ω` `0603` resettable PTC + blocking diode on the DMM Ω-mode current excitation rail AND the **`BAT54S` negative-voltage clamp** directly on the DMM sense/excitation node so applying `-30V` in Ω mode clamps cleanly above `-0.4 V` at `PA3` (`ADC` input) without reverse-biasing the excitation source or MCU ESD diode.
- [ ] **8:1 BIST & Self-Calibration Mux (`74HC4051D`/`TMUX1108`), 3-Decade DMM Cal Resistors & Fast-Edge Step Injection (`PA8`):**
  - Upgrade the internal calibration mux to an **8:1 analog mux (`74HC4051D` or `TMUX1108`)** routing: (0) `GND`, (1) `2.500V` (`REF3025AIDBZR`), (2) **`100 Ω ±0.1%`** (catches `220 Ω` PTC / mux `R_on` drift), (3) **`10.00 kΩ ±0.1%`** (mid-range Ohm slope), (4) **`100 kΩ ±0.1%`** (catches flux / `BAT54S` leakage), (5) `AWG1/2` loopback, (6) `PSU` / `VREF_OUT` sense tap, and (7) **`PA8` (`TIM1_CH1`) fast-edge CMOS step** via `1 kΩ` / `1.0 Vpp` divider (verifies `15 pF/135 pF` Scope AFE 1×/10× compensation and `20 MSPS` `HSADC0` step settling via `rise_time_ms` & `deriv_ch1`). Keep `PA8` driven LOW/idle outside BIST! See [`docs/SELF_TEST_AND_CALIBRATION.md`](SELF_TEST_AND_CALIBRATION.md) for the complete self-test architecture.

---

## 7. Protected Digital I/O (`DIO 0–7`: `8× SN74LVC1T45DBVR` + Switchable Pull-Ups)

- [ ] **`8× SN74LVC1T45DBVR` (`C7843`) Per-Pin Direction & `I_off` Tri-State Control:**
  - Use **`8× SN74LVC1T45DBVR`** (`SOT-23-6`, `1.65V–5.5V`, 420 Mbps, 349k in stock on JLCPCB — replaces both legacy `TXS0108E` and non-existent `SN74LVC4T245`, since TI's `SN74AVC4T245` is only `3.6V` max!) covering `DIO 0–7` with `VCCA = 3.3V` and `VCCB = VREF_OUT` (`1.8V / 3.3V / 5.0V` MCU-switched).
  - Route true per-pin direction control **`DIR0..7`** (`PE4`, `PE5`/`SWDIO_DIR`, `PF10`, `PF11`, `PB15`, `PB7`, `PF14`, `PE8`) with `100 kΩ` pull-downs so every pin defaults safely to input (`B→A`) at reset while enabling full-duplex UART (`DIO 4/5`), SPI (`SCK/MOSI/MISO`), and 4–10 MHz **CMSIS-DAP v2 / WCH RV-SWD** turnaround (`DIO 1`).
  - For zero-wire **A-side PU/PD/Walking-1/0 BIST** (`RunGpioBist()`), switch `VREF_OUT = 0V` (with a bleed pull-down) so all 8 `SN74LVC1T45DBVR` devices enter automatic **`I_off` High-Z** isolation on both A and B sides!
- [ ] **Switchable B-Side `4.7 kΩ` Pull-Ups & `100 kΩ` Pull-Downs:**
  - Place `100 kΩ` weak pull-down resistors on all 8 B-side lines (`DIO 0–7`) plus a P-FET (`AO3401A`) gated bank of **`8× 4.7 kΩ`** pull-ups to `VREF_OUT`.
  - Dual purpose: provides authentic **Bus Pirate `P` command** switchable I2C/1-Wire pull-ups AND enables 100% zero-wire end-to-end **B-side open-PTC / solder-bridge BIST** (verified in `test_gpio_bist_clean_stuck_bridge_tristate_and_level_shifter`).
- [ ] **Student-Proof Fault Protection:**
  - Place **`8× 220 Ω` (`0603`) resettable PTC polyfuses** + **`4× BAT54S`** dual Schottky clamps (to `VREF_OUT` / `GND`) between the `SN74LVC4T245` B-side pins and the `2×6` rear shrouded header.

---

## 8. Mechanical, Connector Partitioning & Pre-Tapeout Verification

- [ ] **Front Panel (Analog):** 4× right-angle BNC (`CH1`, `CH2`, `AWG1`, `AWG2`, `~15–19 mm` pitch) + 5× 4 mm shrouded banana jacks (`V+`, `V-`, `V_PWR`, `GND`, `DMM`).
- [ ] **Rear Panel (Digital & Power):** `USB1` (USB 3.0 Type-C data), `J3` (power-only USB-C PD sink), `J11` (`HR911105A` 1.5 kV RJ45 Ethernet), `2×6` `0.1"` shrouded `DIO 0–7` header (Logic Analyzer / Bus Pirate / CMSIS-DAP SWD), plus internal/service DNP `J_PROG` (`2×4` staggered friction-lock) and rear-edge DNP `J_SD` microSD slot (matching rear FR4 end-plate slot cutout only on the Master Auto-Flasher unit so student enclosures remain sealed).
- [ ] **Enclosure Grounding:** Tie the extruded aluminum case to board `GND` at a single clean mounting point; maintain `≥2.5 mm` clearance around the `J11` RJ45 metal shield cutout in the rear FR4 end-plate so the 1.5 kV Ethernet isolation barrier is never bypassed by the chassis.
- [ ] **DNP `J_EXT_ADC` 50-Mil (`1.27 mm`) 28-Pin (`2×14`) External ADC Expansion Header (`\$0` BOM for Rev2):**
  - Place an unpopulated **50-mil (`1.27 mm` pitch) `2×14`** header (or `2×15` 30-pin with `+3.3V_A`/`GND`) routing the audited conflict-free 16-bit `UHSIF` slice **`{PD10–PD15, PF0–PF2, PC6–PC9, PA13–PA15}`** (`DATA[0..15]`), **`PD9`** (`CLKREMAP3` `UHSIF_CLK` / `ADC_CLK_OUT` — **never `PC0`/`CLKREMAP1`**!), `UHSIF_WR_RDY` (`PINREMAP0`), `SPI3` (`PC10`/`PC12`/`PE11`), `+3.3V_D`, and ≥4 interleaved `GND` pins (see full pinout & conflict audit in [`docs/PINOUT_CH32H417.md`](PINOUT_CH32H417.md)).
  - Place a **`22–33 Ω` series damping resistor footprint** on `PD9` (`ADC_CLK_OUT`) near `U1`.
  - Tap `CH1_BUF_TAP` / `CH2_BUF_TAP` (Pins 27–28) from post-`OPA2350` unity buffers through **DNP `0 Ω` jumpers `<2 mm` from `OPA2350`** so Rev1 sees zero stub capacitance.
  - **Verified 129-Pin Audit Complete:** `UHSIF_PORT16..31` = `DATA[0..15]` (`PD10–15, PF0–2, PC6–9, PA13–15`), `PD9` = `UHSIF_CLK` (`CLK_RM=11`), `PB10` = `UHSIF_PORT11` (`RDNE`), and `I2C4` = `PF12`/`PF13` (`AF2`, `UHSIF_PORT0/1=NC`) are all verified against `CH32H417DS0.PDF` V1.9 & `UHSIF Manual V1.0`; note `PC6` requires `SWPMI->OR |= SWPMI_SWP_TBYP` in Rev2 firmware.
- [ ] **Pre-Freeze Bench Gate:** Run `SI_BURSTS=50 SI_STRICT=1 make verify-si-hsadc` with `PA4 → 100 Ω → PC0` to verify `SI-01` drops below `<2 LSB` (`<7 mVpp`) at low source impedance before freezing the KiCad layout.
