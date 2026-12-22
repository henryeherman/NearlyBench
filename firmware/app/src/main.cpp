// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0

#include <zephyr/kernel.h>
#include <zephyr/logging/log.h>

#include "bus_pirate/bp_cli.h"
#include "hal/nb_hal.h"
#include "rpc/rpc_server.h"
#include "sump/sump_engine.h"

LOG_MODULE_REGISTER(nearlybench_main, LOG_LEVEL_INF);

int main() {
  LOG_INF("=== NearlyBench Firmware v0.1.0 (%s) ===", CONFIG_BOARD);

  nearlybench::hal::Init();

#if IS_ENABLED(CONFIG_NEARLYBENCH_ENABLE_SUMP)
  nearlybench::sump::StartSumpThread();
#endif

#if IS_ENABLED(CONFIG_NEARLYBENCH_ENABLE_BUS_PIRATE)
  nearlybench::bus_pirate::StartCliThread();
#endif

  // Enters Pigweed pw_rpc + pw_hdlc dispatch loop (never returns)
  nearlybench::rpc::RunServerForever();
}
