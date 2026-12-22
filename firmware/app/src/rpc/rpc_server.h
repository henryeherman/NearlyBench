// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0

#pragma once

namespace nearlybench::rpc {

// Starts the Pigweed RPC + HDLC transport loop on `nb-rpc-uart` (blocking).
[[noreturn]] void RunServerForever();

}  // namespace nearlybench::rpc
