// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Dual Browser Transport Layer:
//   1. AppRpcTransport  -> JSON-RPC 2.0 + SSE against `nb-app` (:8090), works with QEMU & shared USB
//   2. WebUsbTransport  -> Direct browser WebUSB Bulk (VID 0x1209, PID 0x4E42, IF0 EP 0x01/0x81)
//                          speaking wire-identical Pigweed pw_hdlc + pw_rpc packets!

import {
  DEFAULT_RPC_ADDRESS,
  HdlcDecoder,
  RpcPacketType,
  decodeRpcPacket,
  encodeHdlcUiFrame,
  encodeRpcPacket,
  pwRpcHash,
} from "./hdlc";

export const NB_USB_VID = 0x1209;
export const NB_USB_PID = 0x4e42;
export const NB_USB_INTERFACE = 0;
export const NB_USB_EP_OUT = 1;
export const NB_USB_EP_IN = 1;

export interface TeachingBanner {
  title: string;
  message: string;
  severity: string;
  step_badge?: string | null;
  plot_marker_hz?: number | null;
  plot_marker_label?: string | null;
}

export interface ChannelStats {
  vpp_v?: number;
  vrms_v?: number;
  vmean_v?: number;
  freq_hz?: number;
}

export interface ScopeCapturePayload {
  frame_id: number;
  sample_rate_hz: number;
  num_samples: number;
  ch1_stats?: ChannelStats | null;
  ch2_stats?: ChannelStats | null;
  ch1_volts?: number[];
  ch2_volts?: number[];
}

export class AppRpcClient {
  private baseUrl: string;
  private nextId = 1;
  private sse: EventSource | null = null;

  constructor(baseUrl: string) {
    this.baseUrl = baseUrl.replace(/\/+$/, "");
  }

  async rpc<T = Record<string, unknown>>(method: string, params: Record<string, unknown> = {}): Promise<T> {
    const resp = await fetch(`${this.baseUrl}/rpc`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        jsonrpc: "2.0",
        id: this.nextId++,
        method,
        params,
      }),
    });
    if (!resp.ok) {
      throw new Error(`HTTP ${resp.status} calling ${method}`);
    }
    const body = (await resp.json()) as { result?: T; error?: { message: string } };
    if (body.error) {
      throw new Error(body.error.message);
    }
    return body.result as T;
  }

  async getState(): Promise<Record<string, unknown>> {
    return this.rpc("app.get_state", {});
  }

  async captureScopeWithSamples(): Promise<ScopeCapturePayload> {
    return this.rpc<ScopeCapturePayload>("app.capture_scope", { include_samples: true });
  }

  subscribeEvents(onState: (snap: Record<string, unknown>) => void): void {
    this.close();
    try {
      this.sse = new EventSource(`${this.baseUrl}/api/v1/events`);
      this.sse.addEventListener("state", (ev) => {
        try {
          onState(JSON.parse((ev as MessageEvent).data));
        } catch {
          // ignore malformed event frames
        }
      });
    } catch {
      // EventSource optional
    }
  }

  close(): void {
    if (this.sse) {
      this.sse.close();
      this.sse = null;
    }
  }
}

// Minimal WebUSB type shim so TypeScript compiles cleanly without extra @types packages
interface WebUsbDeviceLike {
  productName?: string;
  serialNumber?: string;
  configuration: unknown;
  open(): Promise<void>;
  selectConfiguration(configurationValue: number): Promise<void>;
  claimInterface(interfaceNumber: number): Promise<void>;
  transferOut(endpointNumber: number, data: Uint8Array): Promise<{ status: string }>;
  transferIn(
    endpointNumber: number,
    length: number,
  ): Promise<{ status: string; data?: DataView }>;
  close(): Promise<void>;
}

interface NavigatorWithUsb extends Navigator {
  usb?: {
    requestDevice(options: { filters: Array<{ vendorId: number; productId: number }> }): Promise<WebUsbDeviceLike>;
  };
}

export class DirectWebUsbClient {
  private device: WebUsbDeviceLike | null = null;
  private decoder = new HdlcDecoder();
  private callId = 1;

  static isSupported(): boolean {
    return typeof navigator !== "undefined" && Boolean((navigator as NavigatorWithUsb).usb);
  }

  async connect(): Promise<{ productName: string; serialNumber: string }> {
    const usb = (navigator as NavigatorWithUsb).usb;
    if (!usb) {
      throw new Error("WebUSB is not supported in this browser (use Chrome/Edge or Live App RPC mode)");
    }
    const dev = await usb.requestDevice({
      filters: [{ vendorId: NB_USB_VID, productId: NB_USB_PID }],
    });
    await dev.open();
    if (!dev.configuration) {
      await dev.selectConfiguration(1);
    }
    await dev.claimInterface(NB_USB_INTERFACE);
    this.device = dev;
    return {
      productName: dev.productName || "NearlyBench MCX N947",
      serialNumber: dev.serialNumber || "NB-USB",
    };
  }

  async callUnaryRaw(service: string, method: string, payload: Uint8Array): Promise<Uint8Array> {
    if (!this.device) throw new Error("WebUSB device not connected");
    const serviceId = pwRpcHash(service);
    const methodId = pwRpcHash(method);
    const pkt = encodeRpcPacket({
      type: RpcPacketType.REQUEST,
      channelId: 1,
      serviceId,
      methodId,
      payload,
      status: 0,
      callId: this.callId++,
    });
    const frame = encodeHdlcUiFrame(DEFAULT_RPC_ADDRESS, pkt);
    await this.device.transferOut(NB_USB_EP_OUT, frame);

    for (let attempt = 0; attempt < 32; attempt++) {
      const res = await this.device.transferIn(NB_USB_EP_IN, 4096);
      if (!res.data || res.data.byteLength === 0) continue;
      const chunk = new Uint8Array(res.data.buffer, res.data.byteOffset, res.data.byteLength);
      for (const decoded of this.decoder.processBytes(chunk)) {
        if (decoded instanceof Error || decoded.address !== DEFAULT_RPC_ADDRESS) continue;
        const resp = decodeRpcPacket(decoded.data);
        if (resp.serviceId === serviceId && resp.methodId === methodId) {
          if (resp.status !== 0) {
            throw new Error(`WebUSB RPC ${service}.${method} error status=${resp.status}`);
          }
          return resp.payload;
        }
      }
    }
    throw new Error(`WebUSB RPC timeout on ${service}.${method}`);
  }

  async ping(seq = 1): Promise<boolean> {
    const req = new Uint8Array([0x08, seq & 0x7f]);
    const resp = await this.callUnaryRaw("nearlybench.v1.SystemService", "Ping", req);
    return resp.length > 0;
  }

  async disconnect(): Promise<void> {
    if (this.device) {
      await this.device.close();
      this.device = null;
    }
  }
}
