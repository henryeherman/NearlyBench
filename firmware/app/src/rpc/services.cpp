// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Pigweed pw_rpc Nanopb service implementations delegating to nearlybench::hal.

#include "rpc/services.h"

#include <zephyr/kernel.h>

#include <algorithm>
#include <cstring>

#include "bus_pirate/bp_cli.h"
#include "hal/nb_hal.h"
#include "lab_instrument.rpc.pb.h"
#include "sim_bench.rpc.pb.h"

namespace nearlybench::rpc {

namespace {

class SystemServiceImpl final
    : public nearlybench::v1::pw_rpc::nanopb::SystemService::Service<
          SystemServiceImpl> {
 public:
  pw::Status GetDeviceInfo(const nearlybench_v1_Empty& /*req*/,
                           nearlybench_v1_DeviceInfo& resp) {
    hal::GetDeviceInfo(&resp);
    return pw::OkStatus();
  }

  pw::Status Ping(const nearlybench_v1_PingRequest& req,
                  nearlybench_v1_PingResponse& resp) {
    resp.sequence = req.sequence;
    resp.uptime_ms = static_cast<uint32_t>(k_uptime_get_32());
    return pw::OkStatus();
  }
};

class ScopeServiceImpl final
    : public nearlybench::v1::pw_rpc::nanopb::ScopeService::Service<
          ScopeServiceImpl> {
 public:
  pw::Status Configure(const nearlybench_v1_ScopeConfig& req,
                       nearlybench_v1_ScopeStatus& resp) {
    hal::ScopeConfigure(req, &resp);
    return pw::OkStatus();
  }

  pw::Status CaptureFrame(const nearlybench_v1_CaptureRequest& req,
                          nearlybench_v1_ScopeFrame& resp) {
    hal::ScopeCaptureFrame(req, &resp);
    return pw::OkStatus();
  }

  void StreamSamples(const nearlybench_v1_StreamRequest& req,
                     ServerWriter<nearlybench_v1_ScopeFrame>& writer) {
    const uint32_t max_frames = req.max_frames > 0 ? std::min(req.max_frames, 100u) : 10u;
    const uint32_t interval_ms = std::max(req.interval_ms, 10u);
    nearlybench_v1_CaptureRequest cap = nearlybench_v1_CaptureRequest_init_zero;
    cap.channel_mask = req.channel_mask ? req.channel_mask : 0x3u;
    for (uint32_t i = 0; i < max_frames && writer.active(); ++i) {
      nearlybench_v1_ScopeFrame frame;
      hal::ScopeCaptureFrame(cap, &frame);
      if (!writer.Write(frame).ok()) break;
      if (i + 1 < max_frames) k_msleep(interval_ms);
    }
    writer.Finish(pw::OkStatus()).IgnoreError();
  }
};

class AwgServiceImpl final
    : public nearlybench::v1::pw_rpc::nanopb::AwgService::Service<AwgServiceImpl> {
 public:
  pw::Status SetChannel(const nearlybench_v1_AwgChannelConfig& req,
                        nearlybench_v1_AwgStatus& resp) {
    hal::AwgSetChannel(req, &resp);
    return pw::OkStatus();
  }

  pw::Status UploadArbitrary(const nearlybench_v1_ArbitraryBuffer& req,
                             nearlybench_v1_AwgStatus& resp) {
    hal::AwgUploadArbitrary(req, &resp);
    return pw::OkStatus();
  }

  pw::Status GetState(const nearlybench_v1_Empty& /*req*/,
                      nearlybench_v1_AwgState& resp) {
    hal::AwgGetState(&resp);
    return pw::OkStatus();
  }
};

class PowerSupplyServiceImpl final
    : public nearlybench::v1::pw_rpc::nanopb::PowerSupplyService::Service<
          PowerSupplyServiceImpl> {
 public:
  pw::Status SetRails(const nearlybench_v1_RailSetpoints& req,
                      nearlybench_v1_PowerTelemetry& resp) {
    hal::PsuSetRails(req, &resp);
    return pw::OkStatus();
  }

  pw::Status GetTelemetry(const nearlybench_v1_Empty& /*req*/,
                          nearlybench_v1_PowerTelemetry& resp) {
    hal::PsuGetTelemetry(&resp);
    return pw::OkStatus();
  }

  void StreamTelemetry(const nearlybench_v1_TelemetryStreamRequest& req,
                       ServerWriter<nearlybench_v1_PowerTelemetry>& writer) {
    const uint32_t max_samples =
        req.max_samples > 0 ? std::min(req.max_samples, 100u) : 5u;
    const uint32_t interval_ms = std::max(req.interval_ms, 20u);
    for (uint32_t i = 0; i < max_samples && writer.active(); ++i) {
      nearlybench_v1_PowerTelemetry t;
      hal::PsuGetTelemetry(&t);
      if (!writer.Write(t).ok()) break;
      if (i + 1 < max_samples) k_msleep(interval_ms);
    }
    writer.Finish(pw::OkStatus()).IgnoreError();
  }
};

class DmmServiceImpl final
    : public nearlybench::v1::pw_rpc::nanopb::DmmService::Service<DmmServiceImpl> {
 public:
  pw::Status ConfigureMode(const nearlybench_v1_DmmConfig& req,
                           nearlybench_v1_DmmReading& resp) {
    hal::DmmConfigure(req, &resp);
    return pw::OkStatus();
  }

  pw::Status Measure(const nearlybench_v1_Empty& /*req*/,
                     nearlybench_v1_DmmReading& resp) {
    hal::DmmMeasure(&resp);
    return pw::OkStatus();
  }
};

class BusPirateServiceImpl final
    : public nearlybench::v1::pw_rpc::nanopb::BusPirateService::Service<
          BusPirateServiceImpl> {
 public:
  pw::Status ExecuteCommand(const nearlybench_v1_BusPirateCommand& req,
                            nearlybench_v1_BusPirateResponse& resp) {
    resp = nearlybench_v1_BusPirateResponse_init_zero;
#if IS_ENABLED(CONFIG_NEARLYBENCH_ENABLE_BUS_PIRATE)
    resp.ok = bus_pirate::ExecuteLine(req.command, resp.output, sizeof(resp.output));
#else
    (void)req;
    resp.ok = false;
    std::strncpy(resp.output, "Bus Pirate CLI disabled on this build",
                 sizeof(resp.output) - 1);
#endif
    return pw::OkStatus();
  }

  pw::Status SetDioConfig(const nearlybench_v1_DioConfig& req,
                          nearlybench_v1_DioState& resp) {
    hal::DioSetConfig(req, &resp);
    return pw::OkStatus();
  }
};

class CalibrationServiceImpl final
    : public nearlybench::v1::pw_rpc::nanopb::CalibrationService::Service<
          CalibrationServiceImpl> {
 public:
  pw::Status RunSelfTest(const nearlybench_v1_Empty& /*req*/,
                         nearlybench_v1_SelfTestReport& resp) {
    hal::RunSelfTest(&resp);
    return pw::OkStatus();
  }

  pw::Status RunSelfCalibration(const nearlybench_v1_Empty& /*req*/,
                                nearlybench_v1_CalibrationData& resp) {
    hal::RunSelfCalibration(&resp);
    return pw::OkStatus();
  }

  pw::Status GetCalibration(const nearlybench_v1_Empty& /*req*/,
                            nearlybench_v1_CalibrationData& resp) {
    hal::GetCalibration(&resp);
    return pw::OkStatus();
  }
};

class SimBenchServiceImpl final
    : public nearlybench::sim::v1::pw_rpc::nanopb::SimBenchService::Service<
          SimBenchServiceImpl> {
 public:
  pw::Status ConfigureBench(const nearlybench_sim_v1_SimBenchConfig& req,
                            nearlybench_sim_v1_SimBenchState& resp) {
    if (!hal::SimConfigureBench(req, &resp)) {
      return pw::Status::Unimplemented();
    }
    return pw::OkStatus();
  }

  pw::Status InjectFault(const nearlybench_sim_v1_FaultInjection& req,
                         nearlybench_sim_v1_SimBenchState& resp) {
    if (!hal::SimInjectFault(req, &resp)) {
      return pw::Status::Unimplemented();
    }
    return pw::OkStatus();
  }

  pw::Status GetBenchState(const nearlybench_v1_Empty& /*req*/,
                           nearlybench_sim_v1_SimBenchState& resp) {
    if (!hal::SimGetState(&resp)) {
      return pw::Status::Unimplemented();
    }
    return pw::OkStatus();
  }
};

class DapServiceImpl final
    : public nearlybench::v1::pw_rpc::nanopb::DapService::Service<DapServiceImpl> {
 public:
  pw::Status Configure(const nearlybench_v1_DapConfig& req,
                       nearlybench_v1_DapTargetInfo& resp) {
    hal::DapConfigure(req, &resp);
    return pw::OkStatus();
  }

  pw::Status ProbeTarget(const nearlybench_v1_Empty& /*req*/,
                         nearlybench_v1_DapTargetInfo& resp) {
    hal::DapProbeTarget(&resp);
    return pw::OkStatus();
  }

  pw::Status ResetTarget(const nearlybench_v1_DapResetRequest& req,
                         nearlybench_v1_DapTargetInfo& resp) {
    hal::DapResetTarget(req, &resp);
    return pw::OkStatus();
  }

  pw::Status FlashChunk(const nearlybench_v1_DapFlashRequest& req,
                        nearlybench_v1_DapFlashResponse& resp) {
    hal::DapFlashChunk(req, &resp);
    return pw::OkStatus();
  }

  pw::Status GetStatus(const nearlybench_v1_Empty& /*req*/,
                       nearlybench_v1_DapTargetInfo& resp) {
    hal::DapGetStatus(&resp);
    return pw::OkStatus();
  }
};

class FirmwareServiceImpl final
    : public nearlybench::v1::pw_rpc::nanopb::FirmwareService::Service<
          FirmwareServiceImpl> {
 public:
  pw::Status GetFirmwareInfo(const nearlybench_v1_Empty& /*req*/,
                             nearlybench_v1_FirmwareInfo& resp) {
    hal::FwGetInfo(&resp);
    return pw::OkStatus();
  }

  pw::Status BeginUpdate(const nearlybench_v1_FirmwareBeginRequest& req,
                         nearlybench_v1_FirmwareOperationStatus& resp) {
    hal::FwBeginUpdate(req, &resp);
    return pw::OkStatus();
  }

  pw::Status WriteChunk(const nearlybench_v1_FirmwareChunkRequest& req,
                        nearlybench_v1_FirmwareOperationStatus& resp) {
    hal::FwWriteChunk(req, &resp);
    return pw::OkStatus();
  }

  pw::Status FinalizeAndReboot(const nearlybench_v1_FirmwareFinalizeRequest& req,
                               nearlybench_v1_FirmwareOperationStatus& resp) {
    hal::FwFinalizeAndReboot(req, &resp);
    return pw::OkStatus();
  }

  pw::Status ConfirmImage(const nearlybench_v1_Empty& /*req*/,
                          nearlybench_v1_FirmwareOperationStatus& resp) {
    hal::FwConfirmImage(&resp);
    return pw::OkStatus();
  }

  pw::Status EnterMassStorageMode(const nearlybench_v1_FirmwareMscRequest& req,
                                  nearlybench_v1_FirmwareOperationStatus& resp) {
    hal::FwEnterMassStorageMode(req, &resp);
    return pw::OkStatus();
  }
};

SystemServiceImpl g_system_service;
ScopeServiceImpl g_scope_service;
AwgServiceImpl g_awg_service;
PowerSupplyServiceImpl g_psu_service;
DmmServiceImpl g_dmm_service;
BusPirateServiceImpl g_bp_service;
CalibrationServiceImpl g_cal_service;
DapServiceImpl g_dap_service;
FirmwareServiceImpl g_fw_service;
SimBenchServiceImpl g_sim_service;

}  // namespace

void RegisterAllServices(pw::rpc::Server& server) {
  server.RegisterService(g_system_service, g_scope_service, g_awg_service,
                         g_psu_service, g_dmm_service, g_bp_service,
                         g_cal_service, g_dap_service, g_fw_service,
                         g_sim_service);
}

}  // namespace nearlybench::rpc
