// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Async Pigweed pw_rpc + pw_hdlc client for NearlyBench supporting both
// TCP (QEMU UART1 / nb-sim mux) and direct High-Speed USB Bulk (`nusb`) on MCX N947 hardware.

use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use anyhow::{anyhow, bail, Result};
use nearlybench_proto::hdlc::{encode_ui_frame, HdlcDecoder, DEFAULT_RPC_ADDRESS};
use nearlybench_proto::pw_rpc_internal::{Packet, PacketType};
use nearlybench_proto::{pw_rpc_hash, sim_v1, v1};
use prost::Message;
use tokio::sync::Mutex;

use crate::transport::RpcTransport;

const DEFAULT_CHANNEL_ID: u32 = 1;

struct Connection {
    transport: RpcTransport,
    decoder: HdlcDecoder,
}

/// High-level async client communicating with NearlyBench firmware over Pigweed RPC.
pub struct NearlyBenchClient {
    conn: Mutex<Connection>,
    next_call_id: AtomicU32,
    timeout: Duration,
}

impl NearlyBenchClient {
    /// Connects to a NearlyBench Pigweed RPC target:
    ///   - `"usb"` or `"usb://SERIAL"` -> direct WebUSB Bulk (VID 0x1209, PID 0x4E42, IF0 EP 0x01/0x81)
    ///   - `"host:port"` (e.g. `"127.0.0.1:4441"`) -> QEMU UART1 / nb-sim TCP multiplexer
    pub async fn connect(target: &str) -> Result<Self> {
        let transport = RpcTransport::connect(target).await?;
        Ok(Self {
            conn: Mutex::new(Connection {
                transport,
                decoder: HdlcDecoder::new(),
            }),
            next_call_id: AtomicU32::new(1),
            timeout: Duration::from_secs(5),
        })
    }

