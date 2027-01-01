// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0

#include "hal/drivers/ch32h417_analog.h"

#include <zephyr/kernel.h>

#include <algorithm>
#include <cmath>
#include <cstring>

#include <hal_ch32fun.h>

namespace nearlybench::hal::ch32h417 {

namespace {

constexpr float kPi = 3.14159265358979323846f;
constexpr size_t kDacLutSize = 256;
constexpr size_t kMaxScopeSamples = 1536;  // Oversized raw window for trigger pre/post alignment

// DMA-accessible shared HB/AXI SRAM region (0x20150000..0x20157FFF).
// V5F .bss/.data live in CPU-local DTCM (0x200C0400), whereas DMA1/DMA2/HSADC
// access main shared SRAM (0x20100000..0x2017FFFF; V3F minimal uses <16 KB at 0x20110100).
volatile uint16_t* const g_dac1_lut = reinterpret_cast<volatile uint16_t*>(0x20150000u);
volatile uint16_t* const g_dac2_lut = reinterpret_cast<volatile uint16_t*>(0x20150400u);
volatile uint32_t* const g_adc_dual_buf = reinterpret_cast<volatile uint32_t*>(0x20151000u);
volatile uint16_t* const g_hsadc_buf0 = reinterpret_cast<volatile uint16_t*>(0x20154000u);
volatile uint16_t* const g_hsadc_buf1 = reinterpret_cast<volatile uint16_t*>(0x20155000u);

// CH32H417 DMAMUX request IDs (from openwch/ch32h417 reference SDK)
constexpr uint32_t kDmaReqDac1 = 0x67u;
constexpr uint32_t kDmaReqDac2 = 0x68u;
constexpr uint32_t kDmaReqAdc1 = 0x78u;

// CH32H417 DAC trigger encodings (bits [5:2] of DAC->CTLR per channel)
constexpr uint32_t kDacTrigT4Trgo = 0x0000002Cu;
constexpr uint32_t kDacTrigT7Trgo = 0x00000014u;
constexpr uint32_t kDacChMask = 0x00001FFFu;  // EN | BOFF | TEN | TSEL | WAVE | MAMP | DMAEN

// CH32H417 ADC mode & trigger encodings
constexpr uint32_t kAdcModeIndependent = 0x00000000u;
constexpr uint32_t kAdcModeRegSimult = 0x00060000u;
constexpr uint32_t kAdcTrigT3Trgo = 0x00080000u;
constexpr uint32_t kAdcTrigNone = 0x000E0000u;

AnalogDiag g_diag{};

inline void SetDmaMux(uint8_t mux_ch_idx, uint32_t req_id) {
  volatile uint32_t* reg = nullptr;
  uint8_t shift = 0;
  if (mux_ch_idx <= 3) {
    reg = &DMAMUX->CFGR0_3;
    shift = static_cast<uint8_t>(mux_ch_idx * 8u);
  } else if (mux_ch_idx <= 7) {
    reg = &DMAMUX->CFGR4_7;
    shift = static_cast<uint8_t>((mux_ch_idx - 4u) * 8u);
  } else if (mux_ch_idx <= 11) {
    reg = &DMAMUX->CFGR8_11;
    shift = static_cast<uint8_t>((mux_ch_idx - 8u) * 8u);
  } else if (mux_ch_idx <= 15) {
    reg = &DMAMUX->CFGR12_15;
    shift = static_cast<uint8_t>((mux_ch_idx - 12u) * 8u);
  } else {
    return;
  }
  uint32_t v = *reg;
  v &= ~(0x7Fu << shift);
  v |= ((req_id - 1u) & 0x7Fu) << shift;
  *reg = v;
}

inline void SetPinAnalog(GPIO_TypeDef* port, uint8_t pin) {
  if (pin < 8) {
    port->CFGLR &= ~(0xFu << (pin * 4u));  // CNF=00 (Analog), MODE=00 (Input)
  } else {
    port->CFGHR &= ~(0xFu << ((pin - 8u) * 4u));
  }
}

// Configures a 16-bit timer (TIM3, TIM4, TIM7) for exact update TRGO frequency.
// Returns actual achieved TRGO frequency in Hz.
float ConfigureTimerTrgo(TIM_TypeDef* tim, uint32_t tim_clk_hz, float target_hz) {
  if (target_hz < 1.0f) target_hz = 1.0f;
  const float max_hz = static_cast<float>(tim_clk_hz) / 4.0f;
  if (target_hz > max_hz) target_hz = max_hz;

  uint32_t total_ticks = static_cast<uint32_t>(
      static_cast<float>(tim_clk_hz) / target_hz + 0.5f);
  if (total_ticks < 4u) total_ticks = 4u;

  uint32_t psc = 0;
  uint32_t arr = total_ticks - 1u;
  if (arr > 0xFFFFu) {
    psc = (total_ticks + 0xFFFFu) / 0x10000u - 1u;
    if (psc > 0xFFFFu) psc = 0xFFFFu;
    arr = total_ticks / (psc + 1u);
    if (arr > 0u) arr -= 1u;
    if (arr > 0xFFFFu) arr = 0xFFFFu;
  }

  tim->CTLR1 = (1u << 2);  // URS = 1: only counter overflow generates TRGO (not SWEVGR UG)
  tim->PSC = static_cast<uint16_t>(psc);
  tim->ATRLR = static_cast<uint16_t>(arr);
  tim->CNT = 0;
  tim->CTLR2 = 0x0020u;  // MMS = 010: Update event selected as TRGO
  tim->SWEVGR = 0x0001u;  // UG: latch PSC/ATRLR immediately without triggering TRGO
  tim->INTFR = 0;
  tim->CTLR1 = (1u << 2) | 0x0001u;  // URS = 1 | CEN = 1

  return static_cast<float>(tim_clk_hz) /
         (static_cast<float>(psc + 1u) * static_cast<float>(arr + 1u));
}

inline void SetAdcSampleTime(ADC_TypeDef* adc, uint8_t ch, uint8_t mode_3b) {
  const uint32_t m = mode_3b & 0x7u;
  if (ch < 10u) {
    const uint32_t shift = ch * 3u;
    adc->SAMPTR2 = (adc->SAMPTR2 & ~(0x7u << shift)) | (m << shift);
  } else if (ch <= 17u) {
    const uint32_t shift = (ch - 10u) * 3u;
    adc->SAMPTR1 = (adc->SAMPTR1 & ~(0x7u << shift)) | (m << shift);
  }
}

void CalibrateAdc(ADC_TypeDef* adc) {
  adc->CTLR1 = kAdcModeIndependent;
  adc->CTLR2 = ADC_ADON | kAdcTrigNone | (1u << 7);  // LowPowerMode enabled for <=15 MHz
  k_busy_wait(10);
  adc->CTLR2 |= ADC_RSTCAL;
  for (uint32_t i = 0; i < 100000u && (adc->CTLR2 & ADC_RSTCAL); ++i) {
  }
  adc->CTLR2 |= ADC_CAL;
  for (uint32_t i = 0; i < 100000u && (adc->CTLR2 & ADC_CAL); ++i) {
  }
}

uint16_t VoltsToDacCode(float v_bipolar) {
  const float v_pin = std::clamp(kMidscaleVolts + v_bipolar, 0.05f, kVddaVolts - 0.05f);
  const float code = (v_pin / kVddaVolts) * 4095.0f;
  return static_cast<uint16_t>(std::clamp(code + 0.5f, 0.0f, 4095.0f));
}

float AdcCodeToVolts(uint16_t code_12b) {
  return (static_cast<float>(code_12b & 0x0FFFu) / 4095.0f) * kVddaVolts;
}

}  // namespace

void AnalogInit(uint32_t hclk_hz) {
  g_diag.hclk_hz = hclk_hz ? hclk_hz : 120000000u;

  // 1. Enable peripheral clocks WITHOUT touching PPRE2 (so USART1 stays locked at 115200!)
  RCC->HBPCENR |= RCC_DMA1EN | RCC_DMA2EN;
  RCC->HB2PCENR |= RCC_IOPAEN | RCC_IOPCEN | RCC_ADC1EN | RCC_ADC2EN | RCC_HSADCEN;
  RCC->HB1PCENR |= RCC_HB1Periph_DAC | RCC_HB1Periph_TIM3 |
                   RCC_HB1Periph_TIM4 | RCC_HB1Periph_TIM7;

  // ADC clock source = HCLK / 8 (= 15 MHz @ 120 MHz HCLK); preserve PPRE2 bits!
  RCC->CFGR0 &= ~RCC_ADCSRC;
  RCC->CFGR0 = (RCC->CFGR0 & ~RCC_ADCPRE) | (3u << 14);  // RCC_HCLK_ADCPRE_DIV8

  // HSADC clock source = USBHSPLL (480 MHz)
  RCC->CFGR2 = (RCC->CFGR2 & ~RCC_HSADCSRC) | (2u << 28);

  // 2. Configure analog pins:
  //    PA3 = ADC1_CH3 (DMM), PA4 = DAC1 / ADC1_CH4 (AWG1 / Internal Loopback CH1),
  //    PA5 = DAC2 / ADC2_CH5 (AWG2 / Internal Loopback CH2),
  //    PA6 = ADC1_CH6 (External Scope CH1, J10.5),
  //    PA7 = ADC2_CH7 (External Scope CH2, J10.6),
  //    PC0 = HSADC0 (20 MSPS burst)
  SetPinAnalog(GPIOA, 3);
  SetPinAnalog(GPIOA, 4);
  SetPinAnalog(GPIOA, 5);
  SetPinAnalog(GPIOA, 6);
  SetPinAnalog(GPIOA, 7);
  SetPinAnalog(GPIOC, 0);

  // 3. Reset & calibrate ADC1 and ADC2
  RCC->HB2PRSTR |= (1u << 9) | (1u << 10);   // ADC1RST | ADC2RST
  RCC->HB2PRSTR &= ~((1u << 9) | (1u << 10));
  CalibrateAdc(ADC1);
  CalibrateAdc(ADC2);
  // Enable internal VREFINT/Temp sensor channel on ADC1
  ADC1->CTLR2 |= ADC_TSVREFE;

  // 4. Initialize DAC1 & DAC2 at midscale (1.65 V) with output buffer enabled (BOFF=0)
  DAC->CTLR = DAC_EN1 | (DAC_EN1 << 16);
  DAC->R12BDHR1 = 2048u;
  DAC->R12BDHR2 = 2048u;
  k_busy_wait(20);

  // 5. Mark initialized and measure real internal silicon VREFINT (~1.20 V)
  g_diag.initialized = true;
  g_diag.vrefint_v = ReadAdc1Volts(17, 16);
}

void SetDacStaticCode(uint8_t ch, uint16_t code_12b) {
  if (!g_diag.initialized) return;
  const uint16_t clamped = static_cast<uint16_t>(code_12b & 0x0FFFu);
  if (ch == 0) {
    TIM4->CTLR1 = 0;
    DMA2_Channel3->CFGR &= ~1u;
    DAC->CTLR = (DAC->CTLR & ~kDacChMask) | DAC_EN1;  // buffer ON, no trigger, no DMA
    DAC->R12BDHR1 = clamped;
    g_diag.dac1_actual_hz = 0.0f;
  } else {
    TIM7->CTLR1 = 0;
    DMA2_Channel4->CFGR &= ~1u;
    DAC->CTLR = (DAC->CTLR & ~(kDacChMask << 16)) | (DAC_EN1 << 16);
    DAC->R12BDHR2 = clamped;
    g_diag.dac2_actual_hz = 0.0f;
  }
}

float ConfigureAwgChannel(uint8_t ch, const nearlybench_v1_AwgChannelConfig& cfg,
                          const float* custom_lut, size_t custom_len) {
  if (!g_diag.initialized || ch > 1) return 0.0f;

  // Disabled or DC -> clean static DAC output
  if (!cfg.enabled || cfg.waveform == nearlybench_v1_WaveformType_WAVEFORM_DC) {
    const float v = cfg.enabled ? cfg.offset_v : 0.0f;
    SetDacStaticCode(ch, VoltsToDacCode(v));
    return 0.0f;
  }

  // Choose LUT length to stay comfortably inside 12-bit DAC settling (~1 MSPS max update)
  float freq_hz = std::clamp(cfg.frequency_hz, 1.0f, 200000.0f);
  size_t lut_len = kDacLutSize;
  if (freq_hz > 4000.0f) lut_len = 64;
  if (freq_hz > 25000.0f) lut_len = 32;
  if (freq_hz > 80000.0f) lut_len = 16;

  volatile uint16_t* lut = (ch == 0) ? g_dac1_lut : g_dac2_lut;
  const float amp = cfg.amplitude_vpp * 0.5f;
  const float off = cfg.offset_v;
  const float duty = std::clamp(cfg.duty_cycle > 0.01f ? cfg.duty_cycle : 0.5f, 0.05f, 0.95f);

  for (size_t i = 0; i < lut_len; ++i) {
    const float phase = static_cast<float>(i) / static_cast<float>(lut_len);
    float norm = 0.0f;
    switch (cfg.waveform) {
      case nearlybench_v1_WaveformType_WAVEFORM_SINE:
        norm = std::sin(2.0f * kPi * phase);
        break;
      case nearlybench_v1_WaveformType_WAVEFORM_SQUARE:
        norm = (phase < duty) ? 1.0f : -1.0f;
        break;
      case nearlybench_v1_WaveformType_WAVEFORM_TRIANGLE:
        norm = 1.0f - 4.0f * std::fabs(phase - 0.5f);
        break;
      case nearlybench_v1_WaveformType_WAVEFORM_RAMP:
        norm = 2.0f * phase - 1.0f;
        break;
      case nearlybench_v1_WaveformType_WAVEFORM_ARBITRARY:
        if (custom_lut && custom_len > 0) {
          const size_t idx = (i * custom_len) / lut_len;
          norm = std::clamp(custom_lut[idx], -1.0f, 1.0f);
        }
        break;
      default:
        norm = 0.0f;
        break;
    }
    lut[i] = VoltsToDacCode(off + amp * norm);
  }

  // Ensure writes to shared SRAM are visible to DMA2 before enabling channel
  __asm__ volatile("fence rw, rw" ::: "memory");

  const float target_sample_hz = freq_hz * static_cast<float>(lut_len);

  if (ch == 0) {
    TIM4->CTLR1 = 0;
    DMA2_Channel3->CFGR = 0;
    DMA2->INTFCR = 0x00000F00u;  // Clear CH3 flags

    // Configure DMA2_Channel3: 16-bit mem -> 16-bit periph, circular, M2P
    DMA2_Channel3->PADDR = reinterpret_cast<uint32_t>(&DAC->R12BDHR1);
    DMA2_Channel3->MADDR = reinterpret_cast<uint32_t>(lut);
    DMA2_Channel3->CNTR = static_cast<uint32_t>(lut_len);
    // DIR=1(M2P, bit4), CIRC=1(bit5), MINC=1(bit7), PSIZE=16b(1<<8), MSIZE=16b(1<<10), PL=VeryHigh(3<<12)
    DMA2_Channel3->CFGR = (1u << 4) | (1u << 5) | (1u << 7) | (1u << 8) | (1u << 10) | (3u << 12);
    SetDmaMux(10, kDmaReqDac1);  // DMA_MuxChannel11 (0-indexed 10) -> DAC1
    DMA2_Channel3->CFGR |= 1u;   // EN

    DAC->CTLR = (DAC->CTLR & ~kDacChMask) | DAC_EN1 | kDacTrigT4Trgo | DAC_DMAEN1;
    const float actual_sample_hz = ConfigureTimerTrgo(TIM4, g_diag.hclk_hz, target_sample_hz);
    g_diag.dac1_actual_hz = actual_sample_hz / static_cast<float>(lut_len);
    return g_diag.dac1_actual_hz;
  } else {
    TIM7->CTLR1 = 0;
    DMA2_Channel4->CFGR = 0;
    DMA2->INTFCR = 0x0000F000u;  // Clear CH4 flags

    DMA2_Channel4->PADDR = reinterpret_cast<uint32_t>(&DAC->R12BDHR2);
    DMA2_Channel4->MADDR = reinterpret_cast<uint32_t>(lut);
    DMA2_Channel4->CNTR = static_cast<uint32_t>(lut_len);
    DMA2_Channel4->CFGR = (1u << 4) | (1u << 5) | (1u << 7) | (1u << 8) | (1u << 10) | (3u << 12);
    SetDmaMux(11, kDmaReqDac2);  // DMA_MuxChannel12 (0-indexed 11) -> DAC2
    DMA2_Channel4->CFGR |= 1u;   // EN

    DAC->CTLR = (DAC->CTLR & ~(kDacChMask << 16)) |
                ((DAC_EN1 | kDacTrigT7Trgo | DAC_DMAEN1) << 16);
    const float actual_sample_hz = ConfigureTimerTrgo(TIM7, g_diag.hclk_hz, target_sample_hz);
    g_diag.dac2_actual_hz = actual_sample_hz / static_cast<float>(lut_len);
    return g_diag.dac2_actual_hz;
  }
}

float ReadAdc1Volts(uint8_t channel, uint8_t avg_samples) {
  if (!g_diag.initialized) return 0.0f;
  if (avg_samples == 0) avg_samples = 1;

  // Put ADC1 into clean independent single-shot SW-trigger mode
  ADC1->CTLR1 = kAdcModeIndependent;
  ADC1->CTLR2 = ADC_ADON | ADC_TSVREFE | ADC_EXTTRIG | kAdcTrigNone | (1u << 7);
  ADC1->RSQR1 = 0;  // 1 conversion
  ADC1->RSQR3 = static_cast<uint32_t>(channel & 0x1Fu);
  SetAdcSampleTime(ADC1, channel, 5u);  // Moderate sample time for clean accuracy

  uint32_t acc = 0;
  for (uint8_t i = 0; i < avg_samples; ++i) {
    ADC1->STATR = 0;
    ADC1->CTLR2 |= ADC_SWSTART;
    for (uint32_t t = 0; t < 100000u && !(ADC1->STATR & ADC_EOC); ++t) {
    }
    acc += (ADC1->RDATAR & 0x0FFFu);
  }
  return AdcCodeToVolts(static_cast<uint16_t>(acc / avg_samples));
}

float ReadAdc2Volts(uint8_t channel, uint8_t avg_samples) {
  if (!g_diag.initialized) return 0.0f;
  if (avg_samples == 0) avg_samples = 1;

  ADC1->CTLR1 = kAdcModeIndependent;
  ADC2->CTLR1 = kAdcModeIndependent;
  ADC2->CTLR2 = ADC_ADON | ADC_EXTTRIG | kAdcTrigNone | (1u << 7);
  ADC2->RSQR1 = 0;
  ADC2->RSQR3 = static_cast<uint32_t>(channel & 0x1Fu);
  SetAdcSampleTime(ADC2, channel, 5u);

  uint32_t acc = 0;
  for (uint8_t i = 0; i < avg_samples; ++i) {
    ADC2->STATR = 0;
    ADC2->CTLR2 |= ADC_SWSTART;
    for (uint32_t t = 0; t < 100000u && !(ADC2->STATR & ADC_EOC); ++t) {
    }
    acc += (ADC2->RDATAR & 0x0FFFu);
  }
  return AdcCodeToVolts(static_cast<uint16_t>(acc / avg_samples));
}

namespace {

bool CaptureHsadcBurst(uint32_t sample_rate_hz, uint32_t num_samples,
                       float* ch1_v, float* ch2_v, uint32_t* actual_rate_hz,
                       bool internal_loopback) {
  // HSADC clock = USBHSPLL (480 MHz). Hardware divider = (clk_div + 1), max 20 MSPS (div >= 23).
  uint32_t clk_div = 480000000u / std::clamp(sample_rate_hz, 1000000u, 20000000u);
  if (clk_div > 0) clk_div -= 1u;
  clk_div = std::clamp(clk_div, 23u, 63u);  // 480M/24 = 20 MSPS down to 480M/64 = 7.5 MSPS
  const uint32_t actual_hz = 480000000u / (clk_div + 1u);

  const uint32_t n = std::clamp(num_samples, 16u, static_cast<uint32_t>(kMaxScopeSamples));
  // Discard initial pipeline/reference settling samples after HSADC power-up.
  // g_hsadc_buf0 spans 0x20154000..0x20154FFF (2048 16-bit samples), plenty for 512 + 32.
  constexpr uint32_t kHsadcDiscard = 32u;
  const uint32_t total = n + kHsadcDiscard;

  HSADC->CFGR = 0;
  HSADC->STATR = HSADC_EOCIF | HSADC_DMAIF | HSADC_BURSTIF;
  HSADC->ADDR0 = reinterpret_cast<uint32_t>(g_hsadc_buf0);
  HSADC->ADDR1 = reinterpret_cast<uint32_t>(g_hsadc_buf1);

  // Single burst transfer of `total` 16-bit words into g_hsadc_buf0
  HSADC->CTLR2 = (total & 0xFFFFu);  // BurstMode_DMA_LastTransferLen = total, TransferLen = 0
  // DMA_LEN = total - 1, BURST_EN = 1, PPMODE = 0, CLKDIV, 16-bit width (0),
  // First_Conversion_Cycle_11 (0x60), CHSEL = 0 (PC0), DMAEN = 1
  HSADC->CFGR = (((total - 1u) & 0xFFFFu) << 16) | HSADC_BURST_EN |
                ((clk_div & 0x3Fu) << 8) | 0x00000060u | HSADC_DMAEN;
  HSADC->CFGR |= HSADC_EN;
  // Let internal HSADC reference and S&H bias stabilize before starting burst
  k_busy_wait(25);
  HSADC->CTLR1 = HSADC_BURSTEND;
  HSADC->CTLR1 |= HSADC_START;

  bool done = false;
  for (uint32_t i = 0; i < 2000000u; ++i) {
    if (HSADC->STATR & (HSADC_BURSTIF | HSADC_DMAIF)) {
      done = true;
      break;
    }
  }
  HSADC->CTLR1 = 0;
  HSADC->CFGR = 0;
  HSADC->STATR = HSADC_EOCIF | HSADC_DMAIF | HSADC_BURSTIF;
  __asm__ volatile("fence rw, rw" ::: "memory");

  if (!done) return false;

  const float ch2_dc = ReadAdc2Volts(internal_loopback ? 5u : 7u, 4) - kMidscaleVolts;
  for (uint32_t i = 0; i < n; ++i) {
    const uint16_t raw10 = g_hsadc_buf0[kHsadcDiscard + i] & 0x03FFu;
    if (ch1_v) ch1_v[i] = (static_cast<float>(raw10) / 1023.0f) * kVddaVolts - kMidscaleVolts;
    if (ch2_v) ch2_v[i] = ch2_dc;
  }
  if (actual_rate_hz) *actual_rate_hz = actual_hz;
  return true;
}

}  // namespace

bool CaptureScopeDual(uint32_t sample_rate_hz, uint32_t num_samples,
                      float* ch1_v, float* ch2_v, uint32_t* actual_rate_hz,
                      bool internal_loopback) {
  if (!g_diag.initialized) return false;

  const uint32_t n = std::clamp(num_samples, 16u, static_cast<uint32_t>(kMaxScopeSamples));

  // Route >1 MSPS bursts to the 10-bit 20 MSPS HSADC0 (PC0)
  if (sample_rate_hz > 1000000u) {
    return CaptureHsadcBurst(sample_rate_hz, n, ch1_v, ch2_v, actual_rate_hz,
                             internal_loopback);
  }

  // Simultaneous 12-bit dual-channel capture:
  //   internal_loopback=true:  ADC1 Ch4 (PA4 / DAC1) + ADC2 Ch5 (PA5 / DAC2)
  //   internal_loopback=false: ADC1 Ch6 (PA6 / J10.5) + ADC2 Ch7 (PA7 / J10.6)
  // hardware-paced by TIM3 TRGO and transferred via DMA1_Channel1 (32-bit packed).
  const uint32_t target_rate = std::clamp(sample_rate_hz, 1000u, 800000u);
  const uint8_t ch1_adc = internal_loopback ? 4u : 6u;
  const uint8_t ch2_adc = internal_loopback ? 5u : 7u;

  TIM3->CTLR1 = 0;
  DMA1_Channel1->CFGR = 0;
  DMA1->INTFCR = 0x0000000Fu;  // Clear CH1 flags

  // Select fast sample time (CyclesMode2 = 13.5 cycles; @15 MHz ADC clk -> ~0.9 us/conv)
  const uint8_t smp_mode = (target_rate > 250000u) ? 1u : 3u;
  SetAdcSampleTime(ADC1, ch1_adc, smp_mode);
  SetAdcSampleTime(ADC2, ch2_adc, smp_mode);

  ADC1->RSQR1 = 0;
  ADC1->RSQR3 = static_cast<uint32_t>(ch1_adc);
  ADC2->RSQR1 = 0;
  ADC2->RSQR3 = static_cast<uint32_t>(ch2_adc);

  // Clear any stale EOC/data left by prior single-shot DMM/VREFINT reads
  (void)ADC1->RDATAR;
  (void)ADC2->RDATAR;
  ADC1->STATR = 0;
  ADC2->STATR = 0;

  // Configure Dual Regular Simultaneous mode on ADC1 + ADC2
  ADC1->CTLR1 = kAdcModeRegSimult;
  ADC2->CTLR1 = kAdcModeRegSimult;
  // ADC2 must have EXTTRIG enabled with ExternalTrigConv_None to follow ADC1's trigger
  ADC2->CTLR2 = ADC_ADON | ADC_EXTTRIG | kAdcTrigNone | (1u << 7);
  // ADC1 triggered on TIM3 TRGO, with DMA enabled
  ADC1->CTLR2 = ADC_ADON | ADC_TSVREFE | (1u << 8) | ADC_EXTTRIG | kAdcTrigT3Trgo | (1u << 7);

  // Discard first 2 conversions after channel/mode switch so mux S&H settling
  // never contaminates sample[0]. g_adc_dual_buf spans 0x20151000..0x20153FFF (3072 words).
  constexpr uint32_t kAdcDualDiscard = 2u;
  const uint32_t total = n + kAdcDualDiscard;

  // Configure DMA1_Channel1: 32-bit periph (&ADC1->RDATAR) -> 32-bit shared SRAM, one-shot
  DMA1_Channel1->PADDR = reinterpret_cast<uint32_t>(&ADC1->RDATAR);
  DMA1_Channel1->MADDR = reinterpret_cast<uint32_t>(g_adc_dual_buf);
  DMA1_Channel1->CNTR = total;
  // DIR=0(P2M), CIRC=0, MINC=1(bit7), PSIZE=32b(2<<8), MSIZE=32b(2<<10), PL=VeryHigh(3<<12)
  DMA1_Channel1->CFGR = (1u << 7) | (2u << 8) | (2u << 10) | (3u << 12);
  SetDmaMux(0, kDmaReqAdc1);  // DMA_MuxChannel1 (0-indexed 0) -> ADC1
  DMA1_Channel1->CFGR |= 1u;  // EN

  const float actual_hz = ConfigureTimerTrgo(TIM3, g_diag.hclk_hz, static_cast<float>(target_rate));

  // Wait for DMA1 Channel 1 Transfer Complete (TCIF1 = bit 1)
  const int64_t deadline =
      k_uptime_get() + static_cast<int64_t>((total * 1000u) / target_rate) + 250;
  bool ok = false;
  while (k_uptime_get() <= deadline) {
    if (DMA1->INTFR & (1u << 1)) {
      ok = true;
      break;
    }
    k_busy_wait(10);
  }

  TIM3->CTLR1 = 0;
  DMA1_Channel1->CFGR = 0;
  DMA1->INTFCR = 0x0000000Fu;
  // Restore ADC1/ADC2 to independent idle state
  ADC1->CTLR2 = ADC_ADON | ADC_TSVREFE | (1u << 7);
  ADC2->CTLR2 = ADC_ADON | (1u << 7);
  ADC1->CTLR1 = kAdcModeIndependent;
  ADC2->CTLR1 = kAdcModeIndependent;

  __asm__ volatile("fence rw, rw" ::: "memory");

  if (!ok) return false;

  for (uint32_t i = 0; i < n; ++i) {
    const uint32_t packed = g_adc_dual_buf[kAdcDualDiscard + i];
    const uint16_t raw1 = static_cast<uint16_t>(packed & 0x0FFFu);
    const uint16_t raw2 = static_cast<uint16_t>((packed >> 16) & 0x0FFFu);
    if (ch1_v) ch1_v[i] = AdcCodeToVolts(raw1) - kMidscaleVolts;
    if (ch2_v) ch2_v[i] = AdcCodeToVolts(raw2) - kMidscaleVolts;
  }
  if (actual_rate_hz) *actual_rate_hz = static_cast<uint32_t>(actual_hz + 0.5f);
  return true;
}

AnalogDiag GetAnalogDiag() {
  return g_diag;
}

namespace {

inline void SetCh32GpioMode(GPIO_TypeDef* port, uint8_t pin, GpioPinMode mode) {
  uint32_t cfg_val = 0x4u;  // Default: Floating Input (CNF=01, MODE=00)
  switch (mode) {
    case GpioPinMode::kInputPullUp:
      cfg_val = 0x8u;  // CNF=10 (PU/PD), MODE=00
      port->BSHR = (1u << pin);
      break;
    case GpioPinMode::kInputPullDown:
      cfg_val = 0x8u;
      port->BCR = (1u << pin);
      break;
    case GpioPinMode::kInputFloating:
      cfg_val = 0x4u;
      break;
    case GpioPinMode::kOutputHigh:
      port->BSHR = (1u << pin);
      cfg_val = 0x3u;  // CNF=00 (Push-Pull), MODE=11 (50 MHz)
      break;
    case GpioPinMode::kOutputLow:
      port->BCR = (1u << pin);
      cfg_val = 0x3u;
      break;
  }
  if (pin < 8u) {
    const uint32_t shift = pin * 4u;
    port->CFGLR = (port->CFGLR & ~(0xFu << shift)) | (cfg_val << shift);
  } else {
    const uint32_t shift = (pin - 8u) * 4u;
    port->CFGHR = (port->CFGHR & ~(0xFu << shift)) | (cfg_val << shift);
  }
}

void BusyDelayUs(void* /*ctx*/, uint32_t us) {
  k_busy_wait(us);
}

void DioBankSetMode(void* /*ctx*/, uint8_t pin, GpioPinMode mode) {
  if (pin < 8u) {
    SetCh32GpioMode(GPIOD, pin, mode);
  }
}

uint16_t DioBankReadAll(void* /*ctx*/) {
  return static_cast<uint16_t>(GPIOD->INDR & 0x00FFu);
}

struct ExtPinRef {
  GPIO_TypeDef* port;
  uint8_t pin;
};

static const ExtPinRef kExtProbePins[4] = {
    {GPIOA, 3u},  // J10.2 DMM sense
    {GPIOA, 6u},  // J10.5 Scope CH1 external probe
    {GPIOA, 7u},  // J10.6 Scope CH2 external probe
    {GPIOC, 0u},  // P2 HSADC0 20 MSPS input
};

void ExtProbeSetMode(void* /*ctx*/, uint8_t idx, GpioPinMode mode) {
  if (idx < 4u) {
    SetCh32GpioMode(kExtProbePins[idx].port, kExtProbePins[idx].pin, mode);
  }
}

uint16_t ExtProbeReadAll(void* /*ctx*/) {
  uint16_t mask = 0u;
  for (uint8_t i = 0; i < 4u; ++i) {
    if ((kExtProbePins[i].port->INDR >> kExtProbePins[i].pin) & 1u) {
      mask |= static_cast<uint16_t>(1u << i);
    }
  }
  return mask;
}

}  // namespace

GpioBistResult RunDioBankGpioBist() {
  // Enable GPIOD peripheral clock (HB2PCENR bit 5 = IOPDEN)
  RCC->HB2PCENR |= (1u << 5);
  GpioBankOps ops{};
  ops.set_mode = DioBankSetMode;
  ops.read_all = DioBankReadAll;
  ops.delay_us = BusyDelayUs;
  return RunGpioPinBankBist(ops, 8u);
}

GpioBistResult RunExtProbePinsGpioBist() {
  RCC->HB2PCENR |= (1u << 2) | (1u << 4);  // IOPAEN | IOPCEN
  GpioBankOps ops{};
  ops.set_mode = ExtProbeSetMode;
  ops.read_all = ExtProbeReadAll;
  ops.delay_us = BusyDelayUs;
  GpioBistResult res = RunGpioPinBankBist(ops, 4u);
  // Restore all 4 external analog/probe pads cleanly back to high-Z Analog Input mode
  for (const auto& p : kExtProbePins) {
    SetPinAnalog(p.port, p.pin);
  }
  return res;
}

}  // namespace nearlybench::hal::ch32h417
