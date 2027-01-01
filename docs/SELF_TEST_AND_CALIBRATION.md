# NearlyBench Built-In Self-Test (BIST) & Self-Calibration Architecture

> **Plan of Record (POR):** `WCH CH32H417QEU6` (Rev1 BOM ~\$30.30 @ Qty 25 in [`hardware/bom/bom_qty25.csv`](../hardware/bom/bom_qty25.csv))
> **Design Philosophy:** Inspired by the Prusa 3D printer startup wizard, every NearlyBench unit runs **100% zero-wire Built-In Self-Test (BIST)** and **CRC-32 Self-Calibration** on demand in `<2 seconds` — both as a **factory Qty-25 EOL manufacturing gate** and as an **interactive teaching lab** inside `nb-app`'s `Self-Test & Cal` tab (with AI-driven step explanations via `app.list_self_test_steps` & `app.inspect_self_test_step`).

---

## 1. Rev1 Self-Test & Calibration Hardware Additions (~\$0.40 Total BOM)

Before freezing the Rev1 KiCad schematic, three targeted low-cost additions (`+$0.40` total, using 5 of 22 spare `CH32H417` pins) close nearly every remaining blind spot in zero-wire manufacturing and classroom diagnostics:

| Priority | Hardware Addition | Est. BOM | Pins Used (`PINOUT_CH32H417.md`) | Engineering Value & Safety Rules |
| --- | --- | --- | --- | --- |
| **1 — Must-Have** | **Switched `100 Ω` (`V+`/`V-`) & `10 Ω` (`V_PWR`) Pulse Dummy Loads** + **`100 Ω` & `100 kΩ` 0.1% DMM Cal Resistors** (8:1 `74HC4051`/`TMUX1108` cal mux) | `+$0.20` | `PE0` (`LOAD_100R_EN`), `PE1` (`LOAD_10R_PULSE`) | Turns open-circuit PSU checks into closed-loop shunt (`INA219`/`INA226`) + `LM74700-Q1` N-FET load checks; expands DMM cal from 1-point to 3-decade (`100 Ω` PTC drift, `10.00 kΩ` slope, `100 kΩ` leakage). **Mandatory Safety Guard:** `PE1` drives the `10 Ω` (`2W 2512`) N-FET through an **AC-coupled RC one-shot (`1 µF` + `47 kΩ`, ≤30–50 ms hardware max)** and firmware pulses strictly at `V_PWR = 5.0 V` (`0.50 A`, `~50 mJ` per 20 ms pulse) so a halted CPU can never overheat the load. |
| **2 — Easy Win** | **Fast-Edge Timer/PWM Step Injection** into 8:1 Cal Mux | `+$0.05` | `PA8` (`TIM1_CH1`) | `DAC1/2` are bandwidth-limited by the 250 kHz Sallen-Key LPF (`t_r ≈ 1.4 µs`). Injecting a `<3 ns` CMOS edge (`1 kΩ` / `1.0 Vpp` divider) into the cal mux verifies `15 pF / 135 pF` Scope AFE 1×/10× compensation and `20 MSPS` `HSADC0` step settling via `WaveformStats` (`rise_time_ms`) & Math `deriv_ch1`. Drive `PA8` LOW/idle outside BIST to prevent EMI. |
| **3 — Nice-to-Have** | **`TMP102`/`LM75A` Thermal Sensor** near `OPA2544`/`V_PWR` + **`VBUS_5V` / `VBUS_PD` 11:1 Dividers** | `+$0.15` | `PC4` (`VBUS_5V_ADC`), `PC5` (`VBUS_PD_ADC`), I2C `0x48` (shared) | Real thermal derating/cutoff (`>70 °C` throttle, `>85 °C` trip) + missing-thermal-pad EOL soak check; independent `J3` PD voltage check (`5/9/12/15/20 V`), `USB1` vs. `J3` power-mode detection (`POWER_MODE_USB_5V_REDUCED`), and charger/cable source-resistance (`R_src = ΔV_BUS / ΔI_BUS`) test during the `10 Ω` pulse! |

---

## 2. Complete Self-Test & Self-Calibration Coverage Matrix

