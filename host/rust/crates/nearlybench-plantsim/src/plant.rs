// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Closed-loop Rust Virtual Hardware Plant & Bus Bridge Server.
// Couples virtual I2C/SPI/ADC/DAC devices together so real Zephyr firmware
// drivers (Husb238Pd, Ina219Monitor, Mcp4251Digipot, LPADC0, DAC0/1) execute
// unmodified inside QEMU against deterministic, fault-injectable Rust hardware.

use std::sync::Arc;

use anyhow::Result;
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::Mutex;
use tracing::{debug, info, warn};

use crate::devices::{VirtualHusb238, VirtualIna219, VirtualMcp4251};
use crate::protocol::{
    encode_frame, BusFrame, FrameDecoder, OP_ADC_READ, OP_DAC_WRITE, OP_I2C_WRITE_READ, OP_PING,
    OP_SPI_TRANSCEIVE, STATUS_EINVAL, STATUS_EIO, STATUS_OK,
};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PlantFaults {
    pub short_vplus: bool,
    pub short_vminus: bool,
    pub short_vpwr: bool,
    pub husb238_nack: bool,
    pub ina_vplus_nack: bool,
    pub dmm_overvoltage: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlantSnapshot {
    pub charger_wattage_w: u32,
    pub negotiated_mv: u32,
    pub rail_24v_iso_live: bool,
    pub mcp_wiper0: u16,
    pub mcp_wiper1: u16,
    pub vplus_bus_v: f32,
    pub vplus_current_ma: f32,
    pub vminus_bus_v: f32,
    pub vminus_current_ma: f32,
    pub vpwr_bus_v: f32,
    pub vpwr_current_ma: f32,
    pub dac_codes: [u16; 2],
    pub dmm_external_v: f32,
    pub faults: PlantFaults,
    pub i2c_txns: u64,
    pub spi_txns: u64,
    pub adc_reads: u64,
    pub dac_writes: u64,
}

#[derive(Debug)]
pub struct VirtualHardwarePlant {
    pub husb238: VirtualHusb238,
    pub ina_vplus: VirtualIna219,
    pub ina_vminus: VirtualIna219,
    pub ina_vpwr: VirtualIna219,
    pub mcp4251: VirtualMcp4251,
    pub load_vplus_ohms: f32,
    pub load_vminus_ohms: f32,
    pub load_vpwr_ohms: f32,
    pub vpwr_setpoint_v: f32,
    pub dac_codes: [u16; 2],
    pub dmm_external_v: f32,
    pub faults: PlantFaults,
    pub i2c_txns: u64,
    pub spi_txns: u64,
    pub adc_reads: u64,
    pub dac_writes: u64,
}

impl Default for VirtualHardwarePlant {
    fn default() -> Self {
        let mut p = Self {
            husb238: VirtualHusb238::default(),
            ina_vplus: VirtualIna219::new(0x40, 0.100),
            ina_vminus: VirtualIna219::new(0x41, 0.100),
            ina_vpwr: VirtualIna219::new(0x44, 0.020),
            mcp4251: VirtualMcp4251::default(),
            load_vplus_ohms: 50.0,
            load_vminus_ohms: 50.0,
            load_vpwr_ohms: 20.0,
            vpwr_setpoint_v: 0.0,
            dac_codes: [2048, 2048],
            dmm_external_v: 2.500,
            faults: PlantFaults::default(),
            i2c_txns: 0,
            spi_txns: 0,
            adc_reads: 0,
            dac_writes: 0,
        };
        p.recompute_physics();
        p
    }
}

impl VirtualHardwarePlant {
    pub fn set_charger_wattage(&mut self, watts: u32) {
        self.husb238.apply_charger_profile(watts);
        self.recompute_physics();
    }

    pub fn set_faults(&mut self, faults: PlantFaults) {
        self.husb238.nack_i2c = faults.husb238_nack;
        self.ina_vplus.nack_i2c = faults.ina_vplus_nack;
        self.faults = faults;
        self.recompute_physics();
    }

    /// Recomputes closed-loop analog rail voltages & currents from digipot wipers,
    /// USB-C PD 24V_ISO brick state, load resistances, and injected faults.
    pub fn recompute_physics(&mut self) {
        let rail_24v_live = self.husb238.negotiated_mv() >= 9000;

        // V+ rail driven by MCP4251 Wiper 0 (0..256 -> 0..10.0V) when +24V_ISO brick is live
        let vplus_target = if rail_24v_live {
            (self.mcp4251.wiper0 as f32 / 256.0) * 10.0
        } else {
            0.0
        };
        if self.faults.short_vplus && vplus_target > 0.05 {
            // Hard short pulls rail down while drawing >300 mA so firmware INA219 detects OC fault
            self.ina_vplus.bus_voltage_v = 0.40;
            self.ina_vplus.current_ma = 340.0;
        } else {
            self.ina_vplus.bus_voltage_v = vplus_target;
            self.ina_vplus.current_ma = if vplus_target > 0.01 {
                (vplus_target / self.load_vplus_ohms.max(0.5)) * 1000.0
            } else {
                0.0
            };
        }

        // V- rail driven by MCP4251 Wiper 1 (0..256 -> 0..10.0V magnitude, negative shunt current)
        let vminus_mag = if rail_24v_live {
            (self.mcp4251.wiper1 as f32 / 256.0) * 10.0
        } else {
            0.0
        };
        if self.faults.short_vminus && vminus_mag > 0.05 {
            self.ina_vminus.bus_voltage_v = 0.40;
            self.ina_vminus.current_ma = -340.0;
        } else {
            self.ina_vminus.bus_voltage_v = vminus_mag;
            self.ina_vminus.current_ma = if vminus_mag > 0.01 {
                -(vminus_mag / self.load_vminus_ohms.max(0.5)) * 1000.0
            } else {
                0.0
            };
        }

        // V_PWR rail (only live when +24V_ISO brick is live)
        let vpwr_v = if rail_24v_live {
            self.vpwr_setpoint_v
        } else {
            0.0
        };
        if self.faults.short_vpwr && vpwr_v > 0.1 {
            self.ina_vpwr.bus_voltage_v = 0.50;
            self.ina_vpwr.current_ma = 2800.0;
        } else {
            self.ina_vpwr.bus_voltage_v = vpwr_v;
            self.ina_vpwr.current_ma = if vpwr_v > 0.05 {
                (vpwr_v / self.load_vpwr_ohms.max(0.5)) * 1000.0
            } else {
                0.0
            };
        }
    }

    pub fn snapshot(&self) -> PlantSnapshot {
        PlantSnapshot {
            charger_wattage_w: self.husb238.charger_wattage_w,
            negotiated_mv: self.husb238.negotiated_mv(),
            rail_24v_iso_live: self.husb238.negotiated_mv() >= 9000,
            mcp_wiper0: self.mcp4251.wiper0,
            mcp_wiper1: self.mcp4251.wiper1,
            vplus_bus_v: self.ina_vplus.bus_voltage_v,
            vplus_current_ma: self.ina_vplus.current_ma,
            vminus_bus_v: self.ina_vminus.bus_voltage_v,
            vminus_current_ma: self.ina_vminus.current_ma,
            vpwr_bus_v: self.ina_vpwr.bus_voltage_v,
            vpwr_current_ma: self.ina_vpwr.current_ma,
            dac_codes: self.dac_codes,
            dmm_external_v: self.dmm_external_v,
            faults: self.faults.clone(),
            i2c_txns: self.i2c_txns,
            spi_txns: self.spi_txns,
            adc_reads: self.adc_reads,
            dac_writes: self.dac_writes,
        }
    }

    /// Processes one virtual bus request from the Zephyr firmware and returns the response frame bytes.
    pub fn handle_frame(&mut self, req: &BusFrame) -> Vec<u8> {
        match req.op {
            OP_PING => encode_frame(OP_PING, req.seq, &[STATUS_OK]),

            OP_I2C_WRITE_READ => {
                self.i2c_txns += 1;
                if req.payload.len() < 3 {
                    return encode_frame(OP_I2C_WRITE_READ, req.seq, &[STATUS_EINVAL, 0]);
                }
                let addr = req.payload[0];
                let wlen = req.payload[1] as usize;
                let rlen = req.payload[2] as usize;
                if req.payload.len() < 3 + wlen {
                    return encode_frame(OP_I2C_WRITE_READ, req.seq, &[STATUS_EINVAL, 0]);
                }
                let write_data = &req.payload[3..3 + wlen];
                self.recompute_physics();
                let res = match addr {
                    VirtualHusb238::I2C_ADDR => self.husb238.i2c_write_read(write_data, rlen),
                    0x40 => self.ina_vplus.i2c_write_read(write_data, rlen),
                    0x41 => self.ina_vminus.i2c_write_read(write_data, rlen),
                    0x44 => self.ina_vpwr.i2c_write_read(write_data, rlen),
                    _ => Err(STATUS_EIO),
                };
                self.recompute_physics();
                match res {
                    Ok(read_bytes) => {
                        let mut resp = Vec::with_capacity(2 + read_bytes.len());
                        resp.push(STATUS_OK);
                        resp.push(read_bytes.len() as u8);
                        resp.extend_from_slice(&read_bytes);
                        encode_frame(OP_I2C_WRITE_READ, req.seq, &resp)
                    }
                    Err(code) => encode_frame(OP_I2C_WRITE_READ, req.seq, &[code, 0]),
                }
            }

            OP_SPI_TRANSCEIVE => {
                self.spi_txns += 1;
                if req.payload.len() < 2 {
                    return encode_frame(OP_SPI_TRANSCEIVE, req.seq, &[STATUS_EINVAL, 0]);
                }
                let _cs = req.payload[0];
                let len = req.payload[1] as usize;
                if req.payload.len() < 2 + len {
                    return encode_frame(OP_SPI_TRANSCEIVE, req.seq, &[STATUS_EINVAL, 0]);
                }
                let tx = &req.payload[2..2 + len];
                match self.mcp4251.spi_transceive(tx) {
                    Ok(rx) => {
                        self.recompute_physics();
                        let mut resp = Vec::with_capacity(2 + rx.len());
                        resp.push(STATUS_OK);
                        resp.push(rx.len() as u8);
                        resp.extend_from_slice(&rx);
                        encode_frame(OP_SPI_TRANSCEIVE, req.seq, &resp)
                    }
                    Err(code) => encode_frame(OP_SPI_TRANSCEIVE, req.seq, &[code, 0]),
                }
            }

            OP_ADC_READ => {
                self.adc_reads += 1;
                let _ch = req.payload.first().copied().unwrap_or(0);
                let v = if self.faults.dmm_overvoltage {
                    3.300
                } else {
                    self.dmm_external_v.clamp(0.0, 3.300)
                };
                let raw = ((v / 3.300) * 4095.0).round().clamp(0.0, 4095.0) as u16;
                let b = raw.to_le_bytes();
                encode_frame(OP_ADC_READ, req.seq, &[STATUS_OK, b[0], b[1]])
            }

            OP_DAC_WRITE => {
                self.dac_writes += 1;
                if req.payload.len() < 3 {
                    return encode_frame(OP_DAC_WRITE, req.seq, &[STATUS_EINVAL]);
                }
                let ch = req.payload[0] as usize;
                let val = u16::from_le_bytes([req.payload[1], req.payload[2]]);
                if ch < 2 {
                    self.dac_codes[ch] = val.min(4095);
                    encode_frame(OP_DAC_WRITE, req.seq, &[STATUS_OK])
                } else {
                    encode_frame(OP_DAC_WRITE, req.seq, &[STATUS_EINVAL])
                }
            }

            _ => encode_frame(req.op, req.seq, &[STATUS_EINVAL]),
        }
    }
}

/// Runs the async Virtual Bus Bridge loop connected to QEMU's dedicated UART socket.
pub async fn serve_qemu_virtbus(
    mut stream: TcpStream,
    plant: Arc<Mutex<VirtualHardwarePlant>>,
) -> Result<()> {
    let _ = stream.set_nodelay(true);
    info!("Rust VirtualHardwarePlant bus bridge attached to QEMU");
    let mut decoder = FrameDecoder::default();
    let mut buf = [0u8; 1024];

    loop {
        let n = stream.read(&mut buf).await?;
        if n == 0 {
            debug!("QEMU virtbus socket closed");
            return Ok(());
        }
        for item in decoder.push(&buf[..n]) {
            match item {
                Ok(frame) => {
                    let resp = {
                        let mut guard = plant.lock().await;
                        guard.handle_frame(&frame)
                    };
                    stream.write_all(&resp).await?;
                    stream.flush().await?;
                }
                Err(e) => {
                    warn!("virtbus frame decode error: {e}");
                }
            }
        }
    }
}