    /// Backwards-compatible alias for [`Self::connect`] (accepts TCP `host:port` or `"usb"`).
    pub async fn connect_tcp(addr: &str) -> Result<Self> {
        Self::connect(addr).await
    }

    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Invokes a unary Pigweed RPC method.
    async fn call_unary<Req: Message, Resp: Message + Default>(
        &self,
        service: &str,
        method: &str,
        request: &Req,
    ) -> Result<Resp> {
        let service_id = pw_rpc_hash(service);
        let method_id = pw_rpc_hash(method);
        let call_id = self.next_call_id.fetch_add(1, Ordering::Relaxed);

        let pkt = Packet {
            r#type: PacketType::Request as i32,
            channel_id: DEFAULT_CHANNEL_ID,
            service_id,
            method_id,
            payload: request.encode_to_vec(),
            status: 0,
            call_id,
        };
        let frame = encode_ui_frame(DEFAULT_RPC_ADDRESS, &pkt.encode_to_vec());

        let mut conn = self.conn.lock().await;
        conn.transport.write_all(&frame).await?;

        let resp_pkt = tokio::time::timeout(self.timeout, async {
            loop {
                let chunk = conn.transport.read_chunk(4096).await?;
                if chunk.is_empty() {
                    continue;
                }
                for decoded in conn.decoder.process_bytes(&chunk) {
                    let hdlc = match decoded {
                        Ok(f) if f.address == DEFAULT_RPC_ADDRESS => f,
                        _ => continue,
                    };
                    let p = Packet::decode(hdlc.data.as_slice())?;
                    if p.service_id == service_id && p.method_id == method_id {
                        return Ok::<Packet, anyhow::Error>(p);
                    }
                }
            }
        })
        .await
        .map_err(|_| anyhow!("RPC timeout calling {service}.{method}"))??;

        if resp_pkt.r#type == PacketType::ServerError as i32 {
            bail!(
                "RPC server error on {service}.{method}: status={}",
                resp_pkt.status
            );
        }
        if resp_pkt.status != 0 {
            bail!(
                "RPC {service}.{method} returned non-OK status={}",
                resp_pkt.status
            );
        }
        Ok(Resp::decode(resp_pkt.payload.as_slice())?)
    }

    /// Invokes a server-streaming Pigweed RPC method and collects all streamed messages.
    async fn call_server_stream<Req: Message, Resp: Message + Default>(
        &self,
        service: &str,
        method: &str,
        request: &Req,
    ) -> Result<Vec<Resp>> {
        let service_id = pw_rpc_hash(service);
        let method_id = pw_rpc_hash(method);
        let call_id = self.next_call_id.fetch_add(1, Ordering::Relaxed);

        let pkt = Packet {
            r#type: PacketType::Request as i32,
            channel_id: DEFAULT_CHANNEL_ID,
            service_id,
            method_id,
            payload: request.encode_to_vec(),
            status: 0,
            call_id,
        };
        let frame = encode_ui_frame(DEFAULT_RPC_ADDRESS, &pkt.encode_to_vec());

        let mut conn = self.conn.lock().await;
        conn.transport.write_all(&frame).await?;

        let items = tokio::time::timeout(self.timeout, async {
            let mut out = Vec::new();
            loop {
                let chunk = conn.transport.read_chunk(4096).await?;
                if chunk.is_empty() {
                    continue;
                }
                for decoded in conn.decoder.process_bytes(&chunk) {
                    let hdlc = match decoded {
                        Ok(f) if f.address == DEFAULT_RPC_ADDRESS => f,
                        _ => continue,
                    };
                    let p = Packet::decode(hdlc.data.as_slice())?;
                    if p.service_id != service_id || p.method_id != method_id {
                        continue;
                    }
                    if p.r#type == PacketType::ServerStream as i32 {
                        out.push(Resp::decode(p.payload.as_slice())?);
                    } else if p.r#type == PacketType::Response as i32 {
                        if p.status != 0 {
                            bail!("stream {service}.{method} finished with status={}", p.status);
                        }
                        return Ok(out);
                    } else if p.r#type == PacketType::ServerError as i32 {
                        bail!("stream {service}.{method} server error status={}", p.status);
                    }
                }
            }
        })
        .await
        .map_err(|_| anyhow!("RPC stream timeout calling {service}.{method}"))??;

        Ok(items)
    }

    // ---- SystemService ----

    pub async fn get_device_info(&self) -> Result<v1::DeviceInfo> {
        self.call_unary("nearlybench.v1.SystemService", "GetDeviceInfo", &v1::Empty {})
            .await
    }

    pub async fn ping(&self, sequence: u32) -> Result<v1::PingResponse> {
        self.call_unary(
            "nearlybench.v1.SystemService",
            "Ping",
            &v1::PingRequest { sequence },
        )
        .await
    }

    // ---- ScopeService ----

    pub async fn scope_configure(&self, cfg: &v1::ScopeConfig) -> Result<v1::ScopeStatus> {
        self.call_unary("nearlybench.v1.ScopeService", "Configure", cfg)
            .await
    }

    pub async fn scope_capture(&self, req: &v1::CaptureRequest) -> Result<v1::ScopeFrame> {
        self.call_unary("nearlybench.v1.ScopeService", "CaptureFrame", req)
            .await
    }

    pub async fn scope_stream(&self, req: &v1::StreamRequest) -> Result<Vec<v1::ScopeFrame>> {
        self.call_server_stream("nearlybench.v1.ScopeService", "StreamSamples", req)
            .await
    }

    // ---- AwgService ----

    pub async fn awg_set_channel(&self, cfg: &v1::AwgChannelConfig) -> Result<v1::AwgStatus> {
        self.call_unary("nearlybench.v1.AwgService", "SetChannel", cfg)
            .await
    }

    pub async fn awg_upload_arbitrary(&self, buf: &v1::ArbitraryBuffer) -> Result<v1::AwgStatus> {
        self.call_unary("nearlybench.v1.AwgService", "UploadArbitrary", buf)
            .await
    }

    pub async fn awg_get_state(&self) -> Result<v1::AwgState> {
        self.call_unary("nearlybench.v1.AwgService", "GetState", &v1::Empty {})
            .await
    }

    // ---- PowerSupplyService ----

    pub async fn psu_set_rails(&self, sp: &v1::RailSetpoints) -> Result<v1::PowerTelemetry> {
        self.call_unary("nearlybench.v1.PowerSupplyService", "SetRails", sp)
            .await
    }

    pub async fn psu_get_telemetry(&self) -> Result<v1::PowerTelemetry> {
        self.call_unary(
            "nearlybench.v1.PowerSupplyService",
            "GetTelemetry",
            &v1::Empty {},
        )
        .await
    }

    pub async fn psu_stream_telemetry(
        &self,
        req: &v1::TelemetryStreamRequest,
    ) -> Result<Vec<v1::PowerTelemetry>> {
        self.call_server_stream("nearlybench.v1.PowerSupplyService", "StreamTelemetry", req)
            .await
    }

    // ---- DmmService ----

    pub async fn dmm_configure(&self, cfg: &v1::DmmConfig) -> Result<v1::DmmReading> {
        self.call_unary("nearlybench.v1.DmmService", "ConfigureMode", cfg)
            .await
    }

    pub async fn dmm_measure(&self) -> Result<v1::DmmReading> {
        self.call_unary("nearlybench.v1.DmmService", "Measure", &v1::Empty {})
            .await
    }

    // ---- BusPirateService ----

    pub async fn bus_pirate_exec(&self, command: &str) -> Result<v1::BusPirateResponse> {
        self.call_unary(
            "nearlybench.v1.BusPirateService",
            "ExecuteCommand",
            &v1::BusPirateCommand {
                command: command.to_string(),
            },
        )
        .await
    }

    pub async fn dio_set_config(&self, cfg: &v1::DioConfig) -> Result<v1::DioState> {
        self.call_unary("nearlybench.v1.BusPirateService", "SetDioConfig", cfg)
            .await
    }

    // ---- CalibrationService ----

    pub async fn run_self_test(&self) -> Result<v1::SelfTestReport> {
        self.call_unary(
            "nearlybench.v1.CalibrationService",
            "RunSelfTest",
            &v1::Empty {},
        )
        .await
    }

    pub async fn run_self_calibration(&self) -> Result<v1::CalibrationData> {
        self.call_unary(
            "nearlybench.v1.CalibrationService",
            "RunSelfCalibration",
            &v1::Empty {},
        )
        .await
    }

    pub async fn get_calibration(&self) -> Result<v1::CalibrationData> {
        self.call_unary(
            "nearlybench.v1.CalibrationService",
            "GetCalibration",
            &v1::Empty {},
        )
        .await
    }

    // ---- DapService (CMSIS-DAP v2 Target Programmer / Debugger) ----

    pub async fn dap_configure(&self, cfg: &v1::DapConfig) -> Result<v1::DapTargetInfo> {
        self.call_unary("nearlybench.v1.DapService", "Configure", cfg)
            .await
    }

    pub async fn dap_probe_target(&self) -> Result<v1::DapTargetInfo> {
        self.call_unary("nearlybench.v1.DapService", "ProbeTarget", &v1::Empty {})
            .await
    }

    pub async fn dap_reset_target(&self, req: &v1::DapResetRequest) -> Result<v1::DapTargetInfo> {
        self.call_unary("nearlybench.v1.DapService", "ResetTarget", req)
            .await
    }

    pub async fn dap_flash_chunk(&self, req: &v1::DapFlashRequest) -> Result<v1::DapFlashResponse> {
        self.call_unary("nearlybench.v1.DapService", "FlashChunk", req)
            .await
    }

    pub async fn dap_get_status(&self) -> Result<v1::DapTargetInfo> {
        self.call_unary("nearlybench.v1.DapService", "GetStatus", &v1::Empty {})
            .await
    }

    // ---- FirmwareService (MCUboot A/B OTA over pw_rpc + QSPI USB MSC Mode) ----

    pub async fn fw_get_info(&self) -> Result<v1::FirmwareInfo> {
        self.call_unary(
            "nearlybench.v1.FirmwareService",
            "GetFirmwareInfo",
            &v1::Empty {},
        )
        .await
    }

    pub async fn fw_begin_update(
        &self,
        req: &v1::FirmwareBeginRequest,
    ) -> Result<v1::FirmwareOperationStatus> {
        self.call_unary("nearlybench.v1.FirmwareService", "BeginUpdate", req)
            .await
    }

    pub async fn fw_write_chunk(
        &self,
        req: &v1::FirmwareChunkRequest,
    ) -> Result<v1::FirmwareOperationStatus> {
        self.call_unary("nearlybench.v1.FirmwareService", "WriteChunk", req)
            .await
    }

    pub async fn fw_finalize_and_reboot(
        &self,
        req: &v1::FirmwareFinalizeRequest,
    ) -> Result<v1::FirmwareOperationStatus> {
        self.call_unary("nearlybench.v1.FirmwareService", "FinalizeAndReboot", req)
            .await
    }

    pub async fn fw_confirm_image(&self) -> Result<v1::FirmwareOperationStatus> {
        self.call_unary(
            "nearlybench.v1.FirmwareService",
            "ConfirmImage",
            &v1::Empty {},
        )
        .await
    }

    pub async fn fw_enter_msc(
        &self,
        req: &v1::FirmwareMscRequest,
    ) -> Result<v1::FirmwareOperationStatus> {
        self.call_unary(
            "nearlybench.v1.FirmwareService",
            "EnterMassStorageMode",
            req,
        )
        .await
    }

    /// Streams a complete firmware image in 256-byte `pw_rpc` chunks with IEEE CRC-32 check.
    pub async fn fw_stream_image(
        &self,
        image: &[u8],
        target_version: &str,
        target: v1::FirmwareStagingTarget,
        reboot_immediately: bool,
        test_upgrade: bool,
    ) -> Result<v1::FirmwareOperationStatus> {
        let crc = crc32_ieee(image);
        let begin = self
            .fw_begin_update(&v1::FirmwareBeginRequest {
                total_bytes: image.len() as u32,
                expected_crc32: crc,
                target_version: target_version.to_string(),
                target: target as i32,
            })
            .await?;
        if !begin.ok {
            bail!("FirmwareService.BeginUpdate rejected: {}", begin.message);
        }
        for (idx, chunk) in image.chunks(256).enumerate() {
            let st = self
                .fw_write_chunk(&v1::FirmwareChunkRequest {
                    offset: (idx * 256) as u32,
                    data: chunk.to_vec(),
                })
                .await?;
            if !st.ok {
                bail!(
                    "FirmwareService.WriteChunk failed at offset {}: {}",
                    idx * 256,
                    st.message
                );
            }
        }
        self.fw_finalize_and_reboot(&v1::FirmwareFinalizeRequest {
            reboot_immediately,
            test_upgrade,
        })
        .await
    }

    // ---- SimBenchService (QEMU / native_sim only) ----

    pub async fn sim_configure_bench(
        &self,
        cfg: &sim_v1::SimBenchConfig,
    ) -> Result<sim_v1::SimBenchState> {
        self.call_unary("nearlybench.sim.v1.SimBenchService", "ConfigureBench", cfg)
            .await
    }

    pub async fn sim_inject_fault(
        &self,
        faults: &sim_v1::FaultInjection,
    ) -> Result<sim_v1::SimBenchState> {
        self.call_unary("nearlybench.sim.v1.SimBenchService", "InjectFault", faults)
            .await
    }

    pub async fn sim_get_state(&self) -> Result<sim_v1::SimBenchState> {
        self.call_unary(
            "nearlybench.sim.v1.SimBenchService",
            "GetBenchState",
            &v1::Empty {},
        )
        .await
    }
}

fn crc32_ieee(data: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}