| # | Subsystem | Check / Calibration Name | Mechanism (0-Wire unless noted) | Fault Modes Caught | Pass Criteria / Tolerance | Status |
| --- | --- | --- | --- | --- | --- | --- |
| 1 | **MCU Clock & Boot** | `v5f_480mhz_boot` | V3F waker + V5F PLL lock + `25 MHz` HSE check | Dead crystal, wrong PLL multiplier, V3F→V5F AMP boot hang | `480.0 ± 1.0 MHz` (V5F), `120 MHz` HCLK | **LIVE** (Silicon + QEMU) |
| 2 | **Internal Bandgap** | `vrefint_1v2_ok` | `ADC1` Ch 17 internal `VREFINT` (`32×` avg) | `VDDA`/`VREFP` sag, bad LDO (`LP5907-3.3`), open ferrite bead | `1.20 ± 0.15 V` (live: `1.210 V`) | **LIVE** (Silicon + QEMU) |
| 3 | **Calibration NVS** | `cal_crc_ok` | Flash NVS read + IEEE CRC-32 verify | Corrupt flash, uncalibrated factory unit, NVS wear | `valid == true`, CRC match | **LIVE** (Silicon + QEMU) |
| 4 | **AWG ↔ Scope DC Cal** | `dac1_adc4_loopback_ok`, `dac2_adc5_loopback_ok` | Zero-wire 3-point DAC→ADC sweep (`-0.825V`, `0V`, `+0.825V`) | Dead DAC/ADC, op-amp offset shift, bad gain resistor | Max linearity err `≤ 0.12 V` (live: `4 mV`!), gain `0.90–1.10` | **LIVE** (Silicon + QEMU) |
| 5 | **AWG ↔ Scope AC & Harmonics** | `awg_ac_loopback_ok` | `2.5 kHz` `2.0 Vpp` DMA Sine/Square/Tri/Ramp loopback + FFT + `WaveformStats` (`CF`, `dV/dt`, `∫square`) | DMA clock skew (`TIM3` vs `TIM4`), LPF cap fault, DAC clipping | Freq `2500 ± 150 Hz`, `CF` (Sine `1.41`, Sq `1.00`, `∫Sq` `1.73`), `dV/dt` analytical match | **LIVE** (Silicon + QEMU) |
| 6 | **20 MSPS HSADC & `SI-01`** | `hsadc_20msps_ok` + `make verify-si-hsadc` | `20 MSPS` DMA burst (`PC0`) + Math `deriv_ch1` glitch & `lpf_ch1` noise check | Broken USBHSPLL/HSADC DMA, startup ramp, Ethernet→`PC0` EMI (`SI-01`) | Rate `20 MSPS`, `Vpp ≤ 0.12 V` (Rev1 low-Z strict gate: `< 25 mVpp`, `< 400 V/ms` across 50 bursts) | **LIVE** (Silicon + Stress CLI) |
| 7 | **DIO 0–7 A-Side Pin Integrity** | `dio_pupd_ok`, `dio_walking_bridge_ok` | `SN74LVC4T245` `OE#=HIGH` + MCU PU/PD (`~40 kΩ`), Walking-1/0 scan, Tri-state charge-hold + RC decay | Pin shorted to GND/VCC, adjacent solder bridge (exact pin pair `a↔b`), open trace, leaky clamp | All 8 bits PU=`1`, PD=`0`, `0` bridges, `8/8` tri-state pass | **LIVE** (Silicon `PD0–7` + ztest) |
| 8 | **Analog Probe Pad Integrity** | `ext_probe_pins_ok` | Brief PU/PD/walking/tri-state scan on `{PA3, PA6, PA7, PC0}` then restore to Analog Input | Shorted BNC/DMM input clamp (`BAT54S`), solder bridge on analog pins | `4/4` pads pass & restore cleanly | **LIVE** (Silicon + ztest) |
| 9 | **DIO 0–7 B-Side & PTC Health** | `dio_b_side_ptc_ok` (`RunLevelShifterBist`) | `OE#=LOW`, B-side `100 kΩ` PD vs. P-FET-gated `4.7 kΩ` `VREF_OUT` PU + `SWDIO_DIR` toggle across `1.8/3.3/5.0V` | Blown/open `220 Ω` PTC, bad `SN74LVC4T245`, dead `AO3401A` PU switch, broken `VREF_OUT` | All 8 pins read `0` (PU off) and `1` (PU on); `VREF_OUT` within ±5% | **Code Ready** (`ztest` PASS; Rev1 PCB) |
| 10 | **Scope AFE Step Comp (1×/10×)** | `scope_step_comp_ok` | `PA8` (`TIM1_CH1`) fast-edge step → 8:1 cal mux → `OPA2350` → `20 MSPS` `HSADC0` + `rise_time_ms` / overshoot | Wrong/missing `15 pF / 135 pF` comp cap, pre-buffer mux loading, bad `74HC4051` | Flat step overshoot `< 10%`, `t_r` within spec, 1× vs 10× ratio `10.0 ± 0.5%` | **Rev1 PCB** (`PA8` + 8:1 mux locked) |
| 11 | **Scope Inter-Ch Match & Skew** | `scope_ch_match_ok` | Route same AWG1 sine to both CH1 & CH2 via cal mux → Math `abs_diff` (`|CH1-CH2|`) + Bode phase | Channel gain mismatch, DC offset drift, `ADC1/ADC2` trigger skew | Gain delta `< 0.15 dB`, `|CH1-CH2| < 25 mV`, phase skew `< 2°` | **Rev1 PCB** (\$0 extra BOM; Math ready!) |
| 12 | **AWG `50 Ω` Output Impedance** | `awg_zout_50r_ok` | Measure AWG open-circuit `V_oc` vs. loaded `V_load` into switched `100 Ω` dummy load via cal mux | Cracked/wrong `50 Ω 1W` termination resistor, weak `LMH6643` | $R_{\text{out}} = 100\cdot(V_{\text{oc}}/V_{\text{load}}-1) = 50 \pm 4\ \Omega$ | **Rev1 PCB** (\$0 extra BOM!) |
| 13 | **DMM 3-Decade Ohm & Clamp Cal** | `dmm_3pt_ohm_cal_ok` | 8:1 cal mux sweeps `GND`, `2.500V` (`REF3025`), **`100 Ω`**, **`10.00 kΩ`**, **`100 kΩ`** (`0.1%`) | `220 Ω` PTC resistance aging (`100 Ω`), slope error (`10 kΩ`), flux/`BAT54S` leakage (`100 kΩ`) | All 3 decades within `±0.5%` post-cal; PTC delta `< 15 Ω` | **Rev1 PCB** (3 resistors locked in BOM) |
| 14 | **PSU Bipolar Load & Shunt BIST** | `psu_bipolar_load_ok` | Set `V+ = +5.0 V` / `V- = -5.0 V`, pulse `PE0` (`100 Ω` dummy load, `50 mA`), read `INA219` (`0x40`/`0x41`) | Open `OPA2544T`, bad `2.7 Ω` limit resistor, cold `INA219` shunt joint, `MCP4251` SPI fault | Voltage `±5.00 ± 0.10 V`, current `50 ± 4 mA`, droop `< 20 mV` | **Rev1 PCB** (`PE0` + `100 Ω` locked) |
| 15 | **`V_PWR` Pulse Load, Ideal Diode & Cable Sag** | `vpwr_pulse_and_vbus_ok` | Set `V_PWR = 5.0 V`, fire 20 ms RC-guarded `PE1` (`10 Ω`, `0.50 A`), read `INA226` (`0x44`) + `PC5` (`VBUS_PD`) | Bad `LM74700-Q1`/N-FET, buck instability, off-state leakage (`>0.2V` when disabled), bad USB-C cable (`R_src`) | `5.00 ± 0.15 V`, `500 ± 35 mA`, off-leak `< 0.2 V`, warn if cable $R_{\text{src}} > 0.6\ \Omega$ | **Rev1 PCB** (`PE1` RC-guard + `PC4/PC5`) |
| 16 | **Thermal Sensor & Soak Check** | `thermal_sensor_ok` | Read `TMP102`/`LM75A` (`0x48`) at idle + after brief PSU load pulse | Dead/missing sensor, ambient out-of-bounds, missing silicone thermal pad to Al case | Idle `15–45 °C`; runtime throttle `>70 °C`, cutoff `>85 °C` | **Rev1 PCB** (`TMP102` locked in BOM) |
| 17 | **QSPI Flash & Ethernet PHY Loopback** | `qspi_and_eth_phy_ok` | Read `W25Q64` JEDEC ID (`0xEF4017`) + 4 KB scratch R/W/CRC; optional PHY internal loopback (BCR bit 14) | Bad QSPI solder joint, dead `HR911105A`/PHY when RJ45 unplugged at factory | JEDEC `0xEF4017`, CRC match, PHY loopback frame RX==TX | **Rev1 Firmware** (\$0 extra BOM!) |

