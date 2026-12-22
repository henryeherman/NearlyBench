// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Pigweed pw_rpc Server over pw_hdlc framed UART (`nb-rpc-uart`).
// On QEMU (mps2/an521/cpu0), UART1 maps to TCP port 4441.
// On physical MCX N947 hardware, this transport swaps cleanly to USB1 HS Bulk EP1.

#include "rpc/rpc_server.h"

#include <zephyr/device.h>
#include <zephyr/drivers/uart.h>
#include <zephyr/kernel.h>
#include <zephyr/logging/log.h>
#include <zephyr/sys/ring_buffer.h>

#include <cstddef>
#include <cstdint>

#include "pw_hdlc/decoder.h"
#include "pw_hdlc/default_addresses.h"
#include "pw_hdlc/encoder.h"
#include "pw_rpc/channel.h"
#include "pw_rpc/server.h"
#include "pw_stream/stream.h"
#include "rpc/services.h"

LOG_MODULE_REGISTER(nb_rpc, LOG_LEVEL_INF);

namespace nearlybench::rpc {

namespace {

constexpr uint32_t kDefaultChannelId = 1;
constexpr size_t kFrameBufSize = CONFIG_NEARLYBENCH_RPC_BUFFER_SIZE;

const struct device* g_rpc_uart = nullptr;
RING_BUF_DECLARE(g_rpc_rx_rb, 4096);
K_SEM_DEFINE(g_rpc_rx_sem, 0, 1);

void RpcUartIsr(const struct device* dev, void* /*user_data*/) {
  while (uart_irq_update(dev) && uart_irq_is_pending(dev)) {
    if (uart_irq_rx_ready(dev)) {
      uint8_t buf[64];
      int n = uart_fifo_read(dev, buf, sizeof(buf));
      if (n > 0) {
        ring_buf_put(&g_rpc_rx_rb, buf, static_cast<uint32_t>(n));
        k_sem_give(&g_rpc_rx_sem);
      }
    }
  }
}

class UartWriter final : public pw::stream::NonSeekableWriter {
 private:
  pw::Status DoWrite(pw::ConstByteSpan data) override {
    if (!g_rpc_uart) return pw::Status::Unavailable();
    for (std::byte b : data) {
      uart_poll_out(g_rpc_uart, static_cast<unsigned char>(b));
    }
    return pw::OkStatus();
  }
};

class HdlcUartChannelOutput final : public pw::rpc::ChannelOutput {
 public:
  explicit HdlcUartChannelOutput(pw::stream::Writer& writer)
      : pw::rpc::ChannelOutput("nb_hdlc_uart"), writer_(writer) {}

  size_t MaximumTransmissionUnit() override { return kFrameBufSize - 64; }

  pw::Status Send(pw::ConstByteSpan buffer) override {
    if (buffer.empty()) return pw::OkStatus();
    return pw::hdlc::WriteUIFrame(pw::hdlc::kDefaultRpcAddress, buffer, writer_);
  }

 private:
  pw::stream::Writer& writer_;
};

UartWriter g_uart_writer;
HdlcUartChannelOutput g_channel_output(g_uart_writer);
pw::rpc::Channel g_channels[] = {
    pw::rpc::Channel::Create<kDefaultChannelId>(&g_channel_output),
};
pw::rpc::Server g_server(g_channels);
pw::hdlc::DecoderBuffer<kFrameBufSize> g_decoder;

}  // namespace

[[noreturn]] void RunServerForever() {
  g_rpc_uart = DEVICE_DT_GET(DT_ALIAS(nb_rpc_uart));
  if (!device_is_ready(g_rpc_uart)) {
    LOG_ERR("RPC UART device is not ready!");
    while (true) {
      k_sleep(K_SECONDS(1));
    }
  }

  RegisterAllServices(g_server);

  uart_irq_callback_user_data_set(g_rpc_uart, RpcUartIsr, nullptr);
  uart_irq_rx_enable(g_rpc_uart);

  LOG_INF("Pigweed pw_rpc server online (HDLC addr=%u, chan=%u, mtu=%u)",
          static_cast<unsigned>(pw::hdlc::kDefaultRpcAddress),
          static_cast<unsigned>(kDefaultChannelId),
          static_cast<unsigned>(g_channel_output.MaximumTransmissionUnit()));

  uint8_t chunk[64];
  while (true) {
    uint32_t n = ring_buf_get(&g_rpc_rx_rb, chunk, sizeof(chunk));
    if (n == 0) {
      k_sem_take(&g_rpc_rx_sem, K_MSEC(50));
      continue;
    }
    for (uint32_t i = 0; i < n; ++i) {
      auto result = g_decoder.Process(static_cast<std::byte>(chunk[i]));
      if (result.ok()) {
        const pw::hdlc::Frame& frame = result.value();
        if (frame.address() == pw::hdlc::kDefaultRpcAddress) {
          g_server.ProcessPacket(frame.data()).IgnoreError();
        }
      }
    }
  }
}

}  // namespace nearlybench::rpc
