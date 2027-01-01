#!/usr/bin/env bash
# Copyright 2026 NearlyBench Contributors
# SPDX-License-Identifier: Apache-2.0
#
# Flashes the merged dual-core (V3F @ 0x00000000 + V5F @ 0x00010000) Zephyr
# image onto a connected MuseLab nanoCH32H417 via its on-board WCH-LinkE (1a86:8010).
#
# Uses `wlink` inside Docker (default, zero host install required) or WCH OpenOCD
# if `USE_OPENOCD=1` is set.
#
# One-time Linux udev permission rule for WCH-LinkE:
#   echo 'SUBSYSTEM=="usb", ATTR{idVendor}=="1a86", ATTR{idProduct}=="8010", MODE="0666"' | sudo tee /etc/udev/rules.d/99-wch-link.rules
#   sudo udevadm control --reload-rules && sudo udevadm trigger

set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
if [ "${1:-}" = "--build" ]; then
  shift
  make -C "${ROOT_DIR}" fw-ch32h417
fi

BIN="${1:-${ROOT_DIR}/firmware/build-ch32h417/nanoch32h417_dual.bin}"
CFG="${ROOT_DIR}/firmware/boards/wch/nanoch32h417/support/openocd.cfg"

if [ ! -f "${BIN}" ]; then
  echo "INFO: ${BIN} not found; building via 'make fw-ch32h417'..."
  make -C "${ROOT_DIR}" fw-ch32h417
fi

if [ "${USE_OPENOCD:-0}" = "1" ]; then
  OPENOCD="${OPENOCD:-openocd}"
  echo "Flashing ${BIN} ($(stat -c%s "${BIN}") bytes) via WCH OpenOCD..."
  "${OPENOCD}" -f "${CFG}" \
    -c init -c halt \
    -c "program ${BIN} 0x00000000 verify" \
    -c reset -c shutdown
  exit 0
fi

echo "Probing & flashing ${BIN} ($(stat -c%s "${BIN}") bytes) to nanoCH32H417 via wlink..."
REL_BIN="${BIN#${ROOT_DIR}/}"
DOCKER_EXTRA_ARGS="--device /dev/bus/usb" "${ROOT_DIR}/scripts/docker-run.sh" \
  "wlink status && wlink flash --address 0x08000000 /workspace/${REL_BIN}"
