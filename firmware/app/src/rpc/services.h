// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0

#pragma once

#include "pw_rpc/server.h"

namespace nearlybench::rpc {

// Registers all NearlyBench Nanopb RPC services with the Pigweed RPC server.
void RegisterAllServices(pw::rpc::Server& server);

}  // namespace nearlybench::rpc
