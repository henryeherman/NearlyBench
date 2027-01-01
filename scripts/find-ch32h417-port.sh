#!/usr/bin/env bash
# Copyright 2026 NearlyBench Contributors
# SPDX-License-Identifier: Apache-2.0
#
# Auto-detects the host /dev/ttyACM* serial device belonging to the on-board
# WCH-LinkE (VID 1a86, PID 8010) on the MuseLab nanoCH32H417.
# Honors explicit SERIAL_DEV override if set.

set -euo pipefail

if [ -n "${SERIAL_DEV:-}" ]; then
  echo "${SERIAL_DEV}"
  exit 0
fi

# 1. Prefer stable /dev/serial/by-id symlink matching WCH-Link
if [ -d /dev/serial/by-id ]; then
  for link in /dev/serial/by-id/*WCH-Link* /dev/serial/by-id/*wch.cn*; do
    if [ -e "${link}" ]; then
      readlink -f "${link}"
      exit 0
    fi
  done
fi

# 2. Fallback: scan /dev/ttyACM* via udevadm for VID=1a86 PID=8010
if command -v udevadm >/dev/null 2>&1; then
  for dev in /dev/ttyACM*; do
    [ -e "${dev}" ] || continue
    props="$(udevadm info -q property -n "${dev}" 2>/dev/null || true)"
    if echo "${props}" | grep -q '^ID_VENDOR_ID=1a86$' && \
       echo "${props}" | grep -q '^ID_MODEL_ID=8010$'; then
      echo "${dev}"
      exit 0
    fi
  done
fi

echo "ERROR: Could not find WCH-LinkE serial port (VID 1a86:8010). Is nanoCH32H417 plugged in? Override with SERIAL_DEV=/dev/ttyACMx." >&2
exit 1
