// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Zephyr Virtual Hardware Bus Bridge (Option A):
// Registers real Zephyr I2C, SPI, ADC, and DAC devices that forward every
// bus transaction over a dedicated UART (`nb_virtbus_uart`, UART4 on QEMU
// mps2-an521) to the external Rust `nearlybench-plantsim` simulator.

#pragma once

#include <zephyr/device.h>

namespace nearlybench::virt_bus {

// Initializes the UART link to the Rust VirtualHardwarePlant simulator.
bool Init();

// Standard Zephyr driver devices backed by the Rust virtual bus bridge.
const struct device* GetI2cDevice();
const struct device* GetSpiDevice();
const struct device* GetAdcDevice();
const struct device* GetDacDevice(int ch);

}  // namespace nearlybench::virt_bus
