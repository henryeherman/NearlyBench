# Copyright 2026 NearlyBench Contributors
# SPDX-License-Identifier: Apache-2.0

IMAGE ?= nearlybench-dev:latest
DOCKER_RUN := ./scripts/docker-run.sh
ARGS ?= --help

.PHONY: help setup docker-build west-init fw-qemu fw-frdm fw-native rust-build rust-test web-install web-build web-test web-dev sim-up app mcp-app teach-demo nb mcp verify-e2e test-integration test eol-check clean all shell

help:
	@echo "NearlyBench Docker-backed build & simulation targets:"
	@echo "  make setup         - Full one-command bootstrap: docker-build + west-init + all + test"
	@echo "  make docker-build  - Build reproducible Docker image (Zephyr SDK, QEMU, Rust, protoc, GUI libs)"
	@echo "  make west-init     - Initialize & update Zephyr + Pigweed west workspace"
	@echo "  make fw-qemu       - Build Cortex-M33 firmware for QEMU (mps2/an521/cpu0)"
	@echo "  make fw-frdm       - Cross-compile firmware for NXP FRDM-MCXN947 (verify HW build)"
	@echo "  make fw-native     - Build firmware for Zephyr native_sim"
	@echo "  make rust-build    - Build Rust workspace (proto, core, sim, cli, agent, desktop app)"
	@echo "  make rust-test     - Run Rust unit tests"
	@echo "  make web-install   - Install host/web TypeScript/Vite npm dependencies"
	@echo "  make web-build     - Type-check & build host/web WebGL2 + WebUSB browser bundle"
	@echo "  make web-test      - Run host/web unit tests (HDLC, FFT, Morse decoder)"
	@echo "  make web-dev       - Serve host/web Vite dev server on http://127.0.0.1:5173"
	@echo "  make sim-up        - Launch QEMU Cortex-M33 + multi-client RPC mux & AI-Agent HTTP API on :8080"
	@echo "  make app           - Launch NearlyBench desktop GUI (nb-app) with Live Control RPC on :8090"
	@echo "  make teach-demo    - Run guided Python RC Low-Pass Filter & Safety Lab against live nb-app"
	@echo "  make mcp-app       - Run MCP AI-Agent server co-piloting live nb-app (:8090, zero USB contention)"
	@echo "  make nb ARGS='...' - Run NearlyBench CLI (supports both direct & 'nb app ...' live GUI control)"
	@echo "  make mcp           - Run MCP stdio server directly against simulator (:4441)"
	@echo "  make test          - Run ALL test suites (rust-test, web-test, verify-e2e, test-integration)"
	@echo "  make verify-e2e    - Run full automated 9-stage QEMU + RPC + SUMP + BP + AI + App RPC test"
	@echo "  make test-integration - Run Python Integration/HIL & EOL acceptance suite against live QEMU"
	@echo "  make eol-check     - Run Qty-25 EOL manufacturing acceptance test against running nb-app (:8090)"
	@echo "  make all           - Build QEMU fw, FRDM-MCXN947 fw, Rust workspace, and WebGL UI"
	@echo "  make shell         - Open interactive shell inside Docker container"
	@echo "  make clean         - Remove firmware and Rust build artifacts"

setup: docker-build west-init all test

docker-build:
	docker build -t $(IMAGE) -f docker/Dockerfile .
	docker volume create nearlybench-cargo-cache >/dev/null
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

web-install:
	$(DOCKER_RUN) 'cd /workspace/host/web && npm install --no-audit --no-fund'

web-build:
	$(DOCKER_RUN) 'cd /workspace/host/web && if [ ! -d node_modules ]; then npm install --no-audit --no-fund; fi && npm run build'

web-test:
	$(DOCKER_RUN) 'cd /workspace/host/web && if [ ! -d node_modules ]; then npm install --no-audit --no-fund; fi && npm test'

WEB_PORT ?= 5173

web-dev:
	DOCKER_EXTRA_ARGS="--network host" $(DOCKER_RUN) 'cd /workspace/host/web && if [ ! -d node_modules ]; then npm install --no-audit --no-fund; fi && npm run dev -- --host 0.0.0.0 --port $(WEB_PORT)'

BASE_PORT ?= 4440
HTTP_PORT ?= 8080
APP_RPC_PORT ?= 8090

sim-up:
	DOCKER_EXTRA_ARGS="--network host" $(DOCKER_RUN) '/workspace/host/rust/target/debug/nb-sim --elf /workspace/firmware/build-qemu/zephyr/zephyr.elf --base-port $(BASE_PORT) --http-bind 0.0.0.0:$(HTTP_PORT)'

app:
	DOCKER_EXTRA_ARGS="--network host -e DISPLAY=$${DISPLAY:-:0} -v /tmp/.X11-unix:/tmp/.X11-unix" $(DOCKER_RUN) '/workspace/host/rust/target/debug/nb-app --rpc 127.0.0.1:$$(( $(BASE_PORT) + 1 )) --control-http 127.0.0.1:$(APP_RPC_PORT)'

teach-demo:
	DOCKER_EXTRA_ARGS="--network host" $(DOCKER_RUN) 'python3 /workspace/examples/teach_rc_filter.py --url http://127.0.0.1:$(APP_RPC_PORT)'

mcp-app:
	DOCKER_EXTRA_ARGS="--network host" $(DOCKER_RUN) '/workspace/host/rust/target/debug/nb-agent --app-rpc http://127.0.0.1:$(APP_RPC_PORT) --mcp'

nb:
	DOCKER_EXTRA_ARGS="--network host" $(DOCKER_RUN) '/workspace/host/rust/target/debug/nb --app-rpc http://127.0.0.1:$(APP_RPC_PORT) $(ARGS)'

mcp:
	DOCKER_EXTRA_ARGS="--network host" $(DOCKER_RUN) '/workspace/host/rust/target/debug/nb-agent --rpc 127.0.0.1:$$(( $(BASE_PORT) + 1 )) --mcp'

verify-e2e:
	$(DOCKER_RUN) './scripts/verify-e2e.sh'

test-integration:
	$(DOCKER_RUN) './scripts/run-integration.sh'

test: rust-test web-test verify-e2e test-integration

eol-check:
	DOCKER_EXTRA_ARGS="--network host" $(DOCKER_RUN) 'python3 /workspace/tests/eol_acceptance.py --url http://127.0.0.1:$(APP_RPC_PORT) --out-dir /workspace/build'

all: fw-qemu fw-frdm rust-build web-build

shell:
	$(DOCKER_RUN) 'bash'

clean:
	rm -rf firmware/build-* host/rust/target host/web/dist
