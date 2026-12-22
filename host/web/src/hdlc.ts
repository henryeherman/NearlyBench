// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Wire-identical Pigweed pw_hdlc + pw_rpc hashing & minimal packet codec
// for Direct WebUSB (VID 0x1209, PID 0x4E42, Interface 0, EP 0x01/0x81).

export const FLAG = 0x7e;
export const ESCAPE = 0x7d;
export const ESCAPE_XOR = 0x20;
export const DEFAULT_RPC_ADDRESS = 82; // 'R' (pw::hdlc::kDefaultRpcAddress)
export const UI_CONTROL = 0x03;

const CRC32_TABLE = (() => {
  const table = new Uint32Array(256);
  for (let i = 0; i < 256; i++) {
    let c = i;
    for (let j = 0; j < 8; j++) {
      c = (c & 1) !== 0 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    }
    table[i] = c >>> 0;
  }
  return table;
})();

export function crc32Ieee(data: Uint8Array): number {
  let crc = 0xffffffff;
  for (let i = 0; i < data.length; i++) {
    crc = CRC32_TABLE[(crc ^ data[i]) & 0xff] ^ (crc >>> 8);
  }
  return (~crc) >>> 0;
}

/**
 * Exact Pigweed pw_rpc Hash(name) — matches C++ `pw::rpc::internal::Hash`
 * and Rust `nearlybench_proto::pw_rpc_hash`.
 */
export function pwRpcHash(name: string): number {
  const bytes = new TextEncoder().encode(name);
  let hash = bytes.length >>> 0;
  let coeff = 65599 >>> 0;
  for (let i = 0; i < bytes.length; i++) {
    hash = (hash + Math.imul(coeff, bytes[i])) >>> 0;
    coeff = Math.imul(coeff, 65599) >>> 0;
  }
  return hash >>> 0;
}

function encodeAddress(address: number): number[] {
  const out: number[] = [];
  let addr = address >>> 0;
  while (true) {
    const low7 = (addr & 0x7f) << 1;
    addr >>>= 7;
    if (addr === 0) {
      out.push(low7 | 1);
      break;
    }
    out.push(low7);
  }
  return out;
}

function decodeAddress(raw: Uint8Array): { address: number; consumed: number } | null {
  let address = 0;
  let shift = 0;
  for (let i = 0; i < raw.length; i++) {
    const b = raw[i];
    address |= (b >>> 1) << shift;
    if ((b & 1) !== 0) {
      return { address: address >>> 0, consumed: i + 1 };
    }
    shift += 7;
    if (shift >= 32) return null;
  }
  return null;
}

function pushEscaped(out: number[], b: number): void {
  if (b === FLAG || b === ESCAPE) {
    out.push(ESCAPE, b ^ ESCAPE_XOR);
  } else {
    out.push(b);
  }
}

export function encodeHdlcUiFrame(address: number, payload: Uint8Array): Uint8Array {
  const addrBytes = encodeAddress(address);
  const raw = new Uint8Array(addrBytes.length + 1 + payload.length);
  raw.set(addrBytes, 0);
  raw[addrBytes.length] = UI_CONTROL;
  raw.set(payload, addrBytes.length + 1);

  const crc = crc32Ieee(raw);
  const out: number[] = [FLAG];
  for (let i = 0; i < raw.length; i++) {
    pushEscaped(out, raw[i]);
  }
  pushEscaped(out, crc & 0xff);
  pushEscaped(out, (crc >>> 8) & 0xff);
  pushEscaped(out, (crc >>> 16) & 0xff);
  pushEscaped(out, (crc >>> 24) & 0xff);
  out.push(FLAG);
  return new Uint8Array(out);
}

export interface HdlcFrame {
  address: number;
  control: number;
  data: Uint8Array;
}

export class HdlcDecoder {
  private buf: number[] = [];
  private escaping = false;

  processBytes(chunk: Uint8Array): Array<HdlcFrame | Error> {
    const frames: Array<HdlcFrame | Error> = [];
    for (let i = 0; i < chunk.length; i++) {
      const b = chunk[i];
      if (b === FLAG) {
        this.escaping = false;
        if (this.buf.length > 0) {
          frames.push(this.parseFrame(new Uint8Array(this.buf)));
          this.buf = [];
        }
        continue;
      }
      if (this.escaping) {
        this.escaping = false;
        this.buf.push(b ^ ESCAPE_XOR);
      } else if (b === ESCAPE) {
        this.escaping = true;
      } else {
        this.buf.push(b);
      }
    }
    return frames;
  }

