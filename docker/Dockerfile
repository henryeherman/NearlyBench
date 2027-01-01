# Copyright 2026 NearlyBench Contributors
# SPDX-License-Identifier: Apache-2.0
#
# Reproducible development & CI container for NearlyBench:
# - Zephyr SDK 1.0.1 (arm-zephyr-eabi for Cortex-M33 QEMU & FRDM-MCXN947)
# - QEMU (qemu-system-arm with mps2-an521 dual Cortex-M33)
# - Rust stable toolchain (SDK, simulator bridge, CLI, AI-agent API)
# - Python venv with west, protobuf, and Pigweed codegen deps

FROM ubuntu:24.04

ARG DEBIAN_FRONTEND=noninteractive
ARG ZEPHYR_SDK_VERSION=1.0.1

RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates \
    ccache \
    cmake \
    curl \
    device-tree-compiler \
    dfu-util \
    file \
    g++ \
    gcc \
    gcc-multilib \
    g++-multilib \
    git \
    gperf \
    libmagic1 \
    libssl-dev \
    make \
    ninja-build \
    pkg-config \
    protobuf-compiler \
    python3 \
    python3-dev \
    python3-pip \
    python3-venv \
    qemu-system-arm \
    socat \
    wget \
    xz-utils \
    && rm -rf /var/lib/apt/lists/*

# Install Zephyr SDK (minimal + arm-zephyr-eabi toolchain)
WORKDIR /opt
RUN wget -q "https://github.com/zephyrproject-rtos/sdk-ng/releases/download/v${ZEPHYR_SDK_VERSION}/zephyr-sdk-${ZEPHYR_SDK_VERSION}_linux-x86_64_minimal.tar.xz" \
    && tar -xf "zephyr-sdk-${ZEPHYR_SDK_VERSION}_linux-x86_64_minimal.tar.xz" \
    && rm "zephyr-sdk-${ZEPHYR_SDK_VERSION}_linux-x86_64_minimal.tar.xz" \
    && cd "zephyr-sdk-${ZEPHYR_SDK_VERSION}" \
    && ./setup.sh -t arm-zephyr-eabi -c \
    && chmod -R a+rX "/opt/zephyr-sdk-${ZEPHYR_SDK_VERSION}"

# Python virtual environment for west, Zephyr scripts, Nanopb & Pigweed proto compiler
RUN python3 -m venv /opt/venv \
    && /opt/venv/bin/pip install --no-cache-dir --upgrade pip wheel setuptools \
    && /opt/venv/bin/pip install --no-cache-dir \
        west==1.5.0 \
        pyelftools \
        pyyaml \
        packaging \
        kconfiglib \
        pyserial \
        protobuf \
        grpcio-tools \
        mypy-protobuf \
        intelhex \
        canopen \
        jsonschema \
        psutil \
        semver \
        six \
    && chmod -R a+rX /opt/venv

# Install Rust stable toolchain globally (usable under any --user UID:GID)
ENV RUSTUP_HOME=/opt/rust/rustup \
    CARGO_HOME=/opt/cargo-cache
RUN mkdir -p /opt/rust/rustup /opt/cargo-cache \
    && curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \
        | sh -s -- -y --default-toolchain stable --profile minimal --no-modify-path \
    && ln -sf /opt/cargo-cache/bin /opt/rust/bin \
    && chmod -R a+rX /opt/rust \
    && chmod -R a+rwX /opt/cargo-cache

ENV ZEPHYR_SDK_INSTALL_DIR=/opt/zephyr-sdk-${ZEPHYR_SDK_VERSION} \
    ZEPHYR_TOOLCHAIN_VARIANT=zephyr \
    ZEPHYR_BASE=/workspace/firmware/zephyr \
    PW_ROOT=/workspace/firmware/deps/pigweed \
    PATH="/opt/protoc/bin:/opt/venv/bin:/opt/rust/bin:/opt/cargo-cache/bin:${PATH}" \
    HOME=/tmp

# Install modern protoc (v28.3) required by upstream Pigweed (--experimental_editions)
RUN wget -q "https://github.com/protocolbuffers/protobuf/releases/download/v28.3/protoc-28.3-linux-x86_64.zip" -O /tmp/protoc.zip \
    && python3 -m zipfile -e /tmp/protoc.zip /opt/protoc \
    && chmod +x /opt/protoc/bin/protoc \
    && chmod -R a+rX /opt/protoc \
    && rm /tmp/protoc.zip

# Desktop GUI (eframe/egui) Linux libraries for building & running nb-app
RUN apt-get update && apt-get install -y --no-install-recommends \
    libegl1-mesa-dev \
    libfontconfig1-dev \
    libgl1-mesa-dev \
    libgtk-3-dev \
    libwayland-dev \
    libx11-dev \
    libxcb-render0-dev \
    libxcb-shape0-dev \
    libxcb-xfixes0-dev \
    libxkbcommon-dev \
    && rm -rf /var/lib/apt/lists/*

# Node.js & npm for building/testing the host/web TypeScript + WebGL2 + WebUSB browser UI
RUN apt-get update && apt-get install -y --no-install-recommends \
    nodejs \
    npm \
    lcov \
    && rm -rf /var/lib/apt/lists/*

# Rust clippy linter for CI static-analysis gate
RUN rustup component add clippy \
    && chmod -R a+rX /opt/rust \
    && chmod -R a+rwX /opt/cargo-cache

# Analog circuit SPICE verification (ngspice shared library + PySpice in venv)
RUN apt-get update && apt-get install -y --no-install-recommends \
    ngspice \
    libngspice0 \
    libngspice0-dev \
    && rm -rf /var/lib/apt/lists/* \
    && /opt/venv/bin/pip install --no-cache-dir "numpy<2" PySpice \
    && chmod -R a+rX /opt/venv

# RISC-V Zephyr SDK toolchain (for WCH CH32H417 QingKe V3F/V5F) + libusb for WCH-LinkE
RUN apt-get update && apt-get install -y --no-install-recommends \
    libusb-1.0-0-dev \
    && rm -rf /var/lib/apt/lists/* \
    && cd "/opt/zephyr-sdk-${ZEPHYR_SDK_VERSION}" \
    && ./setup.sh -t riscv64-zephyr-elf -c \
    && chmod -R a+rX "/opt/zephyr-sdk-${ZEPHYR_SDK_VERSION}"

# RISC-V QEMU (qemu-system-riscv32) for running NearlyBench RISC-V firmware in simulation
RUN apt-get update && apt-get install -y --no-install-recommends \
    qemu-system-misc \
    && rm -rf /var/lib/apt/lists/*

# Rust WCH-LinkE flasher/probe CLI (supports WCH CH32H417 dual-core flashing via 1a86:8010)
RUN apt-get update && apt-get install -y --no-install-recommends \
    libudev-dev \
    && rm -rf /var/lib/apt/lists/* \
    && cargo install --locked --git https://github.com/ch32-rs/wlink \
    && chmod -R a+rX /opt/rust \
    && chmod -R a+rwX /opt/cargo-cache

# Runtime X11/OpenGL/xkbcommon-x11 libraries for running nb-app GUI inside Docker
RUN apt-get update && apt-get install -y --no-install-recommends \
    libxkbcommon-x11-0 \
    libxcursor1 \
    libxi6 \
    libxrandr2 \
    libgl1 \
    libglx-mesa0 \
    libegl1 \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /workspace
CMD ["/bin/bash"]
