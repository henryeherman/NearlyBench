# NearlyBench Hardware Workspace

Licensed under **CERN-OHL-P v2** (`../LICENSE-HARDWARE`).

## Contents

- `bom/bom_qty25.csv` — Target Qty 25 JLCPCB PCBA bill of materials (~$38.85 base incl. ADuM3165 24 MHz clock + ~$1.25 BIST/cal; `MCXN947VNL` HLQFP-100).
- `../docs/PINOUT_MCXN947.md` — Audited `MCXN947VNL` (HLQFP-100) 52-signal conflict-free pinout and MCUXpresso Config Tools verification checklist.
- `../docs/CONCEPT_SPEC.md` — Full system engineering specification.

## PCB Layout Guardrails (100 mm × 80 mm, 4-Layer)

1. **Isolation Moat:** Continuous 2.5 mm – 3.0 mm copper keepout across all 4 layers between `GND_HOST` and `GND_ISO` (bridged only by ADuM3165, ISO1640, isolated DC-DC brick, and Y1/Y2 safety caps).
2. **USB HS Routing:** 90 Ω ± 10% differential pair, length matched within 0.15 mm, stubs < 2.0 mm.
3. **Star Ground:** Single-point tie between `AGND` and `GND_ISO` directly beneath AD9288BSTZ-40.
4. **Connector Edge Partitioning:** Left = 4× BNC (CH1, CH2, AWG1, AWG2), Right = 5× 4 mm shrouded banana (V+, V-, V_PWR, GND, DMM), Front = 2×6 0.1" shrouded header (DIO 0–7, VREF_OUT, 3× GND_ISO).
