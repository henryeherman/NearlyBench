// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Zero-allocation GPIO Pull-Up / Pull-Down / Walking-1 / Walking-0 / Tri-State
// Built-In Self-Test (BIST) engine for EOL manufacturing & student diagnostics.
//
// Detects with ZERO external jumper wires:
//   1. Stuck-LOW / short-to-GND / blown ESD diode  (Input + Pull-Up must read 1)
//   2. Stuck-HIGH / short-to-VCC rail              (Input + Pull-Down must read 0)
//   3. Adjacent-pin solder bridges                 (Walking-1 & Walking-0 scan)
//   4. Tri-state charge-hold & RC pull-down decay  (leakage / probe-attached check)
//   5. Rev1 SN74LVC4T245 level-shifter A-side & B-side switchable 4.7k/100k BIST

#pragma once

#include <cstdint>

namespace nearlybench::hal {

enum class GpioPinMode : uint8_t {
  kInputPullUp = 0,
  kInputPullDown = 1,
  kInputFloating = 2,
  kOutputHigh = 3,
  kOutputLow = 4,
};

struct GpioBankOps {
  void* ctx = nullptr;
  void (*set_mode)(void* ctx, uint8_t pin, GpioPinMode mode) = nullptr;
  uint16_t (*read_all)(void* ctx) = nullptr;
  void (*delay_us)(void* ctx, uint32_t us) = nullptr;
};

struct GpioBistResult {
  uint8_t num_pins = 0;
  uint16_t pullup_read = 0;
  uint16_t pulldown_read = 0;
  uint16_t stuck_low_mask = 0;
  uint16_t stuck_high_mask = 0;
  uint16_t bridge_mask = 0;
  uint16_t tristate_fail_mask = 0;
  int8_t bridge_pin_a = -1;
  int8_t bridge_pin_b = -1;
  uint16_t max_decay_steps = 0;
  bool pupd_ok = false;
  bool bridge_ok = false;
  bool tristate_ok = false;

  bool all_ok() const { return pupd_ok && bridge_ok && tristate_ok; }
};

/// Runs Pull-Up, Pull-Down, Walking-1, Walking-0, and Tri-State charge-hold/decay
/// diagnostics across `num_pins` (1..16) using `ops`. Leaves all pins floating.
GpioBistResult RunGpioPinBankBist(const GpioBankOps& ops, uint8_t num_pins);

/// Rev1 PCB SN74LVC4T245 level-shifter end-to-end BIST callbacks:
///   - `set_oe_tristate(ctx, true)` sets OE# HIGH (tri-states shifter for A-side test)
///   - `set_bside_pullup(ctx, true)` turns ON the P-FET-gated 4.7 kOhm VREF_OUT pull-ups
///     (OFF leaves weak 100 kOhm B-side pull-downs active).
struct LevelShifterBistOps {
  GpioBankOps a_side{};
  void (*set_oe_tristate)(void* ctx, bool tristate) = nullptr;
  void (*set_bside_pullup)(void* ctx, bool enabled) = nullptr;
};

struct LevelShifterBistResult {
  GpioBistResult a_side{};
  uint16_t b_side_low_read = 0;   // Expected 0x00 (100k pull-downs)
  uint16_t b_side_high_read = 0;  // Expected all_mask (4.7k pull-ups ON)
  bool b_side_ok = false;

  bool all_ok() const { return a_side.all_ok() && b_side_ok; }
};

/// Executes full A-side (MCU<->shifter) + B-side (shifter<->PTC/ESD/header) BIST.
LevelShifterBistResult RunLevelShifterBist(const LevelShifterBistOps& ops, uint8_t num_pins);

}  // namespace nearlybench::hal