---

## 3. Additional Zero-BOM Software/Firmware Self-Test Ideas (Ready for Rev1 & Classroom Use)

Beyond the 3 hardware additions (`+$0.40`), these **\$0 BOM** upgrades leverage hardware already on the Rev1 board:

1. **USB-C Charger & Cable Resistance Diagnostic (`R_src` Test):**
   - Measure `VBUS_PD` (`PC5`) right before and during the `20 ms` `10 Ω` `V_PWR` pulse (`0.50 A` step). Calculating $R_{\text{cable+brick}} = \Delta V_{\text{BUS}} / \Delta I_{\text{BUS}}$ immediately warns students in the GUI if they used a thin/charge-only USB-C cable that will brown out `V_PWR` under load.
2. **AWG `50 Ω` Output Impedance & Short-Circuit Verification (`$0` BOM):**
   - Using the cal mux to compare AWG open-circuit voltage against the switched `100 Ω` dummy load verifies the `50 Ω 1W` resistor value directly (`V_load = 0.667 * V_oc`) — catching a student-cooked resistor or wrong BOM reel at EOL.
3. **Math-Powered Inter-Channel Skew & Gain Match (`CH1 - CH2`):**
   - Feeding AWG1 simultaneously into CH1 and CH2 via the 8:1 cal mux and running `nearlybench-core`'s `abs_diff` + `estimate_bode_point` validates dual-channel gain matching and `TIM3` phase synchronization in one capture.
