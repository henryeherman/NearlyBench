# NearlyBench Hardware Workspace

Licensed under **CERN-OHL-P v2** (`../LICENSE-HARDWARE`).

## Contents

- [`bom/bom_qty25.csv`](bom/bom_qty25.csv) — **Plan of Record (POR) `WCH CH32H417QEU6`** Qty 25 JLCPCB PCBA bill of materials (**~\$30.30 est.**, target \$25–\$32; includes `+$0.40` Rev1 BIST/Cal/Thermal package: switched `100 Ω`/`10 Ω` RC-guarded dummy loads, 3-decade `100 Ω/10 kΩ/100 kΩ` DMM cal resistors + 8:1 cal mux, `PA8` fast-edge step injection, `TMP102`/`LM75A`, and `VBUS_5V`/`VBUS_PD` dividers; **excludes user-supplied Class II 30W–65W USB-C PD wall brick** required for floating operation). Rev1 locks Scope acquisition to the internal `20 MSPS` `HSADC0` + dual 12-bit `ADC1`/`ADC2` (external dual ADC such as `AD9288BSTZ-40` over 32-bit `UHSIF` is deferred to Rev2/Pro via 50-mil DNP `J_EXT_ADC`).
- [`bom/bom_mcxn947_legacy.csv`](bom/bom_mcxn947_legacy.csv) — **Archived Legacy BOM** for the Alternative Design NXP `MCXN947VNL` (HLQFP-100) 1.5 kV on-board USB-isolated variant (~\$54.65 with Mornsun 30W `URB2424YMD-30WR3`, `ADuM3165`, `ISO1640`, `HUSB238`, and external `AD9288BSTZ-40`).
- [`../docs/PINOUT_CH32H417.md`](../docs/PINOUT_CH32H417.md) — Audited **POR `WCH CH32H417QEU6` (QFN-128)** 87-signal zero-conflict pinout, WCH `libUHSIF.a` 16-bit `UHSIF` audit (`PF0`/`PF2` ETH LED move, `PD9` `CLKREMAP3`), and **50-mil (`1.27 mm`) `J_EXT_ADC` DNP 28-pin header** pinmap.
- [`../docs/SELF_TEST_AND_CALIBRATION.md`](../docs/SELF_TEST_AND_CALIBRATION.md) — Complete **17-item Self-Test (BIST) & Self-Calibration Coverage Matrix**, 3-decade DMM calibration, RC-guarded dummy loads, `PA8` fast-edge step BIST, `TMP102`/`VBUS` diagnostics, and \$0-BOM test ideas.
- [`../docs/SCHEMATIC_CHECKLIST_CH32H417.md`](../docs/SCHEMATIC_CHECKLIST_CH32H417.md) — Mandatory **Rev1 KiCad Schematic Capture & Pre-Layout Checklist** (`USB1` 90 Ω USBSS + Pin 1 VBUS safety, `J3` `PB3`/`PB4` PD + `SMBJ24CA`/`AO3401A`, `J11` `HR911105A` 1.5 kV Ethernet, `LM74700-Q1` ideal diode + `SMBJ18CA`/`12CA`, post-buffer `74HC4051` AFE, `SN74LVC4T245` DIO + switchable pull-ups, `J_EXT_ADC` 50-mil DNP header, preserved `PB8`/`PB9` SWD, thermal pads, and `SI-01` mitigations).
- [`../docs/HARDWARE_DIAGRAMS.md`](../docs/HARDWARE_DIAGRAMS.md) — Power-only, communication bus, and software architecture diagrams plus `SI-01` HSADC/Ethernet layout watchlist.
- [`sim/test_analog_circuits.py`](sim/test_analog_circuits.py) — Automated **PySpice + ngspice** analog verification suite (`make spice-test`) covering Scope AFE, AWG LPF/50 Ω stage, DMM ±30V protection, and Bipolar PSU foldback/capacitive stability.
- [`sim/README.md`](sim/README.md) & [`sim/generate_plots.py`](sim/generate_plots.py) — Full `ngspice 42` simulation report and plot generator (`make spice-plots`) outputting publication-grade Bode, transfer, fault-clamp, and transient plots in [`sim/plots/`](sim/plots/).
- [`../docs/PINOUT_MCXN947.md`](../docs/PINOUT_MCXN947.md) — Archived Alternative Design `MCXN947VNL` (HLQFP-100) 62-PIO pinout audit.
- [`../docs/CONCEPT_SPEC.md`](../docs/CONCEPT_SPEC.md) — Full system engineering specification.

## Rev1 PCB Layout Guardrails (`~140 × 95 mm` 4-Layer PCB in Extruded Aluminum Enclosure)

1. **Enclosure & Heatsinking:** Slides into a standard `140–160 × 100 × 35 mm` extruded aluminum enclosure with custom silkscreened FR4 front and rear end-plates, providing EMI shielding and passive heatsinking via `1–2 mm` silicone thermal pads coupling `OPA2544T` (`V+`/`V-`) and the `V_PWR` 3A buck to the enclosure wall.
2. **1.5 kV Ethernet Isolation (`J11` `HR911105A`):** Maintain a continuous `≥2.5 mm` copper keepout across all 4 PCB layers between `J11` cable-side pins/shield and board `GND` (with an oversized cutout in the rear FR4 end-plate so the RJ45 shell never shorts to the aluminum case). Pair with a user-supplied **Class II (2-prong, double-insulated) 30W–65W USB-C PD wall brick** on `J3` for full floating bench operation.
3. **`USB1` 5 Gbps USBSS & `J11` 100M Ethernet Routing:** Route `SSTX±`/`SSRX±` as `90 Ω ±10%` differential pairs (100 nF AC caps on `SSTX±`, skew `<0.15 mm`, Pin 1 `VBUS` reverse-blocked from `J3` PD rail); route `MDIT±`/`MDIR±` as `100 Ω ±10%` pairs outward/left away from `PC0` (`HSADC0`) and `VREFP`.
4. **Low-Noise Analog Domain (`SI-01` Mitigation):** Power `VDD_3.3A` (`VDDA`) via dedicated `LP5907-3.3` + `BLM18PG121SN1` ferrite bead; keep `22–47 Ω + 47–100 pF` C0G RC filters `<3 mm` from `PC0`/`PA6`/`PA7` with stitched L1 `GND` guards separating `HSADC` from Ethernet pins 12–15.
5. **Connector Edge Partitioning:**
   - **Front Panel (Analog):** 4× right-angle BNC (`CH1`, `CH2`, `AWG1`, `AWG2`, `~15–19 mm` pitch) + 5× 4 mm shrouded banana (`V+`, `V-`, `V_PWR`, `GND`, `DMM`, `~15–19 mm` pitch).
   - **Rear Panel (Digital & Power):** `USB1` (USB 3.0 Type-C data) + `J3` (power-only USB-C PD sink) + `J11` (`HR911105A` 1.5 kV Ethernet) + `2×6` `0.1"` shrouded `DIO 0–7` header (Logic Analyzer / Bus Pirate / **CMSIS-DAP v2 SWD + Target UART**, `VREF_OUT`, `3× GND`), plus preserved internal `PB8`/`PB9` SWD header for `wlink` flashing.
