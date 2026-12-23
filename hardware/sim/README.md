# NearlyBench Analog Circuit SPICE Verification (`PySpice` + `ngspice 42`)

Automated SPICE regression tests and plots verifying NearlyBench's analog front-ends, student-proof protection, and power-stage margins prior to KiCad schematic capture.

## Running

```bash
# Run automated pass/fail SPICE assertions inside Docker
make spice-test

# Regenerate all PNG plots & JSON summary in hardware/sim/plots/
make spice-plots

# Or run as part of the full verification suite
make test
```

---

## Simulated Results & Plots (`ngspice 42` + `PySpice 1.5`)

### 1. Oscilloscope AFE — 10:1 Compensated Divider Flatness & ±30V Clamping

![Scope AFE Bode & Fault Clamping](plots/01_scope_afe_bode.png)

- **Clean post-buffer mux (`900 kΩ || 15 pF` / `100 kΩ || 135 pF` → `OPA2350`):** `-20.00 dB @ 100 Hz`, `-20.29 dB @ 10 MHz` (**Δ = `-0.29 dB`**).
- **High-Z mux trap (`+30 pF` uncompensated `74HC4051` on the 1 MΩ node):** `-21.88 dB @ 10 MHz` (**`-1.88 dB` droop**), confirming the gain/coupling mux must sit **after** the unity-gain `OPA2350` buffer.
- **Fault clamping (`BAT54S` to `3.3V`/`GND_ISO`):** `+15V → +3.54V (1.1 mA)`, `-15V → -0.24V (1.5 mA)`, `+30V → +3.56V (2.6 mA)`, `-30V → -0.27V (3.0 mA)` — safely inside `OPA2350` limits with `< 3 mA` diode current.

---

### 2. AWG Reconstruction Filter, Bipolar Level-Shift & 50 Ω Output Stage

![AWG Sallen-Key LPF & Level Shift](plots/02_awg_lpf_and_transfer.png)

- **2nd-order Sallen-Key Butterworth LPF (`fc = 250 kHz`):** `10 kHz = 0.00 dB`, `200 kHz (BIST sweep top) = -1.36 dB`, `1 MHz (DAC sampling image) = -23.90 dB`.
- **Bipolar level-shift (`0.0–3.3V` DAC):** Exact `-5.00V .. +5.00V` into Hi-Z (`-2.50V .. +2.50V` into `50 Ω`).
- **Indefinite dead-short @ `+5.0V`:** `I_short = 100.0 mA`, `P_50R = 0.500 W` — confirms sizing the series `50 Ω` termination as **≥ 1W** (e.g., 2512 pulse-rated or 2× `100 Ω 0.5W` in parallel).

---

### 3. Student-Proof DMM V/Ω Front-End & ±30V Fault Survival

![DMM Ohms Linearity & ±30V Faults](plots/03_dmm_ohms_and_faults.png)

- **Ohms linearity (`100 Ω – 20 kΩ`, including `10.00 kΩ` BIST golden reference):** `< 0.21%` max error using Kelvin voltage sensing downstream of the `220 Ω` PTC and `BAT54` blocking diode.
- **±30V fault in Ohms mode (SPICE catch):**
  - `+30V`: `V_adc = +3.000V`, `V_exc = +3.300V`.
  - `-30V` **without negative clamp on `exc_node`:** blocking diode forward-biases and pulls `exc_node` to **`-17.30V`**.
  - `-30V` **with `BAT54S` clamp to `GND_ISO` on `exc_node`:** `V_adc = -0.137V`, `V_exc = -0.241V` (completely safe).

---

### 4. Bipolar PSU (`V+`) Hardware Current Limit & `100 µF` Capacitive Stability

![Bipolar PSU V-I Curve & 100uF Step](plots/04_psu_foldback_and_step.png)

- **Load regulation & short-circuit limit (`R_sense = 2.7 Ω`, `R_base = 1 kΩ`):** Flat `+5.000V` regulation to `235+ mA`, smooth knee limiting at **`332.6 mA`** under a dead short (`~3.86 W` transient pass dissipation prior to firmware foldback → thermal-pad coupled to the extruded aluminum enclosure).
- **Step response (`0 → +5.0V`) into `100 µF || 50 Ω` breadboard load (`C_comp = 10 nF`):** Damped settling with `V_peak = 5.33V` and `1.82 mV` tail ripple (no sustained oscillation).