4. **`V_PWR` Off-State Bleed & Back-Feed Sanity Check (`LM74700-Q1`):**
   - With `V_PWR` disabled, verifying `INA226` bus voltage `< 0.2 V` catches a shorted buck high-side FET, leaky `LM74700-Q1` MOSFET, or a student leaving an external battery connected before starting a lab!
5. **Ethernet Internal PHY Loopback (Cable-Free Factory EOL):**
   - Setting `MII_BMCR` bit 14 (`LOOPBACK`) on the `CH32H417` internal 100M PHY lets the factory EOL test transmit and verify a raw Ethernet test frame even on fixtures with no RJ45 cable plugged in (while live `J11` MagJack magnetics are verified on the final Ethernet station via `make verify-ch32h417-eth`).
6. **Immutable Board FRU & Calibration Drift History in `W25Q64` QSPI Security Registers (`$0` BOM):**
   - `W25Q64JVSSIQ` provides three 256-byte hardware OTP-lockable Security Registers (`0x1000`, `0x2000`, `0x3000`) immune to MCU full-chip erase and QSPI MSC formatting: **Security Reg #1 (`0x1000`)** stores the factory-provisioned **Board FRU** (Serial Number `NB-R1-00XX`, HW rev, BOM variant, mfg batch, factory MAC, MCU 96-bit UID from `0x1FFFF7E8`, CRC-32), and **Security Reg #2 (`0x2000`)** stores the **Factory Golden Calibration Baseline** written by the Master NB during Qty-25 EOL (see [`SELF_HOSTING_PROGRAMMER.md`](SELF_HOSTING_PROGRAMMER.md)). Comparing live student self-cal against Security Reg #2 lets `nb-app` flag hardware aging (e.g., *"DMM `100 Ω` reference shifted by +12 Ω since factory — inspect `220 Ω` PTC polyfuse"*).
7. **Interactive 1-Wire Student Probe Check (Optional Guided Lab Mode):**
   - On top of the 100% zero-wire BIST, `nb-app`'s `Self-Test & Cal` wizard can offer an optional *"Verify My Probes"* mode: prompt the student to clip CH1/CH2 probes to the `PA8` / AWG1 test output and automatically confirm `1×` vs. `10×` probe switch setting and trimmer compensation flatness in real time!

---

## 4. Running Self-Test & Calibration Today

```bash
# Desktop GUI interactive Prusa-style Self-Test & Cal wizard (with AI step explanations)
make app-ipv6                  # Physical CH32H417 over zero-config IPv6 Link-Local Ethernet
make app                       # QEMU simulator

# Direct CLI against physical CH32H417 silicon (11-check BIST + 3-point Self-Cal)
make nb-ipv6 ARGS='cal'
make nb-ipv6 ARGS='bist'

# Automated full verification & SI-01 HSADC noise/glitch stress test
make verify-ch32h417-hw        # 6-stage Serial HIL (11-check BIST, Math physics, Triggers)
make verify-ch32h417-eth       # 6-stage IPv6/IPv4 Ethernet HIL
SI_BURSTS=50 SI_STRICT=1 make verify-si-hsadc  # SI-01 low-Z / Rev1 pass-fail gate
```
