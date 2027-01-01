// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0
//
// WCH CH32H417QEU6 integrated 10/100M Ethernet MAC + internal PHY driver for Zephyr.

#pragma once

#include <stdbool.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct {
  bool initialized;
  bool link_up;
  uint32_t speed_mbps;
  bool full_duplex;
  uint32_t rx_packets;
  uint32_t tx_packets;
  uint32_t rx_errors;
  uint8_t mac[6];
  char ipv6_ll[48];
} nb_eth_ch32h417_info_t;

void nb_eth_ch32h417_get_info(nb_eth_ch32h417_info_t* out);

#ifdef __cplusplus
}
#endif
