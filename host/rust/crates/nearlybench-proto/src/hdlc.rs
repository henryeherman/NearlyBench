// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Wire-compatible Pigweed pw_hdlc UI frame encoder & streaming decoder.

use thiserror::Error;

/// Pigweed default RPC HDLC address (`pw::hdlc::kDefaultRpcAddress == 82 == 'R'`).
pub const DEFAULT_RPC_ADDRESS: u64 = 82;

const FLAG: u8 = 0x7E;
const ESCAPE: u8 = 0x7D;
const ESCAPE_XOR: u8 = 0x20;
const UI_CONTROL: u8 = 0x03;

#[derive(Debug, Error)]
pub enum HdlcError {
    #[error("frame too short")]
    TooShort,
    #[error("CRC-32 mismatch (expected {expected:#010x}, got {actual:#010x})")]
    BadCrc { expected: u32, actual: u32 },
    #[error("malformed varint HDLC address")]
    BadAddress,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HdlcFrame {
    pub address: u64,
    pub control: u8,
    pub data: Vec<u8>,
}

fn push_escaped(out: &mut Vec<u8>, byte: u8) {
    if byte == FLAG || byte == ESCAPE {
        out.push(ESCAPE);
        out.push(byte ^ ESCAPE_XOR);
    } else {
        out.push(byte);
    }
}

/// Encodes an HDLC address using Pigweed's 7-bit extended address format
/// (7 bits per byte, LSB=0 for continuation, LSB=1 for final byte).
fn encode_address(mut addr: u64, out: &mut Vec<u8>) {
    loop {
        let low7 = (addr & 0x7F) as u8;
        addr >>= 7;
        if addr == 0 {
            out.push((low7 << 1) | 0x01);
            break;
        } else {
            out.push(low7 << 1);
        }
    }
}

fn decode_address(raw: &[u8]) -> Result<(u64, usize), HdlcError> {
    let mut addr: u64 = 0;
    let mut shift: u32 = 0;
    for (idx, &b) in raw.iter().enumerate() {
        if shift >= 64 {
            return Err(HdlcError::BadAddress);
        }
        addr |= ((b >> 1) as u64) << shift;
        if (b & 0x01) != 0 {
            return Ok((addr, idx + 1));
        }
        shift += 7;
    }
    Err(HdlcError::BadAddress)
}

/// Encodes a Pigweed HDLC UI frame (`FLAG | addr | 0x03 | payload | crc32_le | FLAG`).
pub fn encode_ui_frame(address: u64, payload: &[u8]) -> Vec<u8> {
    let mut unescaped = Vec::with_capacity(payload.len() + 10);
    encode_address(address, &mut unescaped);
    unescaped.push(UI_CONTROL);
    unescaped.extend_from_slice(payload);

    let crc = crc32fast::hash(&unescaped);
    unescaped.extend_from_slice(&crc.to_le_bytes());

    let mut framed = Vec::with_capacity(unescaped.len() + 8);
    framed.push(FLAG);
    for b in unescaped {
        push_escaped(&mut framed, b);
    }
    framed.push(FLAG);
    framed
}

/// Streaming byte-by-byte HDLC decoder.
#[derive(Default)]
pub struct HdlcDecoder {
    buf: Vec<u8>,
    escaped: bool,
    in_frame: bool,
}

impl HdlcDecoder {
    pub fn new() -> Self {
        Self::default()
    }

    /// Feeds bytes and returns any complete valid HDLC frames decoded.
    pub fn process_bytes(&mut self, bytes: &[u8]) -> Vec<Result<HdlcFrame, HdlcError>> {
        let mut frames = Vec::new();
        for &b in bytes {
            if b == FLAG {
                if self.in_frame && !self.buf.is_empty() {
                    frames.push(self.finish_frame());
                }
                self.buf.clear();
                self.escaped = false;
                self.in_frame = true;
                continue;
            }
            if !self.in_frame {
                continue;
            }
            if self.escaped {
                self.buf.push(b ^ ESCAPE_XOR);
                self.escaped = false;
            } else if b == ESCAPE {
                self.escaped = true;
            } else {
                self.buf.push(b);
            }
        }
        frames
    }

