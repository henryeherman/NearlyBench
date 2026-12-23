# NearlyBench Analog Circuit SPICE Verification (`PySpice` + `ngspice`)

Automated SPICE regression tests verifying NearlyBench's analog front-ends, student-proof protection, and power-stage margins prior to KiCad schematic capture.

## Running

```bash
# Run standalone inside Docker
make spice-test

# Or as part of the full verification suite
make test
```

## Circuits Verified (`test_analog_circuits.py`)

| Test | Circuit | Key Assertions & Pre-Schematic Findings Confirmed |
| --- | --- | --- |
| `test_01` | **Scope AFE AC Flatness** (`900 kΩ \|\| 15 pF` / `100 kΩ \|\| 135 pF` + `OPA2350`) | Exact `-20.00 dB` (10:1) flat within `< ±0.75 dB` to 10 MHz when `74HC4051` gain/coupling mux is placed **after** the unity-gain `OPA2350` buffer. Explicitly proves placing `+30 pF` uncompensated mux capacitance directly on the 1 MΩ node causes `> 1.2 dB` HF droop. |
| `test_02` | **Scope AFE ±15V / ±30V Fault Clamp** (`BAT54S` to `3.3V` / `GND_ISO`) | Input node clamped safely within `[-0.50V, +3.80V]` with `< 10 mA` fault current (well under BAT54S 200 mA rating). |
| `test_03` | **AWG Stage** (`0..3.3V` DAC → ±5V diff amp → `250 kHz` Sallen-Key LPF → `LMH6643` → `50 Ω`) | Exact `±5.0V` Hi-Z (`±2.5V` into 50 Ω), `200 kHz` BIST sweep in passband (`> -2.5 dB`), `1 MSPS` DAC image rejected `> 22 dB`, and dead-short at `+5V` = `100 mA` / `0.50W` (confirms **≥ 1W** pulse-rated 50 Ω termination or 2× 100 Ω 0.5W in parallel on BOM). |
| `test_04` | **Student-Proof DMM Front-End** (`100 µA` excitation, `BAT54` blocking diode + `GND_ISO` negative clamp, `220 Ω` PTC, `900 kΩ / 100 kΩ` sense divider) | `< 0.5%` resistance linearity across `100 Ω – 10.00 kΩ` (Kelvin sensing past PTC/diode), and direct `±30V` fault in Ohms mode keeps both `ADC0` and the excitation node safely within `[-0.50V, +3.80V]` (SPICE caught the need for a `BAT54S` negative clamp on `exc_node` under `-30V`!). |
| `test_05` | **Bipolar PSU (`V+`) Hardware Limit & Capacitive Stability** (`R_sense = 2.7 Ω`, `R_base = 1 kΩ`, `C_comp = 10 nF`) | `+5.00V @ 100 mA` nominal regulation, `~320 mA` hardware short-circuit current clamp (`~3.7W` transient pass heat before firmware foldback -> confirms silicone thermal pad to extruded aluminum case), and damped settling (`< 5 mV` tail ripple) into a `100 µF` breadboard capacitor. |
