// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0
//
// WCH CH32H417QEU6 Phase 1 Real-Silicon Analog Engine:
//   - Dual 12-bit Hardware AWG: DAC1 (PA4, J10.3) via TIM4 + DMA2_CH3,
//                               DAC2 (PA5, J10.4) via TIM7 + DMA2_CH4
//   - Simultaneous Dual-Channel 12-bit Scope: ADC1 (Ch4 PA4) + ADC2 (Ch5 PA5)
//     via TIM3 TRGO + DMA1_CH1 (up to 1 MSPS real hardware loopback, zero wires!)
//   - 10-bit High-Speed Scope Burst: HSADC0 (PC0, up to 20 MSPS DMA burst)
//   - DMM & BIST Voltage Sense: ADC1 Ch3 (PA3, J10.2), Ch4 (PA4), Ch5 (PA5),
//     and internal silicon bandgap VREFINT (Ch17, ~1.20 V)

#pragma once

#include <cstddef>
#include <cstdint>

#include "hal/gpio_bist.h"
#include "lab_instrument.pb.h"

namespace nearlybench::hal::ch32h417 {

inline constexpr float kVddaVolts = 3.30f;
inline constexpr float kMidscaleVolts = 1.65f;  // Virtual 0 V center for bipolar AWG/Scope on 0..3.3 V pins

struct AnalogDiag {
  bool initialized = false;
  uint32_t hclk_hz = 120000000u;
  float vrefint_v = 0.0f;
  float dac1_actual_hz = 0.0f;
  float dac2_actual_hz = 0.0f;
};

// Initializes GPIOA/GPIOC analog pins, ADC1/ADC2 calibration, DAC1/DAC2, and HSADC.
void AnalogInit(uint32_t hclk_hz);

// Configures DAC1 (ch=0, PA4) or DAC2 (ch=1, PA5) hardware DMA waveform playback.
// Maps bipolar NearlyBench amplitude/offset around 1.65 V virtual center onto 0..3.3 V.
// Returns actual hardware output frequency in Hz.
float ConfigureAwgChannel(uint8_t ch, const nearlybench_v1_AwgChannelConfig& cfg,
                          const float* custom_lut, size_t custom_len);

// Drives a static 12-bit DC code (0..4095) directly on DAC1 (ch=0) or DAC2 (ch=1).
// Pauses DMA on that channel until ConfigureAwgChannel() is called again.
void SetDacStaticCode(uint8_t ch, uint16_t code_12b);

// Returns a calibrated single-shot voltage reading (0..3.3 V) from ADC1 (ch 0..17).
float ReadAdc1Volts(uint8_t channel, uint8_t avg_samples = 8);

// Returns a calibrated single-shot voltage reading (0..3.3 V) from ADC2 (ch 0..15).
float ReadAdc2Volts(uint8_t channel, uint8_t avg_samples = 8);

// Captures simultaneous dual-channel Scope samples into ch1_v / ch2_v (centered around 0 V
// by subtracting kMidscaleVolts so bipolar AWG loopback reads symmetric ±V).
//   - sample_rate_hz <= 1,000,000:
//       * internal_loopback=true:  TIM3-triggered ADC1(PA4/DAC1) + ADC2(PA5/DAC2) RegSimult DMA
//       * internal_loopback=false: TIM3-triggered ADC1(PA6/J10.5) + ADC2(PA7/J10.6) RegSimult DMA
//   - sample_rate_hz >  1,000,000: HSADC0(PC0, 10-bit up to 20 MSPS) DMA burst on CH1
// Returns true on hardware DMA completion.
bool CaptureScopeDual(uint32_t sample_rate_hz, uint32_t num_samples,
                      float* ch1_v, float* ch2_v, uint32_t* actual_rate_hz,
                      bool internal_loopback = true);

AnalogDiag GetAnalogDiag();

// Runs Pull-Up / Pull-Down / Walking-1 / Walking-0 / Tri-State BIST on the
// 8-bit DIO header bank PD0..PD7 (J5.2, J9.2..8) with zero external wires.
GpioBistResult RunDioBankGpioBist();

// Runs Pull-Up / Pull-Down / Walking-1 / Walking-0 / Tri-State BIST on the
// 4 external analog/probe header pins {PA3, PA6, PA7, PC0}, then restores them
// cleanly to Analog Input mode.
GpioBistResult RunExtProbePinsGpioBist();

}  // namespace nearlybench::hal::ch32h417
