#!/usr/bin/env bash
# Copyright 2026 NearlyBench Contributors
# SPDX-License-Identifier: Apache-2.0
#
# Run any NearlyBench CLI (`nb`) command directly against a physically attached
# MuseLab nanoCH32H417 over its on-board WCH-LinkE virtual serial port.
#
# Examples:
#   ./scripts/nb-ch32h417.sh info
#   ./scripts/nb-ch32h417.sh ping
#   ./scripts/nb-ch32h417.sh bist
#   ./scripts/nb-ch32h417.sh scope
#   ./scripts/nb-ch32h417.sh fw info
#   ./scripts/nb-ch32h417.sh awg --ch 0 --wave sine --freq 2000 --vpp 1.5

set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
SERIAL_DEV="$("${ROOT_DIR}/scripts/find-ch32h417-port.sh")"
SERIAL_BAUD="${SERIAL_BAUD:-115200}"
SERIAL_GID="$(stat -c '%g' "${SERIAL_DEV}")"

if [ $# -eq 0 ]; then
  set -- --help
fi

# Safely quote arguments for bash -lc inside docker-run.sh
QUOTED_ARGS=""
for arg in "$@"; do
  QUOTED_ARGS+=" $(printf '%q' "${arg}")"
done

DOCKER_EXTRA_ARGS="--device ${SERIAL_DEV} --group-add ${SERIAL_GID}" \
  "${ROOT_DIR}/scripts/docker-run.sh" \
  "/workspace/host/rust/target/debug/nb --rpc serial://${SERIAL_DEV}@${SERIAL_BAUD}${QUOTED_ARGS}"
