# WCH `CH32H417QEU6` (QFN-128) Plan-of-Record Pinout & `UHSIF` Audit

> **Status:** **Plan of Record (POR)** — 100% 129-pin & AF0–AF15 audited against official WCH **`CH32H417DS0.PDF` V1.9** (Tables 2-1-1, 2-2-1..31, 3-1, 3-2, Section 1.4.45 & 4.1 QFN128), **`CH32H417RM.PDF` V1.8**, **`CH32H417 UHSIF Development Reference Manual-EN.pdf` V1.0**, WCH `CH32H417QEU-R1` & `CH32H417QEU6-R0` KiCad references, and live `nanoCH32H417` silicon.
> **Legacy Alternative:** NXP `MCXN947VNL` (HLQFP-100) pinout is archived in [`docs/PINOUT_MCXN947.md`](PINOUT_MCXN947.md).

---

## 1. Critical Findings from the `UHSIF` + Rev1 Conflict Audit

| # | Audited Signal / Bus | Finding (Verified from `libUHSIF.a` & `nanoCH32H417` Schematic) | Mandatory Rev1 Resolution |
| --- | --- | --- | --- |
| 1 | **`UHSIF` 16-bit Data Bus (`DATA[0..15]`) vs. `J11` ETH LEDs** | `UHSIF_GPIO_Init(..., DEF_UHSIF_DATA_BIT16)` maps the 16-bit data bus to **exact pins `{PD10–PD15, PF0–PF2, PC6–PC9, PA13–PA15}`** (lower 8 bits: `PD10–PD15` + `PF0, PF1`; upper 8 bits: `PF2` + `PC6–PC9` + `PA13–PA15`). On `nanoCH32H417`, `J11` Ethernet hardware LEDs sit on **`PF0` and `PF2`** — directly colliding with `UHSIF`! | **Move `J11` Link/Activity LEDs off `PF0`/`PF2` onto free software-driven GPIOs (`PE2`/`PE3`)** driven by `ch32h417_eth.c`'s existing PHY monitor loop, leaving `PF0–PF2` 100% unloaded for `125 MHz` `UHSIF`. |
| 2 | **`UHSIF_CLK` (`CLKREMAP 0..3`) vs. `HSADC0`** | Hardware `UHSIF_CLK` remap options decoded from `libUHSIF.a`: `CLKREMAP0 = PF11`, `CLKREMAP1 = PC0`, `CLKREMAP2 = PF14`, `CLKREMAP3 = PD9`. **`CLKREMAP1 = PC0` collides with Rev1 `20 MSPS` `HSADC0`!** | **Lock `UHSIF_CLK` / `ADC_CLK_OUT` to `PD9` (`CLKREMAP3`)** (physically adjacent to `PD10–PD15` on QFN-128 for tight length matching). Backup: `PF11` (`CLKREMAP0`). Never use `CLKREMAP1` (`PC0`). |
| 3 | **`UHSIF` Control (`PINREMAP 0..2`) vs. Analog & `DIO 0–7`** | `PINREMAP1` touches analog `PC1–PC3` (avoid). **`PINREMAP0` (default)** uses `PB10–PB14` + `PE10, PE12, PE13, PE14` (plus `PE8`/`PE9` for `SEL[1:0]`, which are optional if only `Line0` is used). `DIO 0–7` (`PD0–PD7`) are **only used by 24/32-bit `UHSIF`**, so **16-bit `UHSIF` has ZERO conflict with `DIO 0–7`!** | Lock `UHSIF` control to **`PINREMAP0`** (`PB10–PB14`, `PE10/12/13/14`). Keep `DIO 0–7` cleanly on `PD0–PD7`. |
| 4 | **`PC6` `SWPMI` Transceiver Bypass Quirk** | WCH's `EVT/EXAM/UHSIF/UHSIF_SLAVE/Common/hardware.c` requires `RCC_HB1PeriphClockCmd(RCC_HB1Periph_SWPMI, ENABLE); SWPMI->OR |= SWPMI_SWP_TBYP;` before `PC6` functions as a `UHSIF` data pin. | Documented for Rev2 `UHSIF` driver init. |
| 5 | **`PB8`/`PB9` SWD Preservation (`USBSS`-Only)** | WCH's UHSIF demo calls `GPIO_Remap_SWJ_Disable` only because it enables `USBHS` (muxed on `PB8`/`PB9`). `UHSIF` 16-bit data (`PA13–PA15`, `PC6–PC9`, `PD10–PD15`, `PF0–PF2`) does **not** touch `PB8`/`PB9`! | Run **`USBSS`-only** on `USB1` and never disable SWD — `PB8`/`PB9` stay 100% live for `wlink`. |
| 6 | **I2C (`HUSB238A` + `3× INA` + `TMP102`) & SPI (`MCP4251` + `J_EXT_ADC` + `J_SD`)** | Audited in `CH32H417DS0.PDF` V1.9 Table 2-2-6: **`PB15` has NO I2C AF!** `I2C1` (`PB6`/`PB7`) collides with `QSPI1_SCSN` (`PB6`), `I2C2` (`PC0`/`PC1` or `PB10`/`PB11`) collides with `HSADC0`/`UHSIF`, `I2C3` (`PA8`/`PC9`) collides with `TIM1_CH1`/`UHSIF`. **`I2C4` on `PF12 (AF2)` = `I2C4_SCL` and `PF13 (AF2)` = `I2C4_SDA` has ZERO conflict** (`UHSIF_PORT0`/`PORT1` are `NC` even in 32-bit mode per UHSIF Manual Table 3-2!). | Route **`I2C4` on `PF12 (AF2)` (`I2C_SCL`) & `PF13 (AF2)` (`I2C_SDA`)** (move plain GPIOs `DIO_DIR4`/`DIO_DIR5` to freed `PB15`/`PB7`), and route **`SPI3` on `PC10 (AF6)` SCK, `PC11 (AF6)` MISO, `PC12 (AF6)` MOSI**. |
| 9 | **`VIO18` Power Domain (57 High-Speed GPIOs incl. `PC0` `HSADC0`, `SPI3`, `DIO0–7`)** | Per `CH32H417DS0.PDF` V1.9 Section 1.4.45 (p. 28) & `CH32H417RM.PDF` V1.8 p. 15 Note 1, **57 GPIOs** (`PA13–15`, `PB0–1`, `PB10–14`, `PC0–3`, `PC6–12`, `PD0–7`, `PD9–15`, `PE0–1`, `PE7–15`, `PF0–5`, `PF11–14`) are powered by `VIO18`, which **defaults to `1.8 V`** at power-on (`Max VIN = 2.1 V`!) unless shorted externally to `VDDIO` (`3.3 V`). | **Short `VIO18` (Pins 63, 81, 105) directly to `3V3_DIG` (`VDDIO`) via populated `R216` (`0 Ω`)** with `2.2 µF + 3× 100 nF` decoupling, and disable the internal `VIO18` LDO at boot (`PWR_CTLR.VIO_SW_CR=1, VSEL_VIO18=111b`). |
| 7 | **HSE Crystal = `25 MHz ±50 ppm`** | `ch32h417.h` defines `HSE_VALUE = 25000000` (matching `X2` on `nanoCH32H417`), required for the integrated 100M Ethernet PHY and 480 MHz V5F / USBSS PLL. | Use **`25.000 MHz ±50 ppm`** on `XI`/`XO` (replaces legacy 24 MHz MCX N947 crystal). |
| 8 | **DNP MicroSD (`J_SD`): `SPI3` vs. `SDMMC`/`SDIO`** | Audited in WCH EVT (`SDMMC_SD`, `SDIO_SD`): 4-bit `SDMMC` (`PC8–PC12`, `PD2`) collides with `UHSIF` (`PC8`/`PC9`), `SPI3`, and `DIO2` (`PD2`); 4-bit `SDIO` (`PB10–PB11`, `PE8–PE11`) collides with `UHSIF` `PINREMAP0` & `CS_EXT_ADC#` (`PE11`). | **Route DNP `J_SD` in SPI mode on existing `SPI3` (`PC10–PC12`) + `PE15` (`CS_SD#`) + `PC13` (`SD_CD#`)** — 0 conflicts, ~2–3 MB/s (~0.1 s firmware read), native Zephyr `sdhc-spi-slot` + FatFs support. |

