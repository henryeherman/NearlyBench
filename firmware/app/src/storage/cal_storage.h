// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0
//
// CRC-32 protected non-volatile CalibrationData persistence (Zephyr NVS).

#pragma once

#include <cstdint>

#include "lab_instrument.pb.h"

namespace nearlybench::storage {

// Initializes NVS on `storage_partition` (when CONFIG_NEARLYBENCH_NVS_CAL=y).
bool CalStorageInit();

// Computes the IEEE CRC-32 over the calibration float coefficients.
uint32_t ComputeCalibrationCrc(const nearlybench_v1_CalibrationData& cal);

// Loads calibration data from NVS and validates magic, version, and CRC-32.
// Returns true if valid persisted calibration was loaded.
bool CalStorageLoad(nearlybench_v1_CalibrationData* out);

// Saves calibration data (with computed CRC-32) to NVS flash.
bool CalStorageSave(nearlybench_v1_CalibrationData* cal);

// Populates unity fallback calibration coefficients.
void FillDefaultCalibration(nearlybench_v1_CalibrationData* out);

}  // namespace nearlybench::storage
