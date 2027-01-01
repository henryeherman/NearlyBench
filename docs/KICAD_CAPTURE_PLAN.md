# NearlyBench Rev1 KiCad 9 Schematic Capture & PCB Setup Plan (`CH32H417QEU6` POR)

> **Status:** **Toolchain, MCP Server, Verified Libraries & 8-Sheet KiCad 9 Project Ready for Capture**
> **Project Root:** [`hardware/kicad/nearlybench_rev1/nearlybench_rev1.kicad_pro`](../hardware/kicad/nearlybench_rev1/nearlybench_rev1.kicad_pro)
> **Pre-Layout Checklist:** [`docs/SCHEMATIC_CHECKLIST_CH32H417.md`](SCHEMATIC_CHECKLIST_CH32H417.md) | **Pinout Audit:** [`docs/PINOUT_CH32H417.md`](PINOUT_CH32H417.md)

---

## 1. Reproducible KiCad 9 + `KiCAD-MCP-Server` Environment

Everything runs cleanly in a dedicated Docker image (`nearlybench-kicad:latest`, built from [`docker/Dockerfile.kicad`](../docker/Dockerfile.kicad)) so host machines stay clean and CI/AI-assisted authoring are 100% reproducible:

| Component | Version / Path | Verification |
| --- | --- | --- |
| **KiCad 9 Core** | Official `kicad/kicad:9.0` (`kicad-cli 9.0.9`, `pcbnew 9.0.9`) | `make kicad-erc` (0 errors) & `make kicad-drc` (0 violations) |
| **MCP Server** | [`mixelpixx/KiCAD-MCP-Server`](https://github.com/mixelpixx/KiCAD-MCP-Server) **`v2.10.0`** (`/opt/kicad-mcp`) | Verified stdio JSON-RPC handshake: **260 tools** exposed |
| **Antigravity MCP Config** | `~/.gemini/config/mcp_config.json` → [`scripts/kicad-mcp-stdio.sh`](../scripts/kicad-mcp-stdio.sh) | Persistent `nearlybench-kicad-cache` volume + workspace mount |
| **JLCPCB Local Catalog** | `611,631` in-stock parts (`cdfer` SQLite in `nearlybench-kicad-cache`) | Refreshed via `make kicad-jlcpcb-db` |
| **Interactive GUI** | `make kicad-gui` (X11 display forwarding, identical to `make app`) | Opens `nearlybench_rev1.kicad_pro` directly |

---

## 2. Three-Tier Verified Library Architecture (Zero Unverified Footprints)

All symbols and footprints are strictly audited via `make kicad-verify-libs` ([`scripts/verify-kicad-libs.py`](../scripts/verify-kicad-libs.py)):

1. **Tier 1 — Official KiCad 9.0 Standard Libraries (`223` symbol libs, `155` IPC-7351 footprint libs):**
   - Passives (`0402`/`0603`/`1206`/`2512`), `SMBJ` TVS (`D_SMB`), `AO3401A`/`AO3400A`/`2N7002`/`BAT54S`/`BAV99` (`SOT-23`), right-angle BNC (`BNC_Amphenol_B6252HB-NPP3G-50_Horizontal`), 4 mm shrouded banana (`Banana_Cliff_FCR7350*_Horizontal`), `2×6` shrouded box header, power/GND symbols.
2. **Tier 2 — Checked-In Verified LCSC/JLCPCB Library (`hardware/kicad/libs/nearlybench_lcsc.{kicad_sym,pretty}`):**
   - All **23 vendor/specialty ICs & connectors** fetched via `easyeda2kicad` (`make kicad-fetch-libs`), upgraded to **native KiCad 9 format**, and verified **100% pin-to-pad matched** + rendered via `kicad-cli sym/fp export svg`:
     - `CH32H417QEU6` (`C49363240`, `QFN-128 + EP = 129 pins` — spot-checked against `nanoCH32H417` schematic: `MDIR±/MDIT±` pins 12–15, `SSTX±/SSRX±` pins 123–127, `PB3/PB4` pins 115–116, `PB8/PB9` pins 120–121, `PC0/HSADC0` pin 26, `PD9` pin 70, `PA4–PA7` pins 39–42, `XI` pin 23, `NRST` pin 25!)
     - `W25Q64JVSSIQ` (`C179171`), `TYPE-C 24P QT` (`C2681555`), `TYPE-C-31-M-12` (`C165948`), `HR911105A` (`C12074`), `MP2315GJ-Z` (`C45889`), `LP5907MFX-3.3` (`C80670`), `OPA2350UA` (`C55904`), `LMH6643MAX` (`C44880`), `74HC4051D` (`C9386`), `TMUX1108PWR` (`C1021800`), `REF3025AIDBZR` (`C11334`), `TPS54302DDCR` (`C311983`), `TPS5430DDAR` (`C9864`, Basic), `MCP4251-103E/SL` (`C640896`), `LM74700QDBVRQ1` (`C2941042`), `OPA2544T` (`C1346208`), `INA219AIDCNR` (`C87469`), `INA226AIDGSR` (`C49851`), `TMP102AIDRLR` (`C99269`), `SN74LVC1T45DBVR` (`C7843`), `SN74LVC8T245PWR` (`C27643`), `TF-01A` (`C91145`).
3. **Tier 3 — Checked-In Custom Rev1 Footprints (`hardware/kicad/libs/nearlybench_custom.pretty`):**
   - `J_PROG_2x4_2.54mm_Staggered_Pogo.kicad_mod` — Option 1 NB-Programs-NB DNP footprint (`8×` `±0.10 mm` staggered friction-lock/pogo PTH pads + `2×` asymmetric `1.0 mm` NPTH keying holes).
   - `J_EXT_ADC_2x14_1.27mm_DNP.kicad_mod` — 50-mil (`1.27 mm`) `2×14` DNP Rev2 16-bit `UHSIF` external ADC mezzanine header.

### Two Real-World BOM Catches Found During Live JLCPCB Verification!
Before starting schematic capture, our live JLCPCB database audit caught two critical part-number traps:
1. **`USB1` (5 Gbps USB 3.0) vs. `J3` (Power-Only USB-C PD):** `TYPE-C-31-M-12` (`C165948`, 367k in stock) is a **16-pin USB 2.0/PD receptacle** (ideal for `J3`), whereas **`USB1` SuperSpeed requires a 24-pin receptacle** — we fetched and verified **`TYPE-C 24P QT` (`C2681555`, 74k in stock, 27 pads incl. shield)** for `USB1`!
2. **`DIO 0–7` Level Shifter (`SN74LVC4T245` does not exist!):** TI's `4T245` is **`SN74AVC4T245` (max `3.6 V` — NOT `5.0 V` tolerant!)**. For full `1.8V / 3.3V / 5.0V` `VREF_OUT` support, we verified two real high-stock `1.65V–5.5V` TI options in our library:
   - **Recommended (`8× SN74LVC1T45DBVR`, `C7843`, 349k in stock, `~\$0.40` total):** True per-pin `DIR` (handles simultaneous UART TX+RX, SPI MOSI+MISO, SWDIO turnaround, and 8-ch Logic Analyzer), plus automatic **`I_off` Hi-Z** on both A & B ports whenever `VREF_OUT` is switched to `0 V` during zero-wire A-side BIST!
   - **Alternative (`SN74LVC8T245PWR`, `C27643`, 40k in stock):** Single 8-ch IC with `OE#` (shared `DIR`, requires separate `1T45`s for full-duplex UART/SPI).

---

## 3. Eight-Sheet Hierarchical Schematic Capture Plan & Gates

The Rev1 project ([`hardware/kicad/nearlybench_rev1/`](../hardware/kicad/nearlybench_rev1/)) is partitioned into a clean top-level root + **8 A3 sub-sheets**, captured in bottom-up dependency order:

| Capture Phase | Sheet File | Scope & Hard Checklist Gates |
| --- | --- | --- |
| **Phase 1 (Power Tree)** | `01_power_pd_and_rails.kicad_sch` | `J3` PD sink (`PB3`/`PB4` + `5.1 kΩ` Rd + 24V ESD), `SMBJ24CA`, `AO3401A` soft-start, `MP2315GJ` `5V`/`3.3V`, `LP5907-3.3` + ferrite bead `3.3VA` (`SI-01`), `USB1` Pin 1 VBUS reverse-blocking ORing, `PC4`/`PC5` 11:1 VBUS sense dividers |
| **Phase 2 (MCU & Memory)** | `02_mcu_clocks_qspi_sd.kicad_sch` | `U1` `CH32H417QEU6` (QFN-128), `25.000 MHz ±50 ppm` HSE + `32.768 kHz` LSE, decoupling, `W25Q64JVSSIQ` QSPI (`PB2/PB6/PF6–9`), DNP `J_PROG` (`2×4` `2.54 mm` staggered + `10 kΩ` `BOOT0` PD), DNP `J_SD` (`TF-01A` on `SPI3` + `PE15`/`PC13`) |
| **Phase 3 (High-Speed I/O)** | `03_usb3_and_eth_1500v.kicad_sch` | `USB1` 24P SuperSpeed (`USBSS_90R`, 100 nF TX AC caps, `<0.3 pF` ESD; `USBHS` unconnected to keep `PB8`/`PB9` SWD live), `J11` `HR911105A` (`ETH_100R`, `49.9 Ω`, `1 nF/2 kV` Bob Smith, `PE2`/`PE3` SW LEDs, `HV_ISO_1500V` `≥2.5 mm` keepout) |
| **Phase 4 (Scope AFE & Cal)** | `04_scope_afe_and_bist_mux.kicad_sch` | `CH1`/`CH2` BNCs, `1 MΩ \|\| 15 pF` ±15V dividers, `BAT54S`, `OPA2350UA` buffers, **post-buffer** `74HC4051D` AC/DC + 1×/10× mux, charge-bucket RC to `ADC1`/`ADC2`/`HSADC0` (`PC0`), `REF3025`, 8:1 BIST/Cal mux + `PA8` (`TIM1_CH1`) fast-edge step |
| **Phase 5 (AWG & DMM)** | `05_awg_and_dmm.kicad_sch` | `DAC1`/`DAC2` 250 kHz Sallen-Key LPF, `LMH6643MA`, `≥1W` `50 Ω` terminations to `AWG1`/`AWG2` BNCs; DMM banana jack, ±30V divider, `220 Ω` PTC + blocking diode + `BAT54S` negative clamp, `100 Ω / 10.00 kΩ / 100 kΩ` 0.1% cal resistors |
| **Phase 6 (Programmable PSU)** | `06_prog_psu_and_thermal.kicad_sch` | `TPS54302DDCR` `V_PWR` 3A buck + `MCP4251` digipot + `LM74700QDBVRQ1` back-to-back N-FET ideal diode + `SMBJ18CA`; `TPS5430DDAR` `-12V`; `OPA2544T` `±10V` `V+`/`V-` + `SMBJ12CA`; `3× INA219/226`; `TMP102` (`0x48`); `PE0` `100 Ω` & `PE1` RC-one-shot `10 Ω` pulse loads |
| **Phase 7 (Protected DIO)** | `07_protected_dio_and_dap.kicad_sch` | `DIO 0–7` level shifters (`1.8/3.3/5.0 V`), `AO3401A`-gated `4.7 kΩ` `VREF_OUT` pull-ups, `100 kΩ` weak B-side PDs, `8× 220 Ω` PTCs, `4× BAT54S`, rear `2×6` shrouded header |
| **Phase 8 (Rev2 Expansion)** | `08_ext_adc_uhsif_dnp.kicad_sch` | DNP 50-mil `2×14` `J_EXT_ADC` (`UHSIF` 16-bit `{PD10–15, PF0–2, PC6–9, PA13–15}`, `PD9` w/ `22 Ω` series, `PB10`, `SPI3`, DNP `0 Ω` post-`OPA2350` taps) |

### Mandatory Per-Sheet Done Gate (Headless + Visual Discipline)
Following `KiCAD-MCP-Server`'s `HEADLESS_AUTHORING.md` best practices, **no sheet is marked complete until all 4 pass**:
1. **Legibility Check:** `check_schematic_legibility` reports zero overlapping labels, wires through text, or colliding symbols.
2. **Full-Hierarchy ERC:** `make kicad-erc` reports **0 errors** (and all warnings triaged).
3. **Visual Eyeball Review:** `make kicad-render` exports crisp PNGs to `hardware/kicad/out/png/` — inspect each sheet visually (or open in `make kicad-gui`).
4. **Checklist & Netlist Cross-Check:** Verify every pin against [`docs/PINOUT_CH32H417.md`](PINOUT_CH32H417.md) and [`docs/SCHEMATIC_CHECKLIST_CH32H417.md`](SCHEMATIC_CHECKLIST_CH32H417.md), then confirm `make spice-test` values match schematic R/C values!

---

## 4. Quick Command Reference

```bash
make kicad-verify-libs  # Audit all official + LCSC + custom symbols & footprints
make kicad-erc          # Strict KiCad 9 full-hierarchy Electrical Rules Check
make kicad-drc          # Strict KiCad 9 PCB Design Rules Check
make kicad-render       # Render all 9 schematic sheets to SVG + PNG
make kicad-gui          # Launch interactive KiCad 9 GUI (X11 forwarding)
make kicad-jlcpcb-db    # Refresh local 611k-part JLCPCB SQLite database
```