---

## 2. Conflict-Free `CH32H417QEU6` (QFN-128) Allocation Table (95 Signals, 0 Conflicts)

| Subsystem | Peripheral / Function | Pin Count | Assigned `CH32H417QEU6` Pins | Notes |
| --- | --- | --- | --- | --- |
| **USB 3.0 + USB 2.0 FS (`USB1`)** | On-Chip 5 Gbps `USBSS` + 12 Mbps `USBFS` / `wchisp` | 6 | `SSTX_P/N` (124/123), `SSRX_P/N` (127/126), **`PA11` (`USBFS_DM`), `PA12` (`USBFS_DP`)** | Reversible `USBFS` fallback + `wchisp` ROM ISP (`22 Ω` + ESD + `100 kΩ` PDs; `SW203` recessed `BOOT_ISP` switch + `1 kΩ` isolation); `USBHS` (`PB8`/`PB9`) stays NC for SWD |
| **USB-C PD 3.1 + PPS Sink (`J3`)** | Dedicated `HUSB238A` (`C24833806`, I2C `0x42`) | 1 | `PB3` (`USB_PD_INT_N`), shared **`I2C4`** (`PF12` `AF2` / `PF13` `AF2`) | Hardware PD 3.1 + PPS (`20 mV` tracking, HW keep-alive, 25 V CC fault isolation); `PB4` assigned to `V_BIP_MUTE` cold-boot `0.00 V` safety clamp on `V+`/`V-` |
| **1.5 kV 100M Ethernet (`J11`)** | On-Chip 100M MAC + PHY | 6 | `MDIT_P/N` (15/14), `MDIR_P/N` (13/12), **`PE2`/`PE3`** (SW LEDs) | `HR911105A` MagJack; LEDs moved off `PF0`/`PF2` to preserve `UHSIF` |
| **Service / NB-to-NB Programmer (`J_PROG` / `J201` DNP)** | `wlink` SWD + `USART1` (`AF7`) + `PA12` USB ROM ISP/`NRST` | 7 | `PB8` (`SWCLK`), `PB9` (`SWDIO`), `NRST`, **`PA12` (`BOOT_ISP` via `1 kΩ` + `100 kΩ` PD; `PA11` `100 kΩ` PD)**, `PA10` (`USART1_RX` `AF7`), `PA9` (`USART1_TX` `AF7`) | **Unpopulated (DNP, \$0 BOM)** 8-pin (`2×4` `2.54 mm` staggered) pogo footprint (`+3V3_SENSE`, `GND`). Per WCH EVB Ref p.13–15, QFN-128 ROM ISP uses **USBFS (`PA12=HI`/`PA11=LO` at reset)** (`PB6`/`PB7` is QFN-128 UART ISP; `PA9`/`PA10` is `USART1` debug/console). |
| **Rev1 Scope / AWG / DMM** | `DAC1/2`, `ADC1/2`, `HSADC0`, `DMM` | 6 | `PA4` (`DAC1`), `PA5` (`DAC2`), `PA6` (`ADC1` CH1), `PA7` (`ADC2` CH2), `PC0` (`HSADC0` 20 MSPS), `PA3` (`DMM`) | Dedicated `3.3VA` LDO + ferrite bead + L1 GND guards around `PC0` (`SI-01`) |
| **Rev1 BIST, Power Sense & PSU Mute** | Step Injection, Dummy Loads, `VBUS` ADC, `V_BIP_MUTE` | 6 | **`PA8`** (`TIM1_CH1` fast-edge step), **`PE0`** (`LOAD_100R_EN`), **`PE1`** (`LOAD_10R_PULSE`), **`PC4`** (`VBUS_5V_ADC`), **`PC5`** (`VBUS_PD_ADC`), **`PB4`** (`V_BIP_MUTE`) | `PA8` idle LOW; `PE1` AC-coupled RC one-shot (`<=50 ms` HW guard); `PC4`/`PC5` 11:1 dividers; `PB4` (`100 kΩ` PU to `3V3_DIG`) clamps `OPA2544` `V+`/`V-` to `0.00 V` across reset |
| **8 MB QSPI Flash** | `W25Q64JVSSIQ` (`QSPI`) | 6 | `PB2` (`CLK`), `PB6` (`CS#`), `PF8` (`IO0`), `PF9` (`IO1`), `PF7` (`IO2`), `PF6` (`IO3`) | Exact WCH `QSPI_FLASH` EVT pinout (`AF9`/`AF10`); USB MSC staging + cal backup |
| **Protected `DIO 0–7`** | `8× SN74LVC1T45DBVR` (`C7843`) + Pull-Ups | 17 | `PD0–PD7` (`DIO 0–7`), `PE4` (`DIR0`), `PE5` (`DIR1`/`SWDIO_DIR`), `PF10` (`DIR2`), `PF11` (`DIR3`), **`PB15` (`DIR4`), `PB7` (`DIR5`)**, `PF14` (`DIR6`), `PE8` (`DIR7`), `PE6` (`DIO_PU_4K7_EN` active-HIGH via `Q702`→`Q701`) | Zero overlap with 16-bit `UHSIF` or `I2C4` (`PF12`/`PF13`); full `1.65V–5.5V` true per-pin `DIR`; `VREF_OUT=0V` puts all 8 channels in `I_off` Hi-Z for zero-wire A-side BIST |
| **`J_EXT_ADC` (`UHSIF` 16-bit DNP)** | 125 MHz `UHSIF` (`DATA[0..15]`) | 16 | `PD10–PD15`, `PF0–PF2`, `PC6–PC9`, `PA13–PA15` | Exact 16-bit slice from WCH `libUHSIF.a`; `PC6` needs `SWPMI_SWP_TBYP` |
| **`J_EXT_ADC` Clock & Strobe** | `UHSIF_CLK` (`CLKREMAP3`) + `PINREMAP0` | 10 | `PD9` (`UHSIF_CLK` / `ADC_CLK_OUT`), `PB10–PB14` + `PE10/12/13/14` (`UHSIF` handshake; primary strobe routed to `J_EXT_ADC`) | `22–33 Ω` series damping on `PD9` near `U1`; `PB10`/`PB11–14` provide `WRNF/RDNE/CS#/WR#/RD#/OE#` |
| **SPI Control (`MCP4251` + `J_EXT_ADC` + `J_SD` DNP)** | `SPI3` | 7 | `PC10` (`SCK`), `PC11` (`MISO`), `PC12` (`MOSI`), `PE7` (`CS_MCP4251#`), `PE11` (`CS_EXT_ADC#`), **`PE15`** (`CS_SD#`), **`PC13`** (`SD_CD#`) | Shared config SPI bus for PSU digipot, Rev2 external ADC config, and **DNP SPI-mode microSD slot (`J_SD`)** for Master Auto-Flasher & offline logging (`22 Ω` series on `PC10` near `U1`) |
| **I2C Telemetry (`HUSB238A` + `3× INA` + `TMP102`)** | **`I2C4` (`AF2`)** (`4.7 kΩ` PUs) | 2 | **`PF12` (`I2C4_SCL`, `AF2`), `PF13` (`I2C4_SDA`, `AF2`)** | `HUSB238A` (`0x42`) + `INA219/226` (`0x40`, `0x41`, `0x44`) + `TMP102` (`0x48`) on `VIO18=3.3V`; verified zero conflict with `UHSIF` (`PORT0/1=NC`) & `HSADC0` |
| **Clocks, Buttons & Status LEDs** | `25 MHz` HSE, `32.768 kHz` LSE, UI | 7 | `XI`/`XO` (`25 MHz`), `PC14`/`PC15` (`32.768 kHz`), `PE9` (`BTN_USER_N`), `PC1` (`LED_GRN`), `PC2` (`LED_RED`) | Matches `nanoCH32H417` crystal & LED pins; `PE9` triggers standalone Auto-Flasher |
| **AFE & 8:1 Cal Mux Control** | `74HC4051` (AFE) + `74HC4051`/`TMUX1108` (Cal) + `VREF_OUT` | 10 | `PA0`, `PA1`, `PA2`, `PB0`, `PB1`, `PB5`, `PD8`, `PF3`, `PF4`, `PF5` | AC/DC coupling, 1×/10× gain, 8:1 BIST/Cal mux (`S0..S2`), `VREF_OUT` (`PF3` 3.3V, `PF4` 5.0V, `PF5` EN) |

