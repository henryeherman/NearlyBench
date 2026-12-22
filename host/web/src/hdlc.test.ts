// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0

import { describe, expect, it } from "vitest";
import {
  DEFAULT_RPC_ADDRESS,
  HdlcDecoder,
  RpcPacketType,
  decodeRpcPacket,
  encodeHdlcUiFrame,
  encodeRpcPacket,
  pwRpcHash,
} from "./hdlc";

describe("Pigweed pw_hdlc & pw_rpc TypeScript wire codec", () => {
  it("matches upstream Pigweed pw_rpc hash vectors", () => {
    expect(pwRpcHash("")).toBe(0);
    expect(pwRpcHash("a")).toBe(0x006117e0);
    expect(pwRpcHash("nearlybench.v1.SystemService")).toBeGreaterThan(0);
  });

  it("round-trips HDLC frames containing 0x7E and 0x7D escape bytes", () => {
    const payload = new Uint8Array([0x01, 0x7e, 0x7d, 0x00, 0xff, 0x7e, 0x55]);
    const encoded = encodeHdlcUiFrame(DEFAULT_RPC_ADDRESS, payload);
    const dec = new HdlcDecoder();
    const out = dec.processBytes(encoded);
    expect(out.length).toBe(1);
    const frame = out[0];
    expect(frame instanceof Error).toBe(false);
    if (!(frame instanceof Error)) {
      expect(frame.address).toBe(DEFAULT_RPC_ADDRESS);
      expect(Array.from(frame.data)).toEqual(Array.from(payload));
    }
  });

  it("rejects corrupted HDLC frames with CRC mismatch", () => {
    const encoded = encodeHdlcUiFrame(DEFAULT_RPC_ADDRESS, new Uint8Array([1, 2, 3, 4]));
    encoded[encoded.length - 3] ^= 0xff;
    const dec = new HdlcDecoder();
    const out = dec.processBytes(encoded);
    expect(out.length).toBe(1);
    expect(out[0]).toBeInstanceOf(Error);
  });

  it("round-trips pw.rpc.internal.Packet protobuf encoding", () => {
    const orig = {
      type: RpcPacketType.REQUEST,
      channelId: 1,
      serviceId: pwRpcHash("nearlybench.v1.SystemService"),
      methodId: pwRpcHash("Ping"),
      payload: new Uint8Array([0x08, 0x2a]),
      status: 0,
      callId: 9,
    };
    const decoded = decodeRpcPacket(encodeRpcPacket(orig));
    expect(decoded.channelId).toBe(1);
    expect(decoded.serviceId).toBe(orig.serviceId);
    expect(decoded.methodId).toBe(orig.methodId);
    expect(Array.from(decoded.payload)).toEqual([0x08, 0x2a]);
    expect(decoded.callId).toBe(9);
  });
});
