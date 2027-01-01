// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Pigweed pw_rpc Server over pw_hdlc transport:
//   - CONFIG_NEARLYBENCH_RPC_OVER_WEBUSB=y: USB-next High-Speed WebUSB Bulk (EP 0x01/0x81)
//   - Otherwise: interrupt-driven UART (`nb-rpc-uart`, UART1 TCP :4441 on QEMU)

#include "rpc/rpc_server.h"

#include <zephyr/device.h>
#include <zephyr/kernel.h>
#include <zephyr/logging/log.h>

#include <cstddef>
#include <cstdint>

#include "pw_hdlc/decoder.h"
#include "pw_hdlc/default_addresses.h"
#include "pw_hdlc/encoder.h"
#include "pw_rpc/channel.h"
#include "pw_rpc/server.h"
#include "pw_stream/stream.h"
#include "rpc/services.h"

#if IS_ENABLED(CONFIG_NEARLYBENCH_RPC_OVER_WEBUSB)
#include "usb/nb_usb_composite.h"
#else
#include <zephyr/drivers/uart.h>
#include <zephyr/sys/ring_buffer.h>
#endif

#if IS_ENABLED(CONFIG_NEARLYBENCH_RPC_OVER_TCP)
#include <zephyr/net/socket.h>
#endif

LOG_MODULE_REGISTER(nb_rpc, LOG_LEVEL_INF);

