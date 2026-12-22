// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0

import { afterEach, describe, expect, it, vi } from "vitest";
import {
  DEFAULT_RPC_ADDRESS,
  HdlcDecoder,
  RpcPacketType,
  decodeRpcPacket,
  encodeHdlcUiFrame,
  encodeRpcPacket,
  pwRpcHash,
} from "./hdlc";
import {
  AppRpcClient,
  DirectWebUsbClient,
  NB_USB_EP_IN,
  NB_USB_EP_OUT,
  NB_USB_INTERFACE,
  NB_USB_PID,
  NB_USB_VID,
} from "./transport";

afterEach(() => {
  vi.unstubAllGlobals();
});

describe("AppRpcClient (JSON-RPC 2.0 over HTTP)", () => {
  it("sends JSON-RPC 2.0 envelopes and requests waveform samples", async () => {
    const calls: Array<{ url: string; body: Record<string, unknown> }> = [];
    vi.stubGlobal(
      "fetch",
      vi.fn(async (url: string, init?: { body?: string }) => {
        const body = JSON.parse(init?.body ?? "{}") as Record<string, unknown>;
        calls.push({ url, body });
        return {
          ok: true,
          status: 200,
          json: async () => ({
            jsonrpc: "2.0",
            id: body.id,
            result: {
              frame_id: 42,
              sample_rate_hz: 100000,
              num_samples: 4,
              ch1_volts: [0, 1, 0, -1],
              ch2_volts: [0, 0.7, 0, -0.7],
            },
          }),
        };
      }),
    );

    const client = new AppRpcClient("http://127.0.0.1:8090/");
    const cap = await client.captureScopeWithSamples();
    expect(cap.frame_id).toBe(42);
    expect(cap.ch1_volts).toEqual([0, 1, 0, -1]);
    expect(calls.length).toBe(1);
    expect(calls[0].url).toBe("http://127.0.0.1:8090/rpc");
    expect(calls[0].body.method).toBe("app.capture_scope");
    expect(calls[0].body.params).toEqual({ include_samples: true });
  });

  it("surfaces JSON-RPC errors and HTTP status failures", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn(async () => ({
        ok: true,
        status: 200,
        json: async () => ({
          jsonrpc: "2.0",
          id: 1,
          error: { code: -32000, message: "Method not found: app.bogus" },
        }),
      })),
    );
    const client = new AppRpcClient("http://127.0.0.1:8090");
    await expect(client.rpc("app.bogus")).rejects.toThrow("Method not found");

    vi.stubGlobal(
      "fetch",
      vi.fn(async () => ({ ok: false, status: 503, json: async () => ({}) })),
    );
    await expect(client.getState()).rejects.toThrow("HTTP 503");
  });
});

describe("DirectWebUsbClient (Pigweed pw_hdlc + pw_rpc over WebUSB Bulk)", () => {
  it("claims Interface 0, frames Ping over HDLC, and reassembles split Bulk IN chunks", async () => {
    let opened = false;
    let selectedCfg = 0;
    let claimedIface = -1;
    let closed = false;
    const txFrames: Uint8Array[] = [];
    const rxQueue: Uint8Array[] = [];

    const mockDevice = {
      productName: "NearlyBench MCX N947",
      serialNumber: "NB-HW-0007",
      configuration: null as unknown,
      async open() {
        opened = true;
      },
      async selectConfiguration(v: number) {
        selectedCfg = v;
        this.configuration = { configurationValue: v };
      },
      async claimInterface(n: number) {
        claimedIface = n;
      },
      async transferOut(ep: number, data: Uint8Array) {
        expect(ep).toBe(NB_USB_EP_OUT);
        txFrames.push(new Uint8Array(data));
        // Decode incoming Pigweed RPC request and synthesize a split-chunk response
        const dec = new HdlcDecoder();
        const frames = dec.processBytes(data);
        expect(frames.length).toBe(1);
        const f = frames[0];
        if (f instanceof Error) throw f;
        const reqPkt = decodeRpcPacket(f.data);
        expect(reqPkt.serviceId).toBe(pwRpcHash("nearlybench.v1.SystemService"));
        expect(reqPkt.methodId).toBe(pwRpcHash("Ping"));

        const respPkt = encodeRpcPacket({
          type: RpcPacketType.RESPONSE,
          channelId: 1,
          serviceId: reqPkt.serviceId,
          methodId: reqPkt.methodId,
          payload: reqPkt.payload,
          status: 0,
          callId: reqPkt.callId,
        });
        const respFrame = encodeHdlcUiFrame(DEFAULT_RPC_ADDRESS, respPkt);
        // Split response across two USB bulk IN packets to verify streaming decoder
        const mid = Math.floor(respFrame.length / 2);
        rxQueue.push(respFrame.slice(0, mid));
        rxQueue.push(respFrame.slice(mid));
        return { status: "ok" };
      },
      async transferIn(ep: number, _len: number) {
        expect(ep).toBe(NB_USB_EP_IN);
        const chunk = rxQueue.shift() ?? new Uint8Array(0);
        return {
          status: "ok",
          data: new DataView(chunk.buffer, chunk.byteOffset, chunk.byteLength),
        };
      },
      async close() {
        closed = true;
      },
    };

    const requestDevice = vi.fn(async (opts: { filters: Array<{ vendorId: number; productId: number }> }) => {
      expect(opts.filters[0]).toEqual({ vendorId: NB_USB_VID, productId: NB_USB_PID });
      return mockDevice;
    });
    vi.stubGlobal("navigator", { usb: { requestDevice } });

    expect(DirectWebUsbClient.isSupported()).toBe(true);
    const client = new DirectWebUsbClient();
    const info = await client.connect();
    expect(info).toEqual({ productName: "NearlyBench MCX N947", serialNumber: "NB-HW-0007" });
    expect(opened).toBe(true);
    expect(selectedCfg).toBe(1);
    expect(claimedIface).toBe(NB_USB_INTERFACE);

    const pong = await client.ping(7);
    expect(pong).toBe(true);
    expect(txFrames.length).toBe(1);

    await client.disconnect();
    expect(closed).toBe(true);
  });

  it("fails gracefully when WebUSB is unavailable", async () => {
    vi.stubGlobal("navigator", {});
    expect(DirectWebUsbClient.isSupported()).toBe(false);
    const client = new DirectWebUsbClient();
    await expect(client.connect()).rejects.toThrow("WebUSB is not supported");
  });
});
