// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Register-accurate virtual IC models for NearlyBench's external hardware buses:
//   - VirtualHusb238  (I2C 0x08): USB-C PD sink controller (regs 0x00..0x09)
//   - VirtualIna219   (I2C 0x40/0x41/0x44): 16-bit high-side V/I/P monitor
//   - VirtualMcp4251  (SPI CS0): Dual 9-bit digital potentiometer (V+/V- setpoints)

use serde::{Deserialize, Serialize};

/// Emulated Hynetek HUSB238 USB-C PD Sink Controller (I2C address `0x08`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VirtualHusb238 {
    pub attached: bool,
    pub nack_i2c: bool,
    /// Simulated charger ceiling in watts: 5 (5V-only laptop), 15, 30, 45, or 65.
    pub charger_wattage_w: u32,
    pub regs: [u8; 16],
    pub selected_pdo_reg: u8,
    pub go_count: u32,
}

impl Default for VirtualHusb238 {
    fn default() -> Self {
        let mut dev = Self {
            attached: true,
            nack_i2c: false,
            charger_wattage_w: 45,
            regs: [0u8; 16],
            selected_pdo_reg: 0,
            go_count: 0,
        };
        dev.apply_charger_profile(45);
        dev
    }
}

impl VirtualHusb238 {
    pub const I2C_ADDR: u8 = 0x08;

    /// Configures advertised PDOs & initial negotiated contract for a simulated USB-C host/charger.
    pub fn apply_charger_profile(&mut self, watts: u32) {
        self.charger_wattage_w = watts;
        self.regs = [0u8; 16];
        // Status1: bit6 = attached
        self.regs[0x01] = if self.attached { 0x40 } else { 0x00 };

        if watts <= 10 {
            // Standard 5V-only student laptop/Chromebook port (no PD >= 12V)
            // 5V @ 1.5A (code 0x04 = 1500 mA)
            self.regs[0x02] = 0x80 | 0x04;
            // Status0: 5V (code 1 << 4) @ 1500 mA (0x04)
            self.regs[0x00] = (0x01 << 4) | 0x04;
        } else if watts < 30 {
            // 15W-27W USB-C PD charger (5V, 9V, 15V @ 1.0A..1.5A)
            self.regs[0x02] = 0x80 | 0x04; // 5V 1.5A
            self.regs[0x03] = 0x80 | 0x06; // 9V 2.0A
            self.regs[0x05] = 0x80 | 0x02; // 15V 1.0A = 15W
            self.regs[0x00] = (0x04 << 4) | 0x02;
        } else if watts < 45 {
            // 30W USB-C PD charger (5V, 15V @ 2.0A)
            self.regs[0x02] = 0x80 | 0x0A;
            self.regs[0x05] = 0x80 | 0x06; // 15V @ 2.0A = 30W
            self.regs[0x00] = (0x04 << 4) | 0x06;
        } else {
            // 45W-65W USB-C PD charger (5V, 15V @ 3A, 20V @ 2.25A-3.25A)
            let i20_code: u8 = if watts >= 65 { 0x0B } else { 0x07 }; // 3.25A vs 2.25A
            self.regs[0x02] = 0x80 | 0x0A; // 5V 3A
            self.regs[0x05] = 0x80 | 0x0A; // 15V 3A
            self.regs[0x07] = 0x80 | i20_code; // 20V
            self.regs[0x00] = (0x06 << 4) | i20_code;
        }
    }

    /// Negotiated voltage in mV currently reported in Status0 (`reg 0x00`).
    pub fn negotiated_mv(&self) -> u32 {
        match (self.regs[0x00] >> 4) & 0x0F {
            1 => 5000,
            2 => 9000,
            3 => 12000,
            4 => 15000,
            5 => 18000,
            6 => 20000,
            _ => 0,
        }
    }

    pub fn i2c_write_read(&mut self, write: &[u8], read_len: usize) -> Result<Vec<u8>, u8> {
        if self.nack_i2c {
            return Err(crate::protocol::STATUS_EIO);
        }
        if write.is_empty() {
            return Err(crate::protocol::STATUS_EINVAL);
        }
        let reg = write[0] as usize;
        if read_len == 0 && write.len() >= 2 {
            let val = write[1];
            if reg < self.regs.len() {
                self.regs[reg] = val;
            }
            if reg == 0x08 {
                self.selected_pdo_reg = val;
            } else if reg == 0x09 && val == 0x01 {
                self.go_count += 1;
                self.execute_pdo_select();
            }
            return Ok(Vec::new());
        }

        let mut out = vec![0u8; read_len];
        for (i, slot) in out.iter_mut().enumerate() {
            let idx = reg + i;
            *slot = if idx < self.regs.len() {
                self.regs[idx]
            } else {
                0
            };
        }
        Ok(out)
    }

