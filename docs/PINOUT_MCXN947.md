# MCX N947VDF (HLQFP-100) Pinout & Verification Checklist

Target MCU: **NXP MCX N947VDF** (HLQFP-100, dual Cortex-M33 @ 150 MHz, 2 MB Flash, 512 KB SRAM, USB1 HS PHY).

## Signal Allocation Matrix

| Subsystem | Peripheral | Pin Count | Target Signals | Status / Pre-Layout Check |
| --- | --- | --- | --- | --- |
| High-Speed USB | USB1 HS PHY | 2 | `USB1_DP`, `USB1_DM` | Verify ADuM3165 Side-2 90 Ω diff pair + external clock crystal |
| Dual Scope ADC | FlexIO0 / SmartDMA | 17 | `FLEXIO0_D0..D15` (`P2_0..P2_15`), `CTIMER0_MAT0` (`P1_4`) | Verify no conflict with USB1 / FlexPWM in MCUXpresso Config Tools |
| AWG Outputs | DAC0, DAC1 | 2 | `DAC0_OUT` (`P0_16`), `DAC1_OUT` (`P0_17`) | Internal 12-bit DAC (~1 MSPS). Confirm BIST HF sweep uses FlexPWM harmonic/step or external DDS |
| Digital I/O (DIO 0–7) | FlexIO1 / GPIO | 8 | `P3_0..P3_7` | Through TXS0108E + 220 Ω 0603 PTC + BAT54S clamps |
| AFE Gain & Coupling | GPIO | 6 | `P1_8..P1_13` | 74HC4051 muxes for CH1/CH2 AC/DC & 1x/10x attenuation |
| Telemetry & PD Control | LPI2C1 | 2 | `LPI2C1_SCL` (`P0_24`), `LPI2C1_SDA` (`P0_25`) | HUSB238 (`0x08` via ISO1640) + 3× INA219/INA226 (`0x40`, `0x41`, `0x44`) |
| PSU Setpoints | LPSPI1 | 4 | `LPSPI1_SCK/MOSI/MISO/CS` (`P1_20..P1_23`) | MCP4251 dual digipot + V_PWR buck setpoint control |
| DMM ADC Sense | ADC0 (16-bit SAR) | 2 | `ADC0_CH0` (`P0_10`), `ADC0_CH1` (`P0_11`) | Multiplexed V/Ω/Diode + BIST cal mux input |
| BIST Calibration Mux | GPIO | 3 | `P0_12..P0_14` (TBD in Config Tools) | Controls 74HC4053/TMUX1108 + 100 Ω test load N-FET |
| Clocks & Debug | XTAL, SWD | 4 | `XTAL_IN/OUT`, `SWD_DIO/CLK` | 24 MHz fundamental crystal |

## Open Hardware Action Items Before PCB Freeze

1. Validate all pin assignments in **MCUXpresso Config Tools** for HLQFP-100 (`MCXN947VDF`) and cross-check against `FRDM-MCXN947` header mappings for bring-up.
2. Reconcile **30W isolated DC-DC brick** vs **V_PWR 45W (18V @ 2.5A)** rating (either cap V_PWR in firmware to ~24W total isolated budget or upgrade isolated brick to 50W).
3. Confirm ADuM3165 clock oscillator/crystal and 2.5–3.0 mm 4-layer isolation moat clearance rules.
4. Confirm whether high-frequency AC flatness BIST (100 Hz – 10 MHz) uses FlexPWM square-wave harmonic/edge testing or adds a small SPI DDS/DAC.
