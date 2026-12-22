/*
 * Copyright 2026 NearlyBench Contributors
 * SPDX-License-Identifier: Apache-2.0
 *
 * Zephyr USB-next High-Speed (480 Mbps) Composite Device for MCX N947:
 *   - Interface 0:    WebUSB Vendor Bulk (EP 0x01 OUT / 0x81 IN, 512B HS / 64B FS)
 *                     + WebUSB BOS & MS OS 2.0 (WinUSB zero-driver) descriptors
 *   - Interfaces 1-2: CDC-ACM #1 (SUMP Logic Analyzer for PulseView / sigrok)
 *   - Interfaces 3-4: CDC-ACM #2 (Bus Pirate VT100 interactive CLI)
 */

#ifndef NEARLYBENCH_USB_COMPOSITE_H_
#define NEARLYBENCH_USB_COMPOSITE_H_

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#include <zephyr/kernel.h>

#ifdef __cplusplus
extern "C" {
#endif

/* Initializes and enables the USB-next composite device on zephyr_udc0. */
int nb_usb_composite_init(void);

/* Returns true when the WebUSB Bulk interface is enumerated and active. */
bool nb_usb_webusb_is_ready(void);

/* Reads up to `max_len` bytes received on WebUSB Bulk OUT (blocks up to `timeout`). */
size_t nb_usb_webusb_read(uint8_t *dst, size_t max_len, k_timeout_t timeout);

/* Transmits `len` bytes over WebUSB Bulk IN (splits into HS 512B / FS 64B packets). */
int nb_usb_webusb_write(const uint8_t *src, size_t len);

#ifdef __cplusplus
}
#endif

#endif /* NEARLYBENCH_USB_COMPOSITE_H_ */
