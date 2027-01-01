# Copyright 2026 NearlyBench Contributors
# SPDX-License-Identifier: Apache-2.0

IMAGE ?= nearlybench-dev:latest
DOCKER_RUN := ./scripts/docker-run.sh
ARGS ?= --help

.PHONY: help setup docker-build west-init fw-qemu fw-qemu-virtbus fw-qemu-riscv fw-frdm fw-ch32h417 probe-ch32h417 reset-ch32h417 flash-ch32h417 nb-ch32h417 app-ch32h417 verify-ch32h417-hw fw-native fw-test spice-test spice-plots rust-build rust-test rust-lint web-install web-build web-test web-coverage web-dev sim-up sim-up-virtbus sim-up-riscv app mcp-app teach-demo nb mcp verify-e2e verify-virtbus verify-riscv test-integration test coverage eol-check clean distclean all shell

help:
	@echo "NearlyBench Docker-backed build & simulation targets:"
	@echo "  make setup         - Full one-command bootstrap: docker-build + west-init + all + test"
	@echo "  make docker-build  - Build reproducible Docker image (Zephyr SDK, QEMU, Rust, protoc, GUI libs)"
	@echo "  make west-init     - Initialize & update Zephyr + Pigweed west workspace"
	@echo "  make fw-qemu       - Build Cortex-M33 firmware for QEMU (mps2/an521/cpu0, built-in plant)"
	@echo "  make fw-qemu-virtbus - Build Cortex-M33 QEMU firmware running REAL I2C/SPI/ADC/DAC drivers over Rust PlantSim bridge"
	@echo "  make fw-qemu-riscv - Build RISC-V 32 firmware for QEMU (qemu_riscv32)"
	@echo "  make fw-frdm       - Cross-compile firmware for NXP FRDM-MCXN947 (verify HW build)"
	@echo "  make fw-ch32h417   - Cross-compile dual-core RISC-V firmware for MuseLab nanoCH32H417 (V3F + V5F merged .bin)"
	@echo "  make probe-ch32h417 - Probe connected nanoCH32H417 via on-board WCH-LinkE (wlink status)"
	@echo "  make reset-ch32h417 - Reset connected nanoCH32H417 via on-board WCH-LinkE (wlink reset)"
	@echo "  make flash-ch32h417 - Flash merged nanoch32h417_dual.bin via on-board WCH-LinkE (wlink)"
	@echo "  make nb-ch32h417 ARGS='info' - Run CLI pw_rpc directly against physical nanoCH32H417 (auto-detects WCH-LinkE serial)"
	@echo "  make app-ch32h417  - Launch desktop GUI (nb-app) connected to physical nanoCH32H417 (auto-detects WCH-LinkE serial)"
	@echo "  make verify-ch32h417-hw - Run 6-stage automated real-silicon HIL acceptance suite on connected nanoCH32H417"
	@echo "  make fw-native     - Build firmware for Zephyr native_sim"
	@echo "  make fw-test       - Build & run firmware Zephyr ztest unit tests on native_sim (ASan+UBSan)"
	@echo "  make spice-test    - Run PySpice + ngspice analog circuit verification (AFE, AWG, DMM, PSU)"
	@echo "  make spice-plots   - Generate PySpice + ngspice PNG plots & summary JSON in hardware/sim/plots/"
	@echo "  make rust-build    - Build Rust workspace (proto, core, sim, cli, agent, desktop app)"
	@echo "  make rust-test     - Run Rust unit tests"
	@echo "  make rust-lint     - Run cargo clippy static analysis (-D warnings)"
	@echo "  make web-install   - Install host/web TypeScript/Vite npm dependencies"
	@echo "  make web-build     - Type-check & build host/web WebGL2 + WebUSB browser bundle"
	@echo "  make web-test      - Run host/web unit tests (HDLC, FFT, Morse, WebUSB/AppRPC transport)"
	@echo "  make web-coverage  - Run host/web V8 code coverage report"
	@echo "  make web-dev       - Serve host/web Vite dev server on http://127.0.0.1:5173"
	@echo "  make sim-up        - Launch QEMU Cortex-M33 + multi-client RPC mux & AI-Agent HTTP API on :8080"
	@echo "  make app           - Launch NearlyBench desktop GUI (nb-app) with Live Control RPC on :8090"
	@echo "  make teach-demo    - Run guided Python RC Low-Pass Filter & Safety Lab against live nb-app"
	@echo "  make mcp-app       - Run MCP AI-Agent server co-piloting live nb-app (:8090, zero USB contention)"
	@echo "  make nb ARGS='...' - Run NearlyBench CLI (supports both direct & 'nb app ...' live GUI control)"
	@echo "  make mcp           - Run MCP stdio server directly against simulator (:4441)"
	@echo "  make test          - Run ALL test suites (fw-test, spice-test, rust-lint, rust-test, web-test, verify-e2e, verify-virtbus, verify-riscv, test-integration)"
	@echo "  make coverage      - Generate Firmware (gcov/lcov) & Web (V8) coverage reports"
	@echo "  make verify-e2e    - Run full automated 9-stage ARM QEMU + RPC + SUMP + BP + AI + App RPC test"
	@echo "  make verify-virtbus - Run closed-loop Option A test (real C++ I2C/SPI/ADC/DAC drivers in QEMU -> Rust PlantSim)"
	@echo "  make verify-riscv  - Run automated 5-stage RISC-V 32 QEMU (qemu_riscv32) pw_rpc E2E test"
	@echo "  make test-integration - Run Python Integration/HIL & EOL acceptance suite against live QEMU"
	@echo "  make eol-check     - Run Qty-25 EOL manufacturing acceptance test against running nb-app (:8090)"
	@echo "  make all           - Build QEMU fw, FRDM-MCXN947 fw, Rust workspace, and WebGL UI"
	@echo "  make shell         - Open interactive shell inside Docker container"
	@echo "  make clean         - Remove build, test, coverage, and simulator flash artifacts"
	@echo "  make distclean     - Also remove downloaded west modules, node_modules, and Cargo cache"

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

