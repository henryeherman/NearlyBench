// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Compact framed binary protocol shared between the Zephyr Virtual Bus Bridge
// (`firmware/app/src/hal/virt_bus.cpp`) and Rust `nearlybench-plantsim`.
//
// Frame format:
//   [0x4E, 0x42, op: u8, seq: u8, len_lo: u8, len_hi: u8, payload[len], crc8: u8]
// CRC-8 (poly 0x07, init 0x00) covers [op, seq, len_lo, len_hi, payload...].

use anyhow::{bail, Result};

pub const SYNC0: u8 = 0x4E; // 'N'
pub const SYNC1: u8 = 0x42; // 'B'

pub const OP_I2C_WRITE_READ: u8 = 0x01;
pub const OP_SPI_TRANSCEIVE: u8 = 0x02;
pub const OP_ADC_READ: u8 = 0x03;
pub const OP_DAC_WRITE: u8 = 0x04;
pub const OP_PING: u8 = 0x7F;

pub const STATUS_OK: u8 = 0;
pub const STATUS_EIO: u8 = 5;
pub const STATUS_EINVAL: u8 = 22;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BusFrame {
    pub op: u8,
    pub seq: u8,
    pub payload: Vec<u8>,
}

pub fn crc8_ccitt(bytes: &[u8]) -> u8 {
    let mut crc: u8 = 0x00;
    for &b in bytes {
        crc ^= b;
        for _ in 0..8 {
            if (crc & 0x80) != 0 {
                crc = (crc << 1) ^ 0x07;
            } else {
                crc <<= 1;
            }
        }
    }
    crc
}

pub fn encode_frame(op: u8, seq: u8, payload: &[u8]) -> Vec<u8> {
    let len = payload.len() as u16;
    let mut out = Vec::with_capacity(7 + payload.len());
    out.push(SYNC0);
    out.push(SYNC1);
    out.push(op);
    out.push(seq);
    out.push((len & 0xFF) as u8);
    out.push((len >> 8) as u8);
    out.extend_from_slice(payload);
    let crc = crc8_ccitt(&out[2..]);
    out.push(crc);
    out
}

/// Streaming byte decoder that resynchronizes on `0x4E 0x42` and verifies CRC-8.
#[derive(Default)]
pub struct FrameDecoder {
    buf: Vec<u8>,
}

impl FrameDecoder {
    pub fn push(&mut self, data: &[u8]) -> Vec<Result<BusFrame>> {
        self.buf.extend_from_slice(data);
        let mut frames = Vec::new();
        loop {
            let Some(pos) = self.buf.windows(2).position(|w| w == [SYNC0, SYNC1]) else {
                // Keep last byte if it might be SYNC0
                if self.buf.last() == Some(&SYNC0) {
                    self.buf.drain(..self.buf.len() - 1);
                } else {
                    self.buf.clear();
                }
                break;
            };
            if pos > 0 {
                self.buf.drain(..pos);
            }
            if self.buf.len() < 7 {
                break;
            }
            let len = u16::from_le_bytes([self.buf[4], self.buf[5]]) as usize;
            if len > 512 {
                // Corrupt header length: advance past sync byte and resync
                self.buf.drain(..1);
                continue;
            }
            let total = 7 + len;
            if self.buf.len() < total {
                break;
            }
            let expected_crc = crc8_ccitt(&self.buf[2..total - 1]);
            let actual_crc = self.buf[total - 1];
            let op = self.buf[2];
            let seq = self.buf[3];
            let payload = self.buf[6..total - 1].to_vec();
            self.buf.drain(..total);
            if expected_crc != actual_crc {
                frames.push(Err(anyhow::anyhow!(
                    "virt_bus CRC mismatch: expected {expected_crc:#04x}, got {actual_crc:#04x}"
                )));
            } else {
                frames.push(Ok(BusFrame { op, seq, payload }));
            }
        }
        frames
    }
}

pub fn decode_single(bytes: &[u8]) -> Result<BusFrame> {
    let mut dec = FrameDecoder::default();
    let mut res = dec.push(bytes);
    if res.len() != 1 {
        bail!("expected 1 frame, got {}", res.len());
    }
    res.remove(0)
}
