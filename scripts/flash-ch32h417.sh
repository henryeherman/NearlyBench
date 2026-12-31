#!/usr/bin/env bash
# Copyright 2026 NearlyBench Contributors
# SPDX-License-Identifier: Apache-2.0
#
# Flashes the merged dual-core (V3F @ 0x00000000 + V5F @ 0x00010000) Zephyr
# image onto a connected MuseLab nanoCH32H417 via its on-board WCH-LinkE.
#
# Prerequisites on Linux host:
#   - WCH OpenOCD (supporting `adapter driver wlinke`, e.g. from MounRiver Studio)
#   - udev rule for QinHeng WCH-LinkE (1a86:8010), e.g.:
#       SUBSYSTEM=="usb", ATTR{idVendor}=="1a86", ATTR{idProduct}=="8010", MODE="0666"

set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BIN="${1:-${ROOT_DIR}/firmware/build-ch32h417/nanoch32h417_dual.bin}"
CFG="${ROOT_DIR}/firmware/boards/wch/nanoch32h417/support/openocd.cfg"
OPENOCD="${OPENOCD:-openocd}"

if [ ! -f "${BIN}" ]; then
  echo "ERROR: ${BIN} not found. Run 'make fw-ch32h417' first." >&2
  exit 1
fi

if ! command -v "${OPENOCD}" >/dev/null 2>&1; then
  echo "ERROR: '${OPENOCD}' not found in PATH." >&2
  echo "Install WCH OpenOCD (with 'wlinke' adapter driver) or pass OPENOCD=/path/to/openocd." >&2
  exit 1
fi

echo "Flashing ${BIN} ($(stat -c%s "${BIN}") bytes) to nanoCH32H417 via WCH-LinkE..."
"${OPENOCD}" -f "${CFG}" \
  -c init \
  -c halt \
  -c "program ${BIN} 0x00000000 verify" \
  -c reset \
  -c shutdown