fw-qemu-virtbus:
	$(DOCKER_RUN) 'cd /workspace/firmware && \
		west build -b mps2/an521/cpu0 -d build-qemu-virtbus app -- \
		-DEXTRA_CONF_FILE=boards/mps2_an521_virtbus.conf \
		-DDTC_OVERLAY_FILE="boards/mps2_an521_cpu0.overlay;boards/mps2_an521_virtbus.overlay"'

fw-qemu-riscv:
	$(DOCKER_RUN) 'cd /workspace/firmware && \
		west build -b qemu_riscv32 -d build-qemu-riscv app'

fw-frdm:
	$(DOCKER_RUN) 'cd /workspace/firmware && \
		west build -b frdm_mcxn947/mcxn947/cpu0 -d build-frdm app'

fw-ch32h417:
	$(DOCKER_RUN) 'cd /workspace/firmware && \
		west build -b nanoch32h417/ch32h417/v3f -d build-ch32h417-v3f zephyr/samples/basic/minimal -- -DBOARD_ROOT=/workspace/firmware && \
		west build -b nanoch32h417/ch32h417/v5f -d build-ch32h417-v5f app && \
		mkdir -p build-ch32h417 && \
		python3 -c "from pathlib import Path; w=Path(\"build-ch32h417-v3f/zephyr/zephyr.bin\").read_bytes(); a=Path(\"build-ch32h417-v5f/zephyr/zephyr.bin\").read_bytes(); m=bytearray([0xff])*0x10000; m[:len(w)]=w; Path(\"build-ch32h417/nanoch32h417_dual.bin\").write_bytes(m+a); print(f\"Merged nanoch32h417_dual.bin: V3F={len(w)}B + V5F={len(a)}B -> {len(m)+len(a)}B\")"'

SERIAL_DEV ?=
SERIAL_BAUD ?= 115200

probe-ch32h417:
	DOCKER_EXTRA_ARGS="--device /dev/bus/usb" $(DOCKER_RUN) 'wlink status'

reset-ch32h417:
	DOCKER_EXTRA_ARGS="--device /dev/bus/usb" $(DOCKER_RUN) 'wlink reset'

flash-ch32h417:
	./scripts/flash-ch32h417.sh

nb-ch32h417:
	SERIAL_DEV=$(SERIAL_DEV) SERIAL_BAUD=$(SERIAL_BAUD) ./scripts/nb-ch32h417.sh $(ARGS)

app-ch32h417:
	@DEV=$$(SERIAL_DEV=$(SERIAL_DEV) ./scripts/find-ch32h417-port.sh); \
	GID=$$(stat -c '%g' "$$DEV"); \
	DOCKER_EXTRA_ARGS="--network host --device $$DEV --group-add $$GID -e DISPLAY=$${DISPLAY:-:0} -v /tmp/.X11-unix:/tmp/.X11-unix" $(DOCKER_RUN) "/workspace/host/rust/target/debug/nb-app --rpc serial://$$DEV@$(SERIAL_BAUD) --control-http 127.0.0.1:$(APP_RPC_PORT)"

verify-ch32h417-hw:
	SERIAL_DEV=$(SERIAL_DEV) SERIAL_BAUD=$(SERIAL_BAUD) ./scripts/verify-ch32h417-hw.sh

fw-native:
	$(DOCKER_RUN) 'cd /workspace/firmware && \
		west build -b native_sim -d build-native app'

fw-test:
	$(DOCKER_RUN) 'cd /workspace/firmware && \
		west build -b native_sim/native/64 -d build-ztest tests && \
		./build-ztest/zephyr/zephyr.exe'

