#!/usr/bin/env bash
# Copyright 2026 NearlyBench Contributors
# SPDX-License-Identifier: Apache-2.0
#
# Run any KiCad 9 / KiCAD-MCP-Server / easyeda2kicad command inside the
# reproducible NearlyBench KiCad container while preserving host file ownership
# and persisting the local JLCPCB SQLite parts catalog in a named Docker volume.
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
IMAGE="${NEARLYBENCH_KICAD_IMAGE:-nearlybench-kicad:latest}"
DOCKER_EXTRA_ARGS="${DOCKER_EXTRA_ARGS:-}"

# Ensure named cache volume exists for JLCPCB SQLite DB & KiCad config
docker volume inspect nearlybench-kicad-cache >/dev/null 2>&1 || \
    docker volume create nearlybench-kicad-cache >/dev/null

TTY_FLAGS=""
if [ -t 0 ] && [ -t 1 ]; then
    TTY_FLAGS="-it"
fi

exec docker run --rm ${TTY_FLAGS} \
    --user "$(id -u):$(id -g)" \
    -v "${ROOT_DIR}:/workspace" \
    -v "nearlybench-kicad-cache:/tmp/kicad-data" \
    -e HOME=/tmp \
    -e XDG_DATA_HOME=/tmp/kicad-data \
    -e XDG_CONFIG_HOME=/tmp/kicad-data/config \
    -e XDG_CACHE_HOME=/tmp/kicad-data/cache \
    -e KICAD_PYTHON=/opt/kicad-venv/bin/python3 \
    -e KICAD_MCP_LOG_DIR=/tmp/kicad-data/logs \
    ${DOCKER_EXTRA_ARGS} \
    -w /workspace \
    "${IMAGE}" \
    bash -c 'export PATH="/opt/kicad-venv/bin:${PATH}"; mkdir -p /tmp/kicad-data/config/kicad/9.0; [ -f /tmp/kicad-data/config/kicad/9.0/sym-lib-table ] || cp /usr/share/kicad/template/sym-lib-table /tmp/kicad-data/config/kicad/9.0/; [ -f /tmp/kicad-data/config/kicad/9.0/fp-lib-table ] || cp /usr/share/kicad/template/fp-lib-table /tmp/kicad-data/config/kicad/9.0/; '"$*"