  private parseFrame(raw: Uint8Array): HdlcFrame | Error {
    if (raw.length < 6) {
      return new Error(`HDLC frame too short (${raw.length} bytes)`);
    }
    const body = raw.subarray(0, raw.length - 4);
    const fcs =
      (raw[raw.length - 4] |
        (raw[raw.length - 3] << 8) |
        (raw[raw.length - 2] << 16) |
        (raw[raw.length - 1] << 24)) >>>
      0;
    const expected = crc32Ieee(body);
    if (fcs !== expected) {
      return new Error(`HDLC CRC mismatch (got 0x${fcs.toString(16)}, expected 0x${expected.toString(16)})`);
    }
    const addr = decodeAddress(body);
    if (!addr || addr.consumed >= body.length) {
      return new Error("Invalid HDLC address varint");
    }
    return {
      address: addr.address,
      control: body[addr.consumed],
      data: body.slice(addr.consumed + 1),
    };
  }
}

// ---- Minimal pw.rpc.internal.Packet protobuf codec (for Direct WebUSB) ----

export const enum RpcPacketType {
  REQUEST = 0,
  RESPONSE = 1,
  CLIENT_STREAM = 2,
  CLIENT_ERROR = 4,
  SERVER_ERROR = 5,
  SERVER_STREAM = 7,
  CLIENT_REQUEST_COMPLETION = 8,
}

export interface RpcPacket {
  type: number;
  channelId: number;
  serviceId: number;
  methodId: number;
  payload: Uint8Array;
  status: number;
  callId: number;
}

function writeVarint(out: number[], value: number): void {
  let v = value >>> 0;
  while (v >= 0x80) {
    out.push((v & 0x7f) | 0x80);
    v >>>= 7;
  }
  out.push(v);
}

function writeFixed32(out: number[], value: number): void {
  const v = value >>> 0;
  out.push(v & 0xff, (v >>> 8) & 0xff, (v >>> 16) & 0xff, (v >>> 24) & 0xff);
}

export function encodeRpcPacket(pkt: RpcPacket): Uint8Array {
  const out: number[] = [];
  if (pkt.type !== 0) {
    out.push(1 << 3);
    writeVarint(out, pkt.type);
  }
  if (pkt.channelId !== 0) {
    out.push(2 << 3);
    writeVarint(out, pkt.channelId);
  }
  if (pkt.serviceId !== 0) {
    out.push((3 << 3) | 5);
    writeFixed32(out, pkt.serviceId);
  }
  if (pkt.methodId !== 0) {
    out.push((4 << 3) | 5);
    writeFixed32(out, pkt.methodId);
  }
  if (pkt.payload.length > 0) {
    out.push((5 << 3) | 2);
    writeVarint(out, pkt.payload.length);
    for (let i = 0; i < pkt.payload.length; i++) out.push(pkt.payload[i]);
  }
  if (pkt.status !== 0) {
    out.push(6 << 3);
    writeVarint(out, pkt.status);
  }
  if (pkt.callId !== 0) {
    out.push(7 << 3);
    writeVarint(out, pkt.callId);
  }
  return new Uint8Array(out);
}

export function decodeRpcPacket(bytes: Uint8Array): RpcPacket {
  const pkt: RpcPacket = {
    type: 0,
    channelId: 0,
    serviceId: 0,
    methodId: 0,
    payload: new Uint8Array(0),
    status: 0,
    callId: 0,
  };
  let i = 0;
  const readVarint = (): number => {
    let res = 0;
    let shift = 0;
    while (i < bytes.length) {
      const b = bytes[i++];
      res |= (b & 0x7f) << shift;
      if ((b & 0x80) === 0) break;
      shift += 7;
    }
    return res >>> 0;
  };
  while (i < bytes.length) {
    const tag = readVarint();
    const field = tag >>> 3;
    const wire = tag & 7;
    if (wire === 0) {
      const v = readVarint();
      if (field === 1) pkt.type = v;
      else if (field === 2) pkt.channelId = v;
      else if (field === 6) pkt.status = v;
      else if (field === 7) pkt.callId = v;
    } else if (wire === 5) {
      const v =
        (bytes[i] | (bytes[i + 1] << 8) | (bytes[i + 2] << 16) | (bytes[i + 3] << 24)) >>> 0;
      i += 4;
      if (field === 3) pkt.serviceId = v;
      else if (field === 4) pkt.methodId = v;
    } else if (wire === 2) {
      const len = readVarint();
      const slice = bytes.slice(i, i + len);
      i += len;
      if (field === 5) pkt.payload = slice;
    } else if (wire === 1) {
      i += 8;
    } else {
      break;
    }
  }
  return pkt;
}
