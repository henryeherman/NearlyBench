// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0

#include "hal/gpio_bist.h"

namespace nearlybench::hal {

namespace {

inline void Delay(const GpioBankOps& ops, uint32_t us) {
  if (ops.delay_us != nullptr) {
    ops.delay_us(ops.ctx, us);
  }
}

void SetAllPins(const GpioBankOps& ops, uint8_t num_pins, GpioPinMode mode) {
  for (uint8_t p = 0; p < num_pins; ++p) {
    ops.set_mode(ops.ctx, p, mode);
  }
}

}  // namespace

GpioBistResult RunGpioPinBankBist(const GpioBankOps& ops, uint8_t num_pins) {
  GpioBistResult res{};
  if (ops.set_mode == nullptr || ops.read_all == nullptr || num_pins == 0u || num_pins > 16u) {
    return res;
  }

  res.num_pins = num_pins;
  const uint16_t all_mask =
      (num_pins == 16u) ? 0xFFFFu : static_cast<uint16_t>((1u << num_pins) - 1u);

  // 1. Stuck-LOW / Short-to-GND check: all pins Input + Pull-Up -> must read all 1s
  SetAllPins(ops, num_pins, GpioPinMode::kInputPullUp);
  Delay(ops, 25);
  res.pullup_read = ops.read_all(ops.ctx) & all_mask;
  res.stuck_low_mask = static_cast<uint16_t>(all_mask & ~res.pullup_read);

  // 2. Stuck-HIGH / Short-to-VCC check: all pins Input + Pull-Down -> must read all 0s
  SetAllPins(ops, num_pins, GpioPinMode::kInputPullDown);
  Delay(ops, 25);
  res.pulldown_read = ops.read_all(ops.ctx) & all_mask;
  res.stuck_high_mask = res.pulldown_read;
  res.pupd_ok = (res.stuck_low_mask == 0u) && (res.stuck_high_mask == 0u);

  // 3. Walking-1 solder-bridge scan: drive pin k HIGH while others are Input + Pull-Down
  for (uint8_t k = 0; k < num_pins; ++k) {
    SetAllPins(ops, num_pins, GpioPinMode::kInputPullDown);
    ops.set_mode(ops.ctx, k, GpioPinMode::kOutputHigh);
    Delay(ops, 20);
    const uint16_t got = ops.read_all(ops.ctx) & all_mask;
    const uint16_t expected = static_cast<uint16_t>(1u << k);
    const uint16_t diff = static_cast<uint16_t>(got ^ expected);
    if (diff != 0u) {
      res.bridge_mask |= diff;
      if (res.bridge_pin_a < 0) {
        res.bridge_pin_a = static_cast<int8_t>(k);
        for (uint8_t j = 0; j < num_pins; ++j) {
          if (j != k && ((diff >> j) & 1u)) {
            res.bridge_pin_b = static_cast<int8_t>(j);
            break;
          }
        }
      }
    }
  }

  // 4. Walking-0 solder-bridge scan: drive pin k LOW while others are Input + Pull-Up
  for (uint8_t k = 0; k < num_pins; ++k) {
    SetAllPins(ops, num_pins, GpioPinMode::kInputPullUp);
    ops.set_mode(ops.ctx, k, GpioPinMode::kOutputLow);
    Delay(ops, 20);
    const uint16_t got = ops.read_all(ops.ctx) & all_mask;
    const uint16_t expected = static_cast<uint16_t>(all_mask & ~(1u << k));
    const uint16_t diff = static_cast<uint16_t>(got ^ expected);
    if (diff != 0u) {
      res.bridge_mask |= diff;
      if (res.bridge_pin_a < 0) {
        res.bridge_pin_a = static_cast<int8_t>(k);
        for (uint8_t j = 0; j < num_pins; ++j) {
          if (j != k && ((diff >> j) & 1u)) {
            res.bridge_pin_b = static_cast<int8_t>(j);
            break;
          }
        }
      }
    }
  }
  res.bridge_ok = (res.bridge_mask == 0u);

  // 5. Tri-state charge-hold & RC pull-down/pull-up transition check
  SetAllPins(ops, num_pins, GpioPinMode::kInputFloating);
  for (uint8_t k = 0; k < num_pins; ++k) {
    const uint16_t bit = static_cast<uint16_t>(1u << k);
    bool pin_ok = true;

    // Charge HIGH -> switch to tri-state (must briefly hold HIGH) -> pull-down decay to 0
    ops.set_mode(ops.ctx, k, GpioPinMode::kOutputHigh);
    Delay(ops, 5);
    ops.set_mode(ops.ctx, k, GpioPinMode::kInputFloating);
    if ((ops.read_all(ops.ctx) & bit) == 0u) {
      pin_ok = false;
    }
    ops.set_mode(ops.ctx, k, GpioPinMode::kInputPullDown);
    bool decayed_low = false;
    for (uint16_t step = 1; step <= 64u; ++step) {
      Delay(ops, 1);
      if ((ops.read_all(ops.ctx) & bit) == 0u) {
        decayed_low = true;
        if (step > res.max_decay_steps) {
          res.max_decay_steps = step;
        }
        break;
      }
    }
    if (!decayed_low) {
      pin_ok = false;
    }

    // Discharge LOW -> switch to tri-state (must briefly hold LOW) -> pull-up rise to 1
    ops.set_mode(ops.ctx, k, GpioPinMode::kOutputLow);
    Delay(ops, 5);
    ops.set_mode(ops.ctx, k, GpioPinMode::kInputFloating);
    if ((ops.read_all(ops.ctx) & bit) != 0u) {
      pin_ok = false;
    }
    ops.set_mode(ops.ctx, k, GpioPinMode::kInputPullUp);
    bool rose_high = false;
    for (uint16_t step = 1; step <= 64u; ++step) {
      Delay(ops, 1);
      if ((ops.read_all(ops.ctx) & bit) != 0u) {
        rose_high = true;
        break;
      }
    }
    if (!rose_high) {
      pin_ok = false;
    }

    if (!pin_ok) {
      res.tristate_fail_mask |= bit;
    }
    ops.set_mode(ops.ctx, k, GpioPinMode::kInputFloating);
  }
  res.tristate_ok = (res.tristate_fail_mask == 0u);

  return res;
}

LevelShifterBistResult RunLevelShifterBist(const LevelShifterBistOps& ops, uint8_t num_pins) {
  LevelShifterBistResult out{};
  if (ops.a_side.set_mode == nullptr || ops.a_side.read_all == nullptr ||
      num_pins == 0u || num_pins > 16u) {
    return out;
  }

  const uint16_t all_mask =
      (num_pins == 16u) ? 0xFFFFu : static_cast<uint16_t>((1u << num_pins) - 1u);

  // Phase A: Tri-state SN74LVC4T245 (OE#=HIGH) and run full MCU A-side PU/PD/Walking/Tri-State
  if (ops.set_bside_pullup != nullptr) {
    ops.set_bside_pullup(ops.a_side.ctx, false);
  }
  if (ops.set_oe_tristate != nullptr) {
    ops.set_oe_tristate(ops.a_side.ctx, true);
  }
  Delay(ops.a_side, 10);
  out.a_side = RunGpioPinBankBist(ops.a_side, num_pins);

  // Phase B: Enable shifter in B->A input mode (OE#=LOW) with MCU pins floating;
  // toggle switchable 4.7 kOhm VREF_OUT pull-ups OFF (100k pull-downs -> 0x00) vs ON (-> all_mask).
  SetAllPins(ops.a_side, num_pins, GpioPinMode::kInputFloating);
  if (ops.set_oe_tristate != nullptr) {
    ops.set_oe_tristate(ops.a_side.ctx, false);
  }
  if (ops.set_bside_pullup != nullptr) {
    ops.set_bside_pullup(ops.a_side.ctx, false);
  }
  Delay(ops.a_side, 30);
  out.b_side_low_read = ops.a_side.read_all(ops.a_side.ctx) & all_mask;

  if (ops.set_bside_pullup != nullptr) {
    ops.set_bside_pullup(ops.a_side.ctx, true);
  }
  Delay(ops.a_side, 30);
  out.b_side_high_read = ops.a_side.read_all(ops.a_side.ctx) & all_mask;

  if (ops.set_bside_pullup != nullptr) {
    ops.set_bside_pullup(ops.a_side.ctx, false);
  }
  out.b_side_ok = (out.b_side_low_read == 0u) && (out.b_side_high_read == all_mask);
  return out;
}

}  // namespace nearlybench::hal
