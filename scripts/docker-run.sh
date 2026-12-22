#!/usr/bin/env bash
# Run any command inside the reproducible NearlyBench Docker build container
# while preserving host file ownership and caching Cargo crates.
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
IMAGE="${NEARLYBENCH_IMAGE:-nearlybench-dev:latest}"
DOCKER_EXTRA_ARGS="${DOCKER_EXTRA_ARGS:-}"

# Ensure named cargo cache volume exists and is writable by host UID
docker volume inspect nearlybench-cargo-cache >/dev/null 2>&1 || \
    docker volume create nearlybench-cargo-cache >/dev/null

TTY_FLAGS=""
if [ -t 0 ] && [ -t 1 ]; then
    TTY_FLAGS="-it"
fi

# Note: Mount Cargo registry/git cache at /tmp/cargo-cache so non-root UID can write cleanly
exec docker run --rm ${TTY_FLAGS} \
    --user "$(id -u):$(id -g)" \
    -v "${ROOT_DIR}:/workspace" \
    -v "nearlybench-cargo-cache:/tmp/cargo-cache" \
    -e CARGO_HOME=/tmp/cargo-cache \
    -e HOME=/tmp \
    -e PW_ROOT=/workspace/firmware/deps/pigweed \
    -e ZEPHYR_BASE=/workspace/firmware/zephyr \
    ${DOCKER_EXTRA_ARGS} \
    -w /workspace \
    "${IMAGE}" \
    bash -lc "$*"
