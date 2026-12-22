// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0
//
// SUMP / OpenBench Logic Sniffer protocol engine for PulseView / sigrok.
// Runs on UART2 (QEMU TCP :4442) or USB CDC-ACM #1 on physical hardware.

#include "sump/sump_engine.h"

#include <zephyr/device.h>
#include <zephyr/drivers/uart.h>
#include <zephyr/kernel.h>
#include <zephyr/logging/log.h>
#include <zephyr/sys/ring_buffer.h>

#include <algorithm>
#include <cstdint>

#include "hal/nb_hal.h"

LOG_MODULE_REGISTER(nb_sump, LOG_LEVEL_INF);

namespace nearlybench::sump {

#if DT_NODE_HAS_STATUS(DT_ALIAS(nb_sump_uart), okay)

namespace {

constexpr size_t kSumpStackSize = 2048;
constexpr size_t kMaxSumpSamples = 1024;
constexpr uint32_t kSumpBaseClockHz = 40000000;  // 40 MHz

K_THREAD_STACK_DEFINE(g_sump_stack, kSumpStackSize);
struct k_thread g_sump_thread;
RING_BUF_DECLARE(g_sump_rx_rb, 256);
K_SEM_DEFINE(g_sump_rx_sem, 0, 256);

uint8_t g_capture_buf[kMaxSumpSamples];

void SumpUartIsr(const struct device* dev, void* /*user_data*/) {
  while (uart_irq_update(dev) && uart_irq_is_pending(dev)) {
    if (uart_irq_rx_ready(dev)) {
      uint8_t buf[32];
      int n = uart_fifo_read(dev, buf, sizeof(buf));
      if (n > 0) {
        ring_buf_put(&g_sump_rx_rb, buf, static_cast<uint32_t>(n));
        k_sem_give(&g_sump_rx_sem);
      }
    }
  }
}

uint8_t ReadByteBlocking() {
  uint8_t b = 0;
  while (ring_buf_get(&g_sump_rx_rb, &b, 1) != 1) {
    k_sem_take(&g_sump_rx_sem, K_FOREVER);
  }
  return b;
}

void WriteBytes(const struct device* dev, const uint8_t* data, size_t len) {
  for (size_t i = 0; i < len; ++i) {
    uart_poll_out(dev, data[i]);
  }
}

void WriteBe32(const struct device* dev, uint32_t v) {
  uint8_t b[4] = {
      static_cast<uint8_t>((v >> 24) & 0xFFu),
      static_cast<uint8_t>((v >> 16) & 0xFFu),
      static_cast<uint8_t>((v >> 8) & 0xFFu),
      static_cast<uint8_t>(v & 0xFFu),
  };
  WriteBytes(dev, b, 4);
}

void SendMetadata(const struct device* dev) {
  // SUMP metadata tags (PulseView / sigrok standard)
  // 0x01: Device name (null-terminated)
  const char name[] = "NearlyBench Logic 8ch";
  uart_poll_out(dev, 0x01);
  WriteBytes(dev, reinterpret_cast<const uint8_t*>(name), sizeof(name));

  // 0x02: Firmware version
  const char fw[] = "0.1.0";
  uart_poll_out(dev, 0x02);
  WriteBytes(dev, reinterpret_cast<const uint8_t*>(fw), sizeof(fw));

  // 0x21: Sample memory size (bytes)
  uart_poll_out(dev, 0x21);
  WriteBe32(dev, static_cast<uint32_t>(kMaxSumpSamples));

  // 0x23: Maximum sample rate (Hz)
  uart_poll_out(dev, 0x23);
  WriteBe32(dev, kSumpBaseClockHz);

  // 0x40: Number of probes (8)
  uart_poll_out(dev, 0x40);
  uart_poll_out(dev, 8);

  // 0x41: Protocol version (2)
  uart_poll_out(dev, 0x41);
  uart_poll_out(dev, 2);

  // 0x00: End of metadata
  uart_poll_out(dev, 0x00);
}

void SumpThreadEntry(void* /*p1*/, void* /*p2*/, void* /*p3*/) {
  const struct device* dev = DEVICE_DT_GET(DT_ALIAS(nb_sump_uart));
  if (!device_is_ready(dev)) {
    LOG_ERR("SUMP UART not ready");
    return;
  }

  uart_irq_callback_user_data_set(dev, SumpUartIsr, nullptr);
  uart_irq_rx_enable(dev);

  LOG_INF("SUMP logic analyzer ready on UART (PulseView / sigrok compatible)");

  uint32_t divider = 399;  // Default 100 kHz (40 MHz / (399 + 1))
  size_t read_count = 256;

  while (true) {
    uint8_t cmd = ReadByteBlocking();
    switch (cmd) {
      case 0x00:  // Reset
        divider = 399;
        read_count = 256;
        break;
      case 0x02: {  // Identify ("1ALS")
        const uint8_t id[4] = {'1', 'A', 'L', 'S'};
        WriteBytes(dev, id, 4);
        break;
      }
      case 0x04:  // Get Metadata
        SendMetadata(dev);
        break;
      case 0x01: {  // Run capture!
        uint32_t rate = kSumpBaseClockHz / (divider + 1u);
        size_t n = std::clamp(read_count, static_cast<size_t>(4), kMaxSumpSamples);
        hal::DioSampleLogic(g_capture_buf, n, rate);
        // SUMP streams samples in reverse chronological order
        for (size_t i = n; i > 0; --i) {
          uart_poll_out(dev, g_capture_buf[i - 1]);
        }
        break;
      }
      case 0x80: {  // Set Divider (4-byte LE arg)
        uint8_t a[4];
        for (int i = 0; i < 4; ++i) a[i] = ReadByteBlocking();
        divider = static_cast<uint32_t>(a[0]) | (static_cast<uint32_t>(a[1]) << 8) |
                  (static_cast<uint32_t>(a[2]) << 16);
        break;
      }
      case 0x81: {  // Set Read & Delay Count (4-byte LE arg; units of 4 samples)
        uint8_t a[4];
        for (int i = 0; i < 4; ++i) a[i] = ReadByteBlocking();
        uint16_t rc = static_cast<uint16_t>(a[0] | (a[1] << 8));
        read_count = std::min(static_cast<size_t>(rc + 1u) * 4u, kMaxSumpSamples);
        break;
      }
      default:
        // Long SUMP commands (>= 0x80) carry 4 payload bytes
        if (cmd >= 0x80) {
          for (int i = 0; i < 4; ++i) (void)ReadByteBlocking();
        }
        break;
    }
  }
}

}  // namespace

void StartSumpThread() {
  k_thread_create(&g_sump_thread, g_sump_stack, K_THREAD_STACK_SIZEOF(g_sump_stack),
                  SumpThreadEntry, nullptr, nullptr, nullptr, 6, 0, K_NO_WAIT);
  k_thread_name_set(&g_sump_thread, "nb_sump");
}

#else

void StartSumpThread() {
  LOG_INF("SUMP UART alias not present on this board");
}

#endif

}  // namespace nearlybench::sump