spice-test:
	$(DOCKER_RUN) 'python3 /workspace/hardware/sim/test_analog_circuits.py'

spice-plots:
	$(DOCKER_RUN) 'python3 /workspace/hardware/sim/generate_plots.py'

rust-build:
	$(DOCKER_RUN) 'cd /workspace/host/rust && cargo build'

rust-test:
	$(DOCKER_RUN) 'cd /workspace/host/rust && cargo test'

rust-lint:
	$(DOCKER_RUN) 'cd /workspace/host/rust && cargo clippy --workspace --all-targets -- -D warnings'

web-install:
	$(DOCKER_RUN) 'cd /workspace/host/web && npm install --no-audit --no-fund'

web-build:
	$(DOCKER_RUN) 'cd /workspace/host/web && if [ ! -d node_modules ]; then npm install --no-audit --no-fund; fi && npm run build'

web-test:
	$(DOCKER_RUN) 'cd /workspace/host/web && if [ ! -d node_modules ]; then npm install --no-audit --no-fund; fi && npm test'

web-coverage:
	$(DOCKER_RUN) 'cd /workspace/host/web && if [ ! -d node_modules ]; then npm install --no-audit --no-fund; fi && npm run coverage'

WEB_PORT ?= 5173

web-dev:
	DOCKER_EXTRA_ARGS="--network host" $(DOCKER_RUN) 'cd /workspace/host/web && if [ ! -d node_modules ]; then npm install --no-audit --no-fund; fi && npm run dev -- --host 0.0.0.0 --port $(WEB_PORT)'

BASE_PORT ?= 4440
HTTP_PORT ?= 8080
APP_RPC_PORT ?= 8090

sim-up:
	DOCKER_EXTRA_ARGS="--network host" $(DOCKER_RUN) '/workspace/host/rust/target/debug/nb-sim --elf /workspace/firmware/build-qemu/zephyr/zephyr.elf --base-port $(BASE_PORT) --http-bind 0.0.0.0:$(HTTP_PORT)'

sim-up-virtbus:
	DOCKER_EXTRA_ARGS="--network host" $(DOCKER_RUN) '/workspace/host/rust/target/debug/nb-sim --virtbus --elf /workspace/firmware/build-qemu-virtbus/zephyr/zephyr.elf --base-port $(BASE_PORT) --http-bind 0.0.0.0:$(HTTP_PORT)'

sim-up-riscv:
	DOCKER_EXTRA_ARGS="--network host" $(DOCKER_RUN) '/workspace/host/rust/target/debug/nb-sim --arch riscv32 --elf /workspace/firmware/build-qemu-riscv/zephyr/zephyr.elf --base-port $(BASE_PORT) --http-bind 0.0.0.0:$(HTTP_PORT)'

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

verify-virtbus:
	$(DOCKER_RUN) './scripts/verify-virtbus.sh'

verify-riscv:
	$(DOCKER_RUN) './scripts/verify-riscv-qemu.sh'

test-integration:
	$(DOCKER_RUN) './scripts/run-integration.sh'

test: fw-test spice-test rust-lint rust-test web-test verify-e2e verify-virtbus verify-riscv test-integration

coverage: web-coverage
	$(DOCKER_RUN) 'cd /workspace/firmware && \
		west build -b native_sim/native/64 -d build-ztest-cov tests --pristine -- -DCONFIG_COVERAGE=y -DCONFIG_ASAN=n -DCONFIG_UBSAN=n && \
		./build-ztest-cov/zephyr/zephyr.exe && \
		lcov --capture --directory build-ztest-cov/CMakeFiles/app.dir --output-file /tmp/fw-cov.info --ignore-errors mismatch,gcov,unused >/dev/null 2>&1 && \
		lcov --extract /tmp/fw-cov.info "/workspace/firmware/app/src/*" --output-file /workspace/firmware/build-ztest-cov/firmware.lcov --ignore-errors unused && \
		lcov --summary /workspace/firmware/build-ztest-cov/firmware.lcov'

eol-check:
	DOCKER_EXTRA_ARGS="--network host" $(DOCKER_RUN) 'python3 /workspace/tests/eol_acceptance.py --url http://127.0.0.1:$(APP_RPC_PORT) --out-dir /workspace/build'

all: fw-qemu fw-qemu-virtbus fw-qemu-riscv fw-frdm fw-ch32h417 rust-build web-build

shell:
	$(DOCKER_RUN) 'bash'

clean:
	rm -rf firmware/build-* firmware/flash.bin host/rust/target host/web/dist host/web/coverage build

distclean: clean
	rm -rf firmware/.west firmware/zephyr firmware/modules firmware/deps host/web/node_modules
	docker volume rm nearlybench-cargo-cache >/dev/null 2>&1 || true