    fn finish_frame(&self) -> Result<HdlcFrame, HdlcError> {
        // Minimum: 1B addr + 1B control + 4B CRC = 6 bytes
        if self.buf.len() < 6 {
            return Err(HdlcError::TooShort);
        }
        let body_len = self.buf.len() - 4;
        let expected = u32::from_le_bytes(self.buf[body_len..].try_into().unwrap());
        let actual = crc32fast::hash(&self.buf[..body_len]);
        if expected != actual {
            return Err(HdlcError::BadCrc { expected, actual });
        }
        let (address, addr_len) = decode_address(&self.buf[..body_len])?;
        if addr_len >= body_len {
            return Err(HdlcError::TooShort);
        }
        let control = self.buf[addr_len];
        let data = self.buf[addr_len + 1..body_len].to_vec();
        Ok(HdlcFrame {
            address,
            control,
            data,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex_to_bytes(s: &str) -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn roundtrip_with_escapes() {
        let payload = vec![0x01, 0x7E, 0x7D, 0x00, 0xFF, 0x7E];
        let encoded = encode_ui_frame(DEFAULT_RPC_ADDRESS, &payload);
        let mut dec = HdlcDecoder::new();
        let results = dec.process_bytes(&encoded);
        assert_eq!(results.len(), 1);
        let frame = results[0].as_ref().unwrap();
        assert_eq!(frame.address, DEFAULT_RPC_ADDRESS);
        assert_eq!(frame.control, UI_CONTROL);
        assert_eq!(frame.data, payload);
    }

    #[test]
    fn handles_byte_by_byte_streaming_garbage_prefix_and_back_to_back_flags() {
        let p1 = vec![0xDE, 0xAD, 0x7E, 0x7D, 0xBE, 0xEF];
        let p2 = vec![0x00, 0x11, 0x22, 0x33];
        let mut wire = vec![0x55, 0xAA, 0x12, 0x7E, 0x7E];
        wire.extend(encode_ui_frame(DEFAULT_RPC_ADDRESS, &p1));
        wire.push(0x7E);
        wire.extend(encode_ui_frame(16385, &p2)); // multi-byte extended address

        let mut dec = HdlcDecoder::new();
        let mut decoded = Vec::new();
        for &b in &wire {
            decoded.extend(dec.process_bytes(&[b]));
        }
        assert_eq!(decoded.len(), 2);
        let f1 = decoded[0].as_ref().unwrap();
        let f2 = decoded[1].as_ref().unwrap();
        assert_eq!(f1.address, DEFAULT_RPC_ADDRESS);
        assert_eq!(f1.data, p1);
        assert_eq!(f2.address, 16385);
        assert_eq!(f2.data, p2);
    }

    #[test]
    fn rejects_bad_crc_and_short_frames() {
        let mut encoded = encode_ui_frame(DEFAULT_RPC_ADDRESS, &[1, 2, 3, 4]);
        let len = encoded.len();
        encoded[len - 3] ^= 0xFF;

        let mut dec = HdlcDecoder::new();
        let res = dec.process_bytes(&encoded);
        assert_eq!(res.len(), 1);
        assert!(matches!(res[0], Err(HdlcError::BadCrc { .. })));

        // Too-short frame between flags
        let short = dec.process_bytes(&[FLAG, 0x01, 0x02, FLAG]);
        assert_eq!(short.len(), 1);
        assert!(matches!(short[0], Err(HdlcError::TooShort)));
    }

    #[test]
    fn matches_cross_language_golden_wire_vectors() {
        let payload = hex_to_bytes("017e7d00ff7e");
        let encoded = encode_ui_frame(DEFAULT_RPC_ADDRESS, &payload);
        let expected_hex = "7ea503017d5e7d5d00ff7d5e1f7815867e";
        assert_eq!(
            encoded,
            hex_to_bytes(expected_hex),
            "Rust HDLC frame must match tests/fixtures/pw_wire_vectors.json byte-for-byte"
        );
        let mut dec = HdlcDecoder::new();
        let f = dec.process_bytes(&encoded).pop().unwrap().unwrap();
        assert_eq!(f.data, payload);
    }
}
