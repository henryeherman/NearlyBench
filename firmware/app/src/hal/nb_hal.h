// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0

#pragma once

#include <cstddef>
#include <cstdint>

#include "lab_instrument.pb.h"
#include "sim_bench.pb.h"

namespace nearlybench::hal {

// Initializes the hardware (or simulator) backend.
void Init();

// Device identity & capabilities.
void GetDeviceInfo(nearlybench_v1_DeviceInfo* out);

// Oscilloscope (CH1, CH2)
void ScopeConfigure(const nearlybench_v1_ScopeConfig& cfg,
                    nearlybench_v1_ScopeStatus* status);
void ScopeCaptureFrame(const nearlybench_v1_CaptureRequest& req,
                       nearlybench_v1_ScopeFrame* frame);

// Arbitrary Waveform Generator (AWG1, AWG2)
void AwgSetChannel(const nearlybench_v1_AwgChannelConfig& cfg,
                   nearlybench_v1_AwgStatus* status);
void AwgUploadArbitrary(const nearlybench_v1_ArbitraryBuffer& buf,
                        nearlybench_v1_AwgStatus* status);
void AwgGetState(nearlybench_v1_AwgState* state);

// Programmable Power Supply (V+, V-, V_PWR + HUSB238 PD + INA219/226)
void PsuSetRails(const nearlybench_v1_RailSetpoints& setpoints,
                 nearlybench_v1_PowerTelemetry* telemetry);
void PsuGetTelemetry(nearlybench_v1_PowerTelemetry* telemetry);

// Digital Multimeter (V / Ohms / Diode / Continuity)
void DmmConfigure(const nearlybench_v1_DmmConfig& cfg,
                  nearlybench_v1_DmmReading* reading);
void DmmMeasure(nearlybench_v1_DmmReading* reading);

// Digital I/O (DIO 0-7 + VREF_OUT) & Logic Analyzer sampling
void DioSetConfig(const nearlybench_v1_DioConfig& cfg,
                  nearlybench_v1_DioState* state);
void DioGetState(nearlybench_v1_DioState* state);
// Fills `out_samples` with `count` 8-bit logic samples (DIO 0..7) at `sample_rate_hz`.
void DioSampleLogic(uint8_t* out_samples, size_t count, uint32_t sample_rate_hz);

// Built-In Self-Test (BIST) & Self-Calibration (Section 9)
void RunSelfTest(nearlybench_v1_SelfTestReport* report);
void RunSelfCalibration(nearlybench_v1_CalibrationData* cal);
void GetCalibration(nearlybench_v1_CalibrationData* cal);

// CMSIS-DAP v2 Target Programmer / Debugger (DIO0-2 SWD + VREF_OUT)
void DapConfigure(const nearlybench_v1_DapConfig& cfg,
                  nearlybench_v1_DapTargetInfo* info);
void DapProbeTarget(nearlybench_v1_DapTargetInfo* info);
void DapResetTarget(const nearlybench_v1_DapResetRequest& req,
                    nearlybench_v1_DapTargetInfo* info);
void DapFlashChunk(const nearlybench_v1_DapFlashRequest& req,
                   nearlybench_v1_DapFlashResponse* resp);
void DapGetStatus(nearlybench_v1_DapTargetInfo* info);

// Firmware OTA Updates (MCUboot A/B over pw_rpc) & QSPI USB Mass Storage Mode
void FwGetInfo(nearlybench_v1_FirmwareInfo* info);
void FwBeginUpdate(const nearlybench_v1_FirmwareBeginRequest& req,
                   nearlybench_v1_FirmwareOperationStatus* status);
void FwWriteChunk(const nearlybench_v1_FirmwareChunkRequest& req,
                  nearlybench_v1_FirmwareOperationStatus* status);
void FwFinalizeAndReboot(const nearlybench_v1_FirmwareFinalizeRequest& req,
                         nearlybench_v1_FirmwareOperationStatus* status);
void FwConfirmImage(nearlybench_v1_FirmwareOperationStatus* status);
void FwEnterMassStorageMode(const nearlybench_v1_FirmwareMscRequest& req,
                            nearlybench_v1_FirmwareOperationStatus* status);

// Simulator Bench Control (returns false on physical silicon)
bool SimConfigureBench(const nearlybench_sim_v1_SimBenchConfig& cfg,
                       nearlybench_sim_v1_SimBenchState* state);
bool SimInjectFault(const nearlybench_sim_v1_FaultInjection& faults,
                    nearlybench_sim_v1_SimBenchState* state);
bool SimGetState(nearlybench_sim_v1_SimBenchState* state);

}  // namespace nearlybench::hal