namespace nearlybench::rpc {

namespace {

constexpr uint32_t kDefaultChannelId = 1;
constexpr size_t kFrameBufSize = CONFIG_NEARLYBENCH_RPC_BUFFER_SIZE;

#if IS_ENABLED(CONFIG_NEARLYBENCH_RPC_OVER_WEBUSB)

class TransportWriter final : public pw::stream::NonSeekableWriter {
 private:
  pw::Status DoWrite(pw::ConstByteSpan data) override {
    int rc = nb_usb_webusb_write(reinterpret_cast<const uint8_t*>(data.data()),
                                 data.size());
    return (rc == 0) ? pw::OkStatus() : pw::Status::Unavailable();
  }
};

#else

const struct device* g_rpc_uart = nullptr;
#if IS_ENABLED(CONFIG_UART_INTERRUPT_DRIVEN)
RING_BUF_DECLARE(g_rpc_rx_rb, 4096);
K_SEM_DEFINE(g_rpc_rx_sem, 0, 1);

void RpcUartIsr(const struct device* dev, void* /*user_data*/) {
  while ((uart_irq_update(dev), uart_irq_is_pending(dev))) {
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
#endif

class TransportWriter final : public pw::stream::NonSeekableWriter {
 private:
  pw::Status DoWrite(pw::ConstByteSpan data) override {
    if (!g_rpc_uart) return pw::Status::Unavailable();
    for (std::byte b : data) {
      uart_poll_out(g_rpc_uart, static_cast<unsigned char>(b));
    }
    return pw::OkStatus();
  }
};

#endif

class HdlcChannelOutput final : public pw::rpc::ChannelOutput {
 public:
  explicit HdlcChannelOutput(pw::stream::Writer& writer)
      : pw::rpc::ChannelOutput("nb_hdlc"), writer_(writer) {}

  size_t MaximumTransmissionUnit() override { return kFrameBufSize - 64; }

  pw::Status Send(pw::ConstByteSpan buffer) override {
    if (buffer.empty()) return pw::OkStatus();
    return pw::hdlc::WriteUIFrame(pw::hdlc::kDefaultRpcAddress, buffer, writer_);
  }

 private:
  pw::stream::Writer& writer_;
};

class MultiplexWriter final : public pw::stream::NonSeekableWriter {
 public:
  void SetTcpClientFd(int fd) { tcp_fd_ = fd; }

 private:
  pw::Status DoWrite(pw::ConstByteSpan data) override {
#if IS_ENABLED(CONFIG_NEARLYBENCH_RPC_OVER_TCP)
    if (tcp_fd_ >= 0) {
      const uint8_t* ptr = reinterpret_cast<const uint8_t*>(data.data());
      size_t rem = data.size();
      while (rem > 0) {
        ssize_t n = zsock_send(tcp_fd_, ptr, rem, 0);
        if (n <= 0) {
          return pw::Status::Unavailable();
        }
        ptr += n;
        rem -= static_cast<size_t>(n);
      }
      return pw::OkStatus();
    }
#endif
    return base_.Write(data);
  }

  TransportWriter base_;
  int tcp_fd_ = -1;
};

K_MUTEX_DEFINE(g_rpc_dispatch_lock);
MultiplexWriter g_mux_writer;
HdlcChannelOutput g_channel_output(g_mux_writer);
pw::rpc::Channel g_channels[] = {
    pw::rpc::Channel::Create<kDefaultChannelId>(&g_channel_output),
};
pw::rpc::Server g_server(g_channels);
pw::hdlc::DecoderBuffer<kFrameBufSize> g_decoder;

void DispatchBytesForClient(pw::hdlc::Decoder& decoder, int tcp_fd,
                            const uint8_t* chunk, size_t n) {
  for (size_t i = 0; i < n; ++i) {
    auto result = decoder.Process(static_cast<std::byte>(chunk[i]));
    if (result.ok()) {
      const pw::hdlc::Frame& frame = result.value();
      if (frame.address() == pw::hdlc::kDefaultRpcAddress) {
        k_mutex_lock(&g_rpc_dispatch_lock, K_FOREVER);
        g_mux_writer.SetTcpClientFd(tcp_fd);
        g_server.ProcessPacket(frame.data()).IgnoreError();
        g_mux_writer.SetTcpClientFd(-1);
        k_mutex_unlock(&g_rpc_dispatch_lock);
      }
    }
  }
}

void DispatchBytes(const uint8_t* chunk, size_t n) {
  DispatchBytesForClient(g_decoder, -1, chunk, n);
}

#if IS_ENABLED(CONFIG_NEARLYBENCH_RPC_OVER_TCP)
K_THREAD_STACK_DEFINE(g_tcp_rpc_stack, 6144);
struct k_thread g_tcp_rpc_thread;
pw::hdlc::DecoderBuffer<kFrameBufSize> g_tcp_decoder;

#if IS_ENABLED(CONFIG_NET_IPV6)
K_THREAD_STACK_DEFINE(g_ipv6_disc_stack, 1536);
struct k_thread g_ipv6_disc_thread;

// Dedicated zero-config IPv6 Link-Local discovery thread on UDP :4442.
// Runs independently of TCP :4441 so discovery answers even while nb-app holds
// an active TCP session, and sets sin6_scope_id=1 so cold-NDP replies resolve cleanly.
void Ipv6DiscoveryThread(void*, void*, void*) {
  int disc6 = zsock_socket(NET_AF_INET6, NET_SOCK_DGRAM, NET_IPPROTO_UDP);
  if (disc6 < 0) {
    return;
  }
  int opt = 1;
  (void)zsock_setsockopt(disc6, ZSOCK_SOL_SOCKET, ZSOCK_SO_REUSEADDR, &opt, sizeof(opt));
  struct net_sockaddr_in6 daddr {};
  daddr.sin6_family = NET_AF_INET6;
  daddr.sin6_port = net_htons(CONFIG_NEARLYBENCH_RPC_TCP_PORT + 1);
  daddr.sin6_addr = net_in6addr_any;
  if (zsock_bind(disc6, reinterpret_cast<struct net_sockaddr*>(&daddr), sizeof(daddr)) < 0) {
    zsock_close(disc6);
    return;
  }

  uint8_t buf[64];
  while (true) {
    struct net_sockaddr_in6 peer {};
    net_socklen_t peer_len = sizeof(peer);
    ssize_t n = zsock_recvfrom(disc6, buf, sizeof(buf), 0,
                               reinterpret_cast<struct net_sockaddr*>(&peer), &peer_len);
    if (n >= 11 && std::memcmp(buf, "NB_DISCOVER", 11) == 0) {
      if (peer.sin6_scope_id == 0) {
        peer.sin6_scope_id = 1;
      }
      static constexpr char kReply[] = "NEARLYBENCH:4441:nanoch32h417";
      (void)zsock_sendto(disc6, kReply, sizeof(kReply) - 1, 0,
                         reinterpret_cast<const struct net_sockaddr*>(&peer), peer_len);
      // If peer was not yet in Zephyr's IPv6 neighbor cache, first send triggers NDP NS/NA;
      // repeat once after 20 ms so cold-boot zero-config discovery succeeds on the first probe.
      k_msleep(20);
      (void)zsock_sendto(disc6, kReply, sizeof(kReply) - 1, 0,
                         reinterpret_cast<const struct net_sockaddr*>(&peer), peer_len);
    }
  }
}
#endif

void TcpRpcServerThread(void*, void*, void*) {
  struct zsock_pollfd pfds[2];
  int nfds = 0;

#if IS_ENABLED(CONFIG_NET_IPV6)
  int srv6 = zsock_socket(NET_AF_INET6, NET_SOCK_STREAM, NET_IPPROTO_TCP);
  if (srv6 >= 0) {
    int opt = 1;
    (void)zsock_setsockopt(srv6, ZSOCK_SOL_SOCKET, ZSOCK_SO_REUSEADDR, &opt, sizeof(opt));
#if defined(NET_IPV6_V6ONLY)
    (void)zsock_setsockopt(srv6, NET_IPPROTO_IPV6, NET_IPV6_V6ONLY, &opt, sizeof(opt));
#endif
    struct net_sockaddr_in6 addr6 {};
    addr6.sin6_family = NET_AF_INET6;
    addr6.sin6_port = net_htons(CONFIG_NEARLYBENCH_RPC_TCP_PORT);
    addr6.sin6_addr = net_in6addr_any;
    if (zsock_bind(srv6, reinterpret_cast<struct net_sockaddr*>(&addr6), sizeof(addr6)) == 0 &&
        zsock_listen(srv6, 2) == 0) {
      pfds[nfds].fd = srv6;
      pfds[nfds].events = ZSOCK_POLLIN;
      pfds[nfds].revents = 0;
      nfds++;
    } else {
      LOG_ERR("TCPv6 pw_rpc bind/listen(:%d) failed (%d)", CONFIG_NEARLYBENCH_RPC_TCP_PORT, errno);
      zsock_close(srv6);
    }
  }
#endif

#if IS_ENABLED(CONFIG_NET_IPV4)
  int srv4 = zsock_socket(NET_AF_INET, NET_SOCK_STREAM, NET_IPPROTO_TCP);
  if (srv4 >= 0) {
    int opt = 1;
    (void)zsock_setsockopt(srv4, ZSOCK_SOL_SOCKET, ZSOCK_SO_REUSEADDR, &opt, sizeof(opt));
    struct net_sockaddr_in addr4 {};
    addr4.sin_family = NET_AF_INET;
    addr4.sin_port = net_htons(CONFIG_NEARLYBENCH_RPC_TCP_PORT);
    addr4.sin_addr.s_addr = NET_INADDR_ANY;
    if (zsock_bind(srv4, reinterpret_cast<struct net_sockaddr*>(&addr4), sizeof(addr4)) == 0 &&
        zsock_listen(srv4, 2) == 0) {
      pfds[nfds].fd = srv4;
      pfds[nfds].events = ZSOCK_POLLIN;
      pfds[nfds].revents = 0;
      nfds++;
    } else {
      LOG_ERR("TCPv4 pw_rpc bind/listen(:%d) failed (%d)", CONFIG_NEARLYBENCH_RPC_TCP_PORT, errno);
      zsock_close(srv4);
    }
  }
#endif

  if (nfds == 0) {
    LOG_ERR("No TCP pw_rpc listening sockets available");
    return;
  }

  LOG_INF("Pigweed pw_rpc dual-stack TCP server listening on :%d (%d sockets)",
          CONFIG_NEARLYBENCH_RPC_TCP_PORT, nfds);

  uint8_t rx_buf[512];
  while (true) {
    int rc = zsock_poll(pfds, nfds, 500);
    if (rc <= 0) {
      continue;
    }
    for (int i = 0; i < nfds; ++i) {
      if (!(pfds[i].revents & ZSOCK_POLLIN)) {
        continue;
      }
      pfds[i].revents = 0;

      int client = zsock_accept(pfds[i].fd, nullptr, nullptr);
      if (client < 0) {
        continue;
      }

      int nodelay = 1;
      (void)zsock_setsockopt(client, NET_IPPROTO_TCP, ZSOCK_TCP_NODELAY, &nodelay, sizeof(nodelay));
      g_tcp_decoder.Clear();

      while (true) {
        ssize_t n = zsock_recv(client, rx_buf, sizeof(rx_buf), 0);
        if (n <= 0) {
          break;
        }
        DispatchBytesForClient(g_tcp_decoder, client, rx_buf, static_cast<size_t>(n));
      }
      zsock_close(client);
    }
  }
}
#endif

}  // namespace

[[noreturn]] void RunServerForever() {
  RegisterAllServices(g_server);

#if IS_ENABLED(CONFIG_NEARLYBENCH_RPC_OVER_TCP)
  k_thread_create(&g_tcp_rpc_thread, g_tcp_rpc_stack,
                  K_THREAD_STACK_SIZEOF(g_tcp_rpc_stack),
                  TcpRpcServerThread, nullptr, nullptr, nullptr,
                  K_PRIO_PREEMPT(5), 0, K_NO_WAIT);
  k_thread_name_set(&g_tcp_rpc_thread, "nb_tcp_rpc");
#if IS_ENABLED(CONFIG_NET_IPV6)
  k_thread_create(&g_ipv6_disc_thread, g_ipv6_disc_stack,
                  K_THREAD_STACK_SIZEOF(g_ipv6_disc_stack),
                  Ipv6DiscoveryThread, nullptr, nullptr, nullptr,
                  K_PRIO_PREEMPT(6), 0, K_NO_WAIT);
  k_thread_name_set(&g_ipv6_disc_thread, "nb_ipv6_disc");
#endif
#endif

#if IS_ENABLED(CONFIG_NEARLYBENCH_RPC_OVER_WEBUSB)
  LOG_INF("Pigweed pw_rpc server online over WebUSB Bulk (HDLC addr=%u, mtu=%u)",
          static_cast<unsigned>(pw::hdlc::kDefaultRpcAddress),
          static_cast<unsigned>(g_channel_output.MaximumTransmissionUnit()));

  uint8_t chunk[512];
  while (true) {
    size_t n = nb_usb_webusb_read(chunk, sizeof(chunk), K_MSEC(50));
    if (n > 0) {
      DispatchBytes(chunk, n);
    }
  }
#else
  g_rpc_uart = DEVICE_DT_GET(DT_ALIAS(nb_rpc_uart));
  if (!device_is_ready(g_rpc_uart)) {
    LOG_ERR("RPC UART device is not ready!");
    while (true) {
      k_sleep(K_SECONDS(1));
    }
  }

#if IS_ENABLED(CONFIG_UART_INTERRUPT_DRIVEN)
  uart_irq_callback_user_data_set(g_rpc_uart, RpcUartIsr, nullptr);
  uart_irq_rx_enable(g_rpc_uart);

  LOG_INF("Pigweed pw_rpc server online over UART IRQ (HDLC addr=%u, chan=%u, mtu=%u)",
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
    DispatchBytes(chunk, n);
  }
#else
  LOG_INF("Pigweed pw_rpc server online over UART poll (HDLC addr=%u, chan=%u, mtu=%u)",
          static_cast<unsigned>(pw::hdlc::kDefaultRpcAddress),
          static_cast<unsigned>(kDefaultChannelId),
          static_cast<unsigned>(g_channel_output.MaximumTransmissionUnit()));

  while (true) {
    unsigned char ch = 0;
    if (uart_poll_in(g_rpc_uart, &ch) == 0) {
      uint8_t b = static_cast<uint8_t>(ch);
      DispatchBytes(&b, 1);
    } else {
#if defined(CONFIG_ARCH_POSIX)
      k_msleep(1);
#else
      k_yield();
#endif
    }
  }
#endif
#endif
}

}  // namespace nearlybench::rpc
