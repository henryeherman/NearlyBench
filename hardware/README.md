# NearlyBench Hardware Workspace

Licensed under **CERN-OHL-P v2** (`../LICENSE-HARDWARE`).

## Contents

- `bom/bom_qty25.csv` — Target Qty 25 JLCPCB PCBA bill of materials (~$41.50 base incl. ADuM3165 24 MHz clock, 2W 5V-USB aux isolated logic DC-DC, 8 MB `W25Q64JVSSIQ` QSPI flash + ~$1.25 BIST/cal; `MCXN947VNL` HLQFP-100).
- `sim/test_analog_circuits.py` — Automated **PySpice + ngspice** analog verification suite (`make spice-test`) covering Scope AFE, AWG LPF/50 Ω stage, DMM ±30V protection, and Bipolar PSU foldback/capacitive stability.
- `sim/README.md` & `sim/generate_plots.py` — Full `ngspice 42` simulation report and plot generator (`make spice-plots`) outputting publication-grade Bode, transfer, fault-clamp, and transient plots in `sim/plots/`.
- `../docs/PINOUT_MCXN947.md` — Audited `MCXN947VNL` (HLQFP-100) 62-PIO conflict-free pinout (including `FLEXSPI0_A` QSPI, `PIO0_6` `ISPMODE_N`, and `PIO1_6` `PG_24V_ISO`) and Bank 0/1 + QSPI flash partition table.
- `../docs/CONCEPT_SPEC.md` — Full system engineering specification.

## PCB Layout Guardrails (~140–160 mm × 90–100 mm 4-Layer PCB in Extruded Aluminum Enclosure)

1. **Enclosure & Heatsinking:** Slides into a standard `160 × 100 × 35–40 mm` (or `140 × 100 × 35 mm`) extruded aluminum enclosure with custom silkscreened FR4 front and rear end-plates, providing EMI shielding and passive heatsinking for `V_PWR` and the bipolar linear stage.
2. **Isolation Moat & Chassis Safety:** Straight-line 2.5 mm – 3.0 mm continuous copper keepout across all 4 layers between `GND_HOST` and `GND_ISO` (bridged only by ADuM3165, ISO1640, isolated DC-DC brick, and Y1/Y2 safety caps). **Never tie the USB-C shell (`GND_HOST`) to the aluminum case** — tie the case solely to `GND_ISO` at one mounting hole (or use insulated BNCs) and maintain an oversized clearance in the non-conductive FR4 rear end-plate around the USB-C cutout.
3. **USB HS Routing:** 90 Ω ± 10% differential pair, length matched within 0.15 mm, stubs < 2.0 mm.
4. **Star Ground:** Single-point tie between `AGND` and `GND_ISO` directly beneath AD9288BSTZ-40.
5. **Connector Edge Partitioning:**
   - **Front Panel (Analog):** 4× right-angle BNC (`CH1`, `CH2`, `AWG1`, `AWG2`, ~15–19 mm pitch) + 5× 4 mm shrouded banana (`V+`, `V-`, `V_PWR`, `GND`, `DMM`, ~15–19 mm pitch).
   - **Rear Panel (Digital & Host):** 1× USB-C (`GND_HOST`) + 1× 2×6 0.1" shrouded header (`DIO 0–7` Logic Analyzer / Bus Pirate / **CMSIS-DAP v2 SWD + Target UART**, `VREF_OUT`, `3× GND_ISO`).