    fn execute_pdo_select(&mut self) {
        // Map HUSB238 SRC_PDO_SEL (reg 0x08) to status0 (reg 0x00) if advertised
        let (pdo_reg, v_code) = match self.selected_pdo_reg {
            0xA0 => (0x07usize, 6u8), // 20V
            0x90 => (0x06, 5),        // 18V
            0x80 => (0x05, 4),        // 15V
            0x30 => (0x04, 3),        // 12V
            0x20 => (0x03, 2),        // 9V
            0x10 => (0x02, 1),        // 5V
            _ => return,
        };
        if (self.regs[pdo_reg] & 0x80) != 0 {
            let i_code = self.regs[pdo_reg] & 0x0F;
            self.regs[0x00] = (v_code << 4) | i_code;
        }
    }
}

/// Emulated TI INA219 High-Side Current/Voltage Monitor (I2C `0x40`, `0x41`, `0x44`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VirtualIna219 {
    pub addr: u8,
    pub r_shunt_ohms: f32,
    pub config_reg: u16,
    pub bus_voltage_v: f32,
    pub current_ma: f32,
    pub shunt_offset_uv: f32,
    pub nack_i2c: bool,
    pub read_count: u32,
}

impl VirtualIna219 {
    pub fn new(addr: u8, r_shunt_ohms: f32) -> Self {
        Self {
            addr,
            r_shunt_ohms,
            config_reg: 0x399F,
            bus_voltage_v: 0.0,
            current_ma: 0.0,
            shunt_offset_uv: 0.0,
            nack_i2c: false,
            read_count: 0,
        }
    }

    pub fn i2c_write_read(&mut self, write: &[u8], read_len: usize) -> Result<Vec<u8>, u8> {
        if self.nack_i2c {
            return Err(crate::protocol::STATUS_EIO);
        }
        if write.is_empty() {
            return Err(crate::protocol::STATUS_EINVAL);
        }
        let reg = write[0];
        if read_len == 0 && write.len() == 3 {
            if reg == 0x00 {
                self.config_reg = u16::from_be_bytes([write[1], write[2]]);
            }
            return Ok(Vec::new());
        }
        if read_len == 2 {
            self.read_count += 1;
            let raw: u16 = match reg {
                0x00 => self.config_reg,
                // Reg 0x01: Shunt Voltage (signed 16-bit, 10 uV/LSB)
                0x01 => {
                    let v_shunt_uv = (self.current_ma * 1e-3 * self.r_shunt_ohms) * 1e6
                        + self.shunt_offset_uv;
                    let counts = (v_shunt_uv / 10.0).round().clamp(-32768.0, 32767.0) as i16;
                    counts as u16
                }
                // Reg 0x02: Bus Voltage (bits [15:3], 4 mV/LSB)
                0x02 => {
                    let counts = (self.bus_voltage_v.abs() / 0.004)
                        .round()
                        .clamp(0.0, 8191.0) as u16;
                    counts << 3
                }
                _ => 0,
            };
            return Ok(raw.to_be_bytes().to_vec());
        }
        Err(crate::protocol::STATUS_EINVAL)
    }
}

/// Emulated Microchip MCP4251 Dual 9-bit SPI Digital Potentiometer (Wiper 0 = V+, Wiper 1 = V-).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct VirtualMcp4251 {
    pub wiper0: u16, // 0..=256
    pub wiper1: u16, // 0..=256
    pub spi_writes: u32,
}

impl VirtualMcp4251 {
    pub fn spi_transceive(&mut self, tx: &[u8]) -> Result<Vec<u8>, u8> {
        if tx.len() != 2 {
            return Err(crate::protocol::STATUS_EINVAL);
        }
        let addr = (tx[0] >> 4) & 0x0F;
        let cmd = (tx[0] >> 2) & 0x03;
        let val = (((tx[0] & 0x01) as u16) << 8) | (tx[1] as u16);
        if cmd == 0x00 {
            match addr {
                0x00 => self.wiper0 = val.min(256),
                0x01 => self.wiper1 = val.min(256),
                _ => {}
            }
            self.spi_writes += 1;
        }
        // MCP4251 returns command-error high bit (0xFF, 0xFF) on valid write
        Ok(vec![0xFF, 0xFF])
    }
}
