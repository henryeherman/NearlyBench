#!/usr/bin/env bash
# Copyright 2026 NearlyBench Contributors
# SPDX-License-Identifier: Apache-2.0
#
# Stdio MCP launcher for mixelpixx/KiCAD-MCP-Server running inside the
# reproducible nearlybench-kicad:latest Docker image.
# Registered in ~/.gemini/config/mcp_config.json for Antigravity / Claude / IDE clients.
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
IMAGE="${NEARLYBENCH_KICAD_IMAGE:-nearlybench-kicad:latest}"
TOOLBOXES="${KICAD_MCP_TOOLBOXES:-all}"

docker volume inspect nearlybench-kicad-cache >/dev/null 2>&1 || \
    docker volume create nearlybench-kicad-cache >/dev/null

# IMPORTANT: Never print anything to stdout (MCP JSON-RPC speaks on stdio).
# Use -i (interactive stdin, NO -t tty) so binary/JSON framing is 100% clean.
exec docker run --rm -i \
    --user "$(id -u):$(id -g)" \
    -v "${ROOT_DIR}:/workspace" \
    -v "nearlybench-kicad-cache:/tmp/kicad-data" \
    -e HOME=/tmp \
    -e XDG_DATA_HOME=/tmp/kicad-data \
    -e XDG_CONFIG_HOME=/tmp/kicad-data/config \
    -e XDG_CACHE_HOME=/tmp/kicad-data/cache \
    -e KICAD_PYTHON=/opt/kicad-venv/bin/python3 \
    -e KICAD_MCP_TOOLBOXES="${TOOLBOXES}" \
    -e KICAD_MCP_LOG_LEVEL="${KICAD_MCP_LOG_LEVEL:-info}" \
    -w /workspace \
    "${IMAGE}" \
    node /opt/kicad-mcp/dist/index.js "$@"
