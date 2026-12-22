# Copyright 2026 NearlyBench Contributors
# SPDX-License-Identifier: Apache-2.0

IMAGE ?= nearlybench-dev:latest
DOCKER_RUN := ./scripts/docker-run.sh

.PHONY: help docker-build west-init fw-qemu fw-frdm fw-native rust-build rust-test sim-up verify-e2e clean all shell

help:
	@echo "NearlyBench Docker-backed build & simulation targets:"
	@echo "  make docker-build  - Build reproducible Docker image (Zephyr SDK, QEMU, Rust, protoc)"
	@echo "  make west-init     - Initialize & update Zephyr + Pigweed west workspace"
	@echo "  make fw-qemu       - Build Cortex-M33 firmware for QEMU (mps2/an521/cpu0)"
	@echo "  make fw-frdm       - Cross-compile firmware for NXP FRDM-MCXN947 (verify HW build)"
	@echo "  make fw-native     - Build firmware for Zephyr native_sim"
	@echo "  make rust-build    - Build Rust workspace (proto, core, sim, cli, agent)"
	@echo "  make rust-test     - Run Rust unit tests"
	@echo "  make sim-up        - Launch QEMU Cortex-M33 + Rust bridge & AI Agent API on :8080"
	@echo "  make verify-e2e    - Run full automated QEMU + RPC + SUMP + Bus Pirate + AI API test"
	@echo "  make all           - Build QEMU fw, FRDM-MCXN947 fw, and Rust host workspace"
	@echo "  make shell         - Open interactive shell inside Docker container"

docker-build:
	docker build -t $(IMAGE) -f docker/Dockerfile .
	docker volume create nearlybench-cargo-cache >/dev/null
	docker run --rm -v nearlybench-cargo-cache:/tmp/cargo-cache alpine:3.19 chmod 777 /tmp/cargo-cache 2>/dev/null || \
		docker run --rm -v nearlybench-cargo-cache:/tmp/cargo-cache $(IMAGE) chmod 777 /tmp/cargo-cache

west-init:
	$(DOCKER_RUN) 'cd /workspace/firmware && \
		if [ ! -d .west ]; then west init -l app; fi && \
		west update --narrow -o=--depth=1'

fw-qemu:
	$(DOCKER_RUN) 'cd /workspace/firmware && \
		west build -b mps2/an521/cpu0 -d build-qemu app -- -DCMAKE_EXPORT_COMPILE_COMMANDS=ON'

fw-frdm:
	$(DOCKER_RUN) 'cd /workspace/firmware && \
		west build -b frdm_mcxn947/mcxn947/cpu0 -d build-frdm app'

fw-native:
	$(DOCKER_RUN) 'cd /workspace/firmware && \
		west build -b native_sim -d build-native app'

rust-build:
	$(DOCKER_RUN) 'cd /workspace/host/rust && cargo build'

rust-test:
	$(DOCKER_RUN) 'cd /workspace/host/rust && cargo test'

sim-up:
	DOCKER_EXTRA_ARGS="-p 4440:4440 -p 4441:4441 -p 4442:4442 -p 4443:4443 -p 8080:8080" \
		$(DOCKER_RUN) 'cd /workspace/host/rust && cargo run --bin nb-sim -- --elf /workspace/firmware/build-qemu/zephyr/zephyr.elf --http-bind 0.0.0.0:8080'

verify-e2e:
	$(DOCKER_RUN) './scripts/verify-e2e.sh'

all: fw-qemu fw-frdm rust-build

shell:
	$(DOCKER_RUN) 'bash'

clean:
	rm -rf firmware/build-* host/rust/target
