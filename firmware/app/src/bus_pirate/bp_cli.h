// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0

#pragma once

#include <cstddef>

namespace nearlybench::bus_pirate {

// Executes a single Bus Pirate command line and writes human-readable output to `out`.
// Returns true on valid command.
bool ExecuteLine(const char* cmd, char* out, size_t out_size);

// Starts the interactive VT100 Bus Pirate CLI thread on `nb-bp-uart` (if present).
void StartCliThread();

}  // namespace nearlybench::bus_pirate
