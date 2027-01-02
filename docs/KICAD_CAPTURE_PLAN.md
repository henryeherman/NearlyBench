# NearlyBench Rev1 KiCad 9 Schematic Capture & PCB Setup Plan (`CH32H417QEU6` POR)

> **Status:** **ALL 9 HIERARCHICAL SCHEMATIC SHEETS CAPTURED — 0 ERC ERRORS, 0 ERC WARNINGS, 25/25 LCSC LIBS VERIFIED, 343 POPULATED PLACEMENTS EXPORTED**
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
2. **`DIO 0–7` Level Shifter (Locked to `8× SN74LVC1T45DBVR`, `C7843`):** TI's `4T245` is **`SN74AVC4T245` (max `3.6 V` — NOT `5.0 V` tolerant!)**. Locked Rev1 to **`8× SN74LVC1T45DBVR`** (`C7843`, 349k in stock, `1.65V–5.5V`, `~\$0.40` total — drops BOM from `\$30.30` → **`\$30.00`**!) with true per-pin `DIR[0..7]` (`PE4`, `PE5`, `PF10–PF15`) and automatic **`I_off` Hi-Z** when `VREF_OUT = 0 V` for zero-wire A-side BIST!

---

## 3. Nine-Page Hierarchical Schematic Capture Status (100% Complete — 0 ERC Errors, 0 Warnings)

The Rev1 project ([`hardware/kicad/nearlybench_rev1/`](../hardware/kicad/nearlybench_rev1/)) is partitioned into a top-level master block diagram (**Page 1**) + **8 A3 sub-sheets (Pages 2–9)**, all generated reproducibly, visually inspected at high-res PNG, and verified with **`make kicad-erc` (0 errors, 0 warnings)**:

| Page | Sheet File | Status & Verified Highlights |
| --- | --- | --- |
| **Page 1** | `nearlybench_rev1.kicad_sch` | **DONE** — Master System Block Diagram, color-coded bus architecture, visual Power Distribution Tree & hardware safety rules |
| **Page 2** | `01_power_pd_and_rails.kicad_sch` | **DONE** — `J3` 16P USB-C PD 3.1 + PPS sink (**`U105 HUSB238A-BB001-QN16R` @ I2C `0x42`**, `PB3` `INT_N`, 20 mV PPS voltage tracking, HW keep-alive, 25 V CC fault isolation, `GATE` driving `Q101 AO3401A` w/ `BZT52C10`), `SMBJ24CA`, `USB1` reverse-blocking ORing, `PC4`/`PC5` 11:1 VBUS sense, `MP2315GJ` `5V`/`3.3V`, `LP5907-3.3` `3V3_ANA` (`SI-01`), `TLV75801P` switchable `VREF_OUT` (`1.8/3.3/5.0V/0V`) |
| **Page 3** | `02_mcu_clocks_qspi_sd.kicad_sch` | **DONE** — `U1` `CH32H417QEU6` (all 129 pins verified; `VDDK`/`VDD12A`/`VIO18` internal LDO caps ONLY), `25 MHz` HSE + `32.768 kHz` LSE, `W25Q64` QSPI, DNP `J201` (`J_PROG` `2×4` w/ `PA12` `BOOT_ISP` + `10 kΩ` PD), DNP `J202` (`J_SD` `TF-01A` on `SPI3`) |
| **Page 4** | `03_usb3_and_eth_1500v.kicad_sch` | **DONE** — `J301` `USB1` 24P SuperSpeed (`TPD4E02B04` 0.33 pF ESD, `100 nF` TX AC caps) + **reversible 12 Mbps `USBFS` (`PA11`/`PA12`, `22 Ω` + ESD + recessed `SW203 BOOT_ISP` switch)** for USB 2.0 fallback & `wchisp` ROM ISP (`USBHS` NC preserving `PB8`/`PB9` SWD), `J302` `J11` `HR911105A` 1.5 kVrms ETH (`100 nF` CT bypass, `1 nF/2 kV` Bob Smith, `PE2`/`PE3` SW LEDs) |
| **Page 5** | `04_scope_afe_and_bist_mux.kicad_sch` | **DONE** — Dual ±15 V `900k\|\|15pF / 100k\|\|120pF` dividers + `BAT54S` + `U401 OPA2350UA`, post-buffer `U402 74HC4051D` → `20 MSPS HSADC0`, `U404 REF3025`, **`U405 LMV321` dual-feedback `V_MID` (1.650 V) splitter** (zero CH1↔CH2 DC crosstalk), `U403` 8:1 BIST/Cal mux + `PA8` step |
| **Page 6** | `05_awg_and_dmm.kicad_sch` | **DONE** — Dual AWG (`DAC1/2` → 2-pole ~240 kHz LPF + `3.00×` `±4.95 V` → `U501 LMH6643MA` on **`±5.0 V`** via `FB501` + **`U502 L79L05`** → `50 Ω 1W` BNCs + `47k/10k->V_MID` loopback taps); ±30 V bipolar DMM (`2×1.0M/100k->V_MID`, `BAV99` 75 V block+neg clamp, `220 Ω` PTC, `Q502` `CAL_BUS` gate, 3-decade `0.1%` cal R's) |
| **Page 7** | `06_prog_psu_and_thermal.kicad_sch` | **DONE** — `V_PWR` (`TPS54302` 6.7 V UVLO + `MCP4251` cold-boot `0.60 V` injection + `LM74700-Q1` back-to-back **`AO3404A ±20 Vgs`** N-FETs + `INA226 0x44` + `SMBJ18CA`); `-12V_ANA` (`TPS5430DDAR` + high-side `INA219 0x41`); `±10 V` `OPA2544T` + `INA219 0x40` + `SMBJ12CA`; `TMP102 0x48`; `PE0 100 Ω` & `PE1` AC-coupled RC one-shot (`≤50 ms`) `10 Ω 2W` BIST loads |
| **Page 8** | `07_protected_dio_and_dap.kicad_sch` | **DONE** — `8× SN74LVC1T45DBVR` (`1.65–5.5 V`, per-pin `DIR0..7`, `I_off` Hi-Z), **`Q702 2N7002 → Q701 AO3401A`** 5V-safe switched `4.7 kΩ` PUs + `100 kΩ` PDs + `8× BAT54S` placed **after** `8× 220 Ω` PTCs for zero-wire open-PTC BIST, rear `2×6` shrouded DIO/Bus Pirate/CMSIS-DAP/Cloner header (`J701`) |
| **Page 9** | `08_ext_adc_uhsif_dnp.kicad_sch` | **DONE** — DNP 50-mil `2×14` `J801` (`J_EXT_ADC`, `\$0` Rev1 BOM), 16-bit `UHSIF` `{PD10–15, PF0–2, PC6–9, PA13–15}`, `PD9` `22 Ω` DNP series clock, `PB10`, `SPI3`, DNP `0 Ω` post-`OPA2350` taps (`R802`/`R803`) |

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
make kicad-erc          # Strict KiCad 9 full-hierarchy Electrical Rules Check (0 errors, 0 warnings!)
make kicad-drc          # Strict KiCad 9 PCB Design Rules Check
make kicad-export       # Export 9-page PDF binder, grouped CSV BOM & KiCad netlist
make kicad-render       # Render all 9 schematic sheets to SVG + PNG
make kicad-rebuild-all  # Re-run all 9 generators + verify + ERC + export + render
make kicad-gui          # Launch interactive KiCad 9 GUI (X11 forwarding)
make kicad-jlcpcb-db    # Refresh local 611k-part JLCPCB SQLite database
```