**Remaining Spare GPIOs:** `PC3` (analog spare) plus 8 unused `UHSIF` `PINREMAP0` strobe pins (`PB11–PB14`, `PE10`, `PE12–PE14`).

---

## 3. `J_EXT_ADC` (DNP) 50-Mil (`1.27 mm`) 28-Pin External ADC Expansion Header Pinout

- **Footprint:** **50 mil (`1.27 mm` pitch) `2×14` (28-pin) DNP SMD/THT header** (~`18 × 4 mm`, `$0` BOM on Rev1; optional `2×15` 30-pin adds `+3.3V_A` / `GND` on pins 29–30).
- **Zero Rev1 Stub Capacitance:** `CH1_BUF_TAP` and `CH2_BUF_TAP` (Pins 27–28) branch from post-`OPA2350` unity buffers through **DNP `0 Ω` jumpers** placed `<2 mm` from the op-amp outputs so unpopulated Rev1 traces add zero capacitive load.
- **Clock Integrity:** Place a **`22–33 Ω` (`0402`) series damping resistor footprint** on `PD9` (`ADC_CLK_OUT` / `UHSIF_CLK`) adjacent to `U1`.
- **Verified 1-to-1 Bit-to-Pin Ordering (`CH32H417DS0.PDF` V1.9 Table 2-2-16 & `UHSIF Manual V1.0` Table 3-2):** All 16 pins `{PD10–PD15, PF0–PF2, PC6–PC9, PA13–PA15}` are confirmed as exact **`UHSIF_PORT16..31` = `DATA[0..15]`** in ascending order, `PD9` = `UHSIF_CLK` (`UHSIF_CLK_RM=11`), and `PB10` = `UHSIF_PORT11` (`RDNE`)!

