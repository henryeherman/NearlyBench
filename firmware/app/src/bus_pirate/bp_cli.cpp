// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Interactive VT100 Bus Pirate CLI (UART3 on QEMU / CDC-ACM #2 on hardware)
// and RPC backend for BusPirateService::ExecuteCommand.

#include "bus_pirate/bp_cli.h"

#include <zephyr/device.h>
#include <zephyr/drivers/uart.h>
#include <zephyr/kernel.h>
#include <zephyr/logging/log.h>
#include <zephyr/sys/ring_buffer.h>

#include <cctype>
#include <cstdio>
#include <cstdlib>
#include <cstring>

#include "hal/nb_hal.h"

LOG_MODULE_REGISTER(nb_bus_pirate, LOG_LEVEL_INF);

namespace nearlybench::bus_pirate {

namespace {

enum class BpMode { kHiZ, kI2c, kSpi, kUart, kDio };

BpMode g_mode = BpMode::kHiZ;
K_MUTEX_DEFINE(g_bp_lock);

const char* ModeName(BpMode m) {
  switch (m) {
    case BpMode::kHiZ: return "HiZ";
    case BpMode::kI2c: return "I2C";
    case BpMode::kSpi: return "SPI";
    case BpMode::kUart: return "UART";
    case BpMode::kDio: return "DIO";
  }
  return "HiZ";
}

const char* VrefStr(nearlybench_v1_VrefLevel v) {
  switch (v) {
    case nearlybench_v1_VrefLevel_VREF_1V8: return "1.8V";
    case nearlybench_v1_VrefLevel_VREF_3V3: return "3.3V";
    case nearlybench_v1_VrefLevel_VREF_5V0: return "5.0V";
    default: return "3.3V";
  }
}

void UartWriteStr(const struct device* dev, const char* s) {
  while (*s) {
    uart_poll_out(dev, static_cast<unsigned char>(*s++));
  }
}

}  // namespace

bool ExecuteLine(const char* cmd, char* out, size_t out_size) {
  if (!cmd || !out || out_size == 0) return false;
  out[0] = '\0';

  // Trim leading whitespace
  while (*cmd && std::isspace(static_cast<unsigned char>(*cmd))) ++cmd;
  if (*cmd == '\0') return true;

  k_mutex_lock(&g_bp_lock, K_FOREVER);

  bool ok = true;
  if (std::strcmp(cmd, "?") == 0 || std::strcmp(cmd, "help") == 0) {
    std::snprintf(
        out, out_size,
        "NearlyBench Bus Pirate CLI:\r\n"
        "  i                - Device & mode info\r\n"
        "  m <hiz|i2c|spi|uart|dio> - Set bus mode\r\n"
        "  v                - Read VREF, DIO pins, and PSU telemetry\r\n"
        "  vref <1.8|3.3|5> - Set DIO VREF_OUT level\r\n"
        "  d <hex> / o <hex>- Set DIO direction / output mask\r\n"
        "  [0xADDR r:N]     - Simulated I2C read (0x08=HUSB238, 0x40=INA219)\r\n");
  } else if (std::strcmp(cmd, "i") == 0) {
    nearlybench_v1_DeviceInfo info;
    hal::GetDeviceInfo(&info);
    nearlybench_v1_DioState dio;
    hal::DioGetState(&dio);
    std::snprintf(out, out_size,
                  "NearlyBench %s (%s)\r\nMode: %s | VREF_OUT: %s | DIO IN: 0x%02X\r\n",
                  info.firmware_version, info.board_name, ModeName(g_mode),
                  VrefStr(dio.vref), static_cast<unsigned>(dio.input_mask));
  } else if (std::strcmp(cmd, "v") == 0) {
    nearlybench_v1_DioState dio;
    hal::DioGetState(&dio);
    nearlybench_v1_PowerTelemetry psu;
    hal::PsuGetTelemetry(&psu);
    std::snprintf(
        out, out_size,
        "VREF=%s DIO_DIR=0x%02X DIO_OUT=0x%02X DIO_IN=0x%02X\r\n"
        "V+=%.2fV (%.1fmA) V-=%.2fV (%.1fmA) V_PWR=%.2fV (%.1fmA) PD=%umV\r\n",
        VrefStr(dio.vref), static_cast<unsigned>(dio.direction_mask),
        static_cast<unsigned>(dio.output_mask), static_cast<unsigned>(dio.input_mask),
        static_cast<double>(psu.v_plus.measured_v),
        static_cast<double>(psu.v_plus.measured_ma),
        static_cast<double>(psu.v_minus.measured_v),
        static_cast<double>(psu.v_minus.measured_ma),
        static_cast<double>(psu.v_pwr.measured_v),
        static_cast<double>(psu.v_pwr.measured_ma),
        static_cast<unsigned>(psu.usb_pd.negotiated_voltage_mv));
  } else if (std::strncmp(cmd, "m ", 2) == 0 || std::strcmp(cmd, "m") == 0) {
    const char* arg = (cmd[1] == ' ') ? (cmd + 2) : "";
    while (*arg == ' ') ++arg;
    if (std::strcmp(arg, "hiz") == 0 || *arg == '\0') {
      g_mode = BpMode::kHiZ;
    } else if (std::strcmp(arg, "i2c") == 0) {
      g_mode = BpMode::kI2c;
    } else if (std::strcmp(arg, "spi") == 0) {
      g_mode = BpMode::kSpi;
    } else if (std::strcmp(arg, "uart") == 0) {
      g_mode = BpMode::kUart;
    } else if (std::strcmp(arg, "dio") == 0) {
      g_mode = BpMode::kDio;
    } else {
      ok = false;
      std::snprintf(out, out_size, "Unknown mode '%s' (use hiz|i2c|spi|uart|dio)\r\n", arg);
    }
    if (ok) {
      std::snprintf(out, out_size, "Mode set to %s\r\n", ModeName(g_mode));
    }
  } else if (std::strncmp(cmd, "vref ", 5) == 0) {
    nearlybench_v1_DioState cur;
    hal::DioGetState(&cur);
    nearlybench_v1_DioConfig cfg = nearlybench_v1_DioConfig_init_zero;
    cfg.direction_mask = cur.direction_mask;
    cfg.output_mask = cur.output_mask;
    const char* arg = cmd + 5;
    if (std::strncmp(arg, "1.8", 3) == 0) {
      cfg.vref = nearlybench_v1_VrefLevel_VREF_1V8;
    } else if (std::strncmp(arg, "3.3", 3) == 0) {
      cfg.vref = nearlybench_v1_VrefLevel_VREF_3V3;
    } else if (arg[0] == '5') {
      cfg.vref = nearlybench_v1_VrefLevel_VREF_5V0;
    } else {
      ok = false;
      std::snprintf(out, out_size, "Invalid VREF (use 1.8, 3.3, or 5.0)\r\n");
    }
    if (ok) {
      hal::DioSetConfig(cfg, &cur);
      std::snprintf(out, out_size, "VREF_OUT set to %s\r\n", VrefStr(cur.vref));
    }
  } else if (cmd[0] == 'd' && cmd[1] == ' ') {
    unsigned long mask = std::strtoul(cmd + 2, nullptr, 0);
    nearlybench_v1_DioState cur;
    hal::DioGetState(&cur);
    nearlybench_v1_DioConfig cfg = {cur.vref, static_cast<uint32_t>(mask & 0xFFu),
                                    cur.output_mask};
    hal::DioSetConfig(cfg, &cur);
    std::snprintf(out, out_size, "DIO_DIR=0x%02X DIO_IN=0x%02X\r\n",
                  static_cast<unsigned>(cur.direction_mask),
                  static_cast<unsigned>(cur.input_mask));
  } else if (cmd[0] == 'o' && cmd[1] == ' ') {
    unsigned long mask = std::strtoul(cmd + 2, nullptr, 0);
    nearlybench_v1_DioState cur;
    hal::DioGetState(&cur);
    nearlybench_v1_DioConfig cfg = {cur.vref, cur.direction_mask,
                                    static_cast<uint32_t>(mask & 0xFFu)};
    hal::DioSetConfig(cfg, &cur);
    std::snprintf(out, out_size, "DIO_OUT=0x%02X DIO_IN=0x%02X\r\n",
                  static_cast<unsigned>(cur.output_mask),
                  static_cast<unsigned>(cur.input_mask));
  } else if (cmd[0] == '[') {
    if (g_mode != BpMode::kI2c) {
      ok = false;
      std::snprintf(out, out_size, "Switch to I2C mode first ('m i2c')\r\n");
    } else if (std::strstr(cmd, "0x08") != nullptr) {
      std::snprintf(out, out_size,
                    "I2C START -> WRITE 0x08 ACK -> HUSB238 PD_STATUS=0xA4 (20V/2.25A) -> STOP\r\n");
    } else if (std::strstr(cmd, "0x40") != nullptr) {
      std::snprintf(out, out_size,
                    "I2C START -> WRITE 0x40 ACK -> INA219 BUS_V=0x2710 (5.00V) -> STOP\r\n");
    } else {
      std::snprintf(out, out_size,
                    "I2C START -> NACK (no device on simulated bus; try 0x08 or 0x40) -> STOP\r\n");
    }
  } else {
    ok = false;
    std::snprintf(out, out_size, "Unknown command '%s'. Type '?' for help.\r\n", cmd);
  }

  k_mutex_unlock(&g_bp_lock);
  return ok;
}

#if DT_NODE_HAS_STATUS(DT_ALIAS(nb_bp_uart), okay)

namespace {

constexpr size_t kBpStackSize = 2048;
K_THREAD_STACK_DEFINE(g_bp_stack, kBpStackSize);
struct k_thread g_bp_thread;
RING_BUF_DECLARE(g_bp_rx_rb, 256);
K_SEM_DEFINE(g_bp_rx_sem, 0, 256);

void BpUartIsr(const struct device* dev, void* /*user_data*/) {
  while (uart_irq_update(dev) && uart_irq_is_pending(dev)) {
    if (uart_irq_rx_ready(dev)) {
      uint8_t buf[32];
      int n = uart_fifo_read(dev, buf, sizeof(buf));
      if (n > 0) {
        ring_buf_put(&g_bp_rx_rb, buf, static_cast<uint32_t>(n));
        k_sem_give(&g_bp_rx_sem);
      }
    }
  }
}

void BpThreadEntry(void* /*p1*/, void* /*p2*/, void* /*p3*/) {
  const struct device* dev = DEVICE_DT_GET(DT_ALIAS(nb_bp_uart));
  if (!device_is_ready(dev)) {
    LOG_ERR("Bus Pirate UART not ready");
    return;
  }

  uart_irq_callback_user_data_set(dev, BpUartIsr, nullptr);
  uart_irq_rx_enable(dev);

  LOG_INF("Bus Pirate VT100 CLI ready on UART");

  char line[128];
  size_t len = 0;
  char reply[256];

  while (true) {
    k_sem_take(&g_bp_rx_sem, K_FOREVER);
    uint8_t ch = 0;
    while (ring_buf_get(&g_bp_rx_rb, &ch, 1) == 1) {
      if (ch == '\r' || ch == '\n') {
        line[len] = '\0';
        if (len > 0) {
          ExecuteLine(line, reply, sizeof(reply));
          UartWriteStr(dev, reply);
          len = 0;
        }
        char prompt[24];
        std::snprintf(prompt, sizeof(prompt), "%s> ", ModeName(g_mode));
        UartWriteStr(dev, prompt);
      } else if ((ch == '\b' || ch == 0x7Fu) && len > 0) {
        --len;
      } else if (len + 1 < sizeof(line) && ch >= 0x20 && ch < 0x7F) {
        line[len++] = static_cast<char>(ch);
      }
    }
  }
}

}  // namespace

void StartCliThread() {
  k_thread_create(&g_bp_thread, g_bp_stack, K_THREAD_STACK_SIZEOF(g_bp_stack),
                  BpThreadEntry, nullptr, nullptr, nullptr, 7, 0, K_NO_WAIT);
  k_thread_name_set(&g_bp_thread, "nb_bus_pirate");
}

#else

void StartCliThread() {
  LOG_INF("Bus Pirate UART alias not present on this board (RPC mode only)");
}

#endif

}  // namespace nearlybench::bus_pirate