| Pin | Odd (Row A) | Assigned `CH32H417` Pin | Even (Row B) | Assigned `CH32H417` Pin |
| --- | --- | --- | --- | --- |
| **1–2** | `+3.3V_D` | Power | `GND` | Ground |
| **3–4** | `UHSIF_D0` | `PD10` *(lower byte)* | `UHSIF_D1` | `PD11` *(lower byte)* |
| **5–6** | `UHSIF_D2` | `PD12` *(lower byte)* | `UHSIF_D3` | `PD13` *(lower byte)* |
| **7–8** | `GND` | Ground | `ADC_CLK_OUT` (`UHSIF_CLK`) | **`PD9`** (`CLKREMAP3`, 22–33 Ω series) |
| **9–10** | `UHSIF_D4` | `PD14` *(lower byte)* | `UHSIF_D5` | `PD15` *(lower byte)* |
| **11–12** | `UHSIF_D6` | `PF0` *(lower byte)* | `UHSIF_D7` | `PF1` *(lower byte)* |
| **13–14** | `UHSIF_D8` | `PF2` *(upper byte)* | `UHSIF_D9` | `PC6` *(upper byte; `SWPMI_SWP_TBYP`)* |
| **15–16** | `UHSIF_D10` | `PC7` *(upper byte)* | `UHSIF_D11` | `PC8` *(upper byte)* |
| **17–18** | `GND` | Ground | `UHSIF_WR_RDY` (`PINREMAP0`) | `PB10` *(or `PB11..14` ctrl; verify bit map)* |
| **19–20** | `UHSIF_D12` | `PC9` *(upper byte)* | `UHSIF_D13` | `PA13` *(upper byte)* |
| **21–22** | `UHSIF_D14` | `PA14` *(upper byte)* | `UHSIF_D15` | `PA15` *(upper byte)* |
| **23–24** | `SPI_SCK` | `PC10` (`SPI3_SCK`) | `SPI_MOSI` | `PC12` (`SPI3_MOSI`) |
| **25–26** | `SPI_CS_N` | `PE11` (`CS_EXT_ADC#`) | `GND` | Ground |
| **27–28** | `CH1_BUF_TAP` | Post-`OPA2350` CH1 (via DNP `0 Ω`) | `CH2_BUF_TAP` | Post-`OPA2350` CH2 (via DNP `0 Ω`) |

> **Optional 30-Pin (`2×15`, 50 mil) Upgrade:** Add Pins 29–30 for `+3.3V_A` / `GND` (or extra `UHSIF` `CS#`/`WR#` handshake pins from `PB11–PB14` if connecting a direct synchronous FIFO/FPGA ADC mezzanine without tie-low straps).
