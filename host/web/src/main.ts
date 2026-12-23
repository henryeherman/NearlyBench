// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0

import "./style.css";
import { computeSpectrumDbv, decodeMorseWave } from "./dsp";
import { AppRpcClient, DirectWebUsbClient, type TeachingBanner } from "./transport";
import { WebGlScopeRenderer, renderSpectrumCanvas } from "./webgl_scope";

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T;

const scopeCanvas = $<HTMLCanvasElement>("scopeCanvas");
const fftCanvas = $<HTMLCanvasElement>("fftCanvas");
const renderer = new WebGlScopeRenderer(scopeCanvas);
$("glBackend").textContent = renderer.backend.toUpperCase();

let mode: "app_rpc" | "webusb" = "app_rpc";
let appClient: AppRpcClient | null = null;
let usbClient: DirectWebUsbClient | null = null;
let running = true;
let pollTimer: number | null = null;
let currentBanner: TeachingBanner | null = null;

function setStatus(msg: string): void {
  $("statusBar").textContent = msg;
}

function setConnected(online: boolean, label?: string): void {
  const pill = $("connPill");
  pill.className = `pill ${online ? "online" : "offline"}`;
  pill.textContent = online ? label || "ONLINE" : "OFFLINE";
}

function updateTeachingBanner(banner: TeachingBanner | null): void {
  currentBanner = banner;
  const box = $("teachingBanner");
  if (!banner) {
    box.className = "teaching-banner hidden";
    return;
  }
  box.className = `teaching-banner ${banner.severity || "info"}`;
  $("tbStep").textContent = banner.step_badge || "";
  $("tbStep").style.display = banner.step_badge ? "inline-block" : "none";
  $("tbTitle").textContent = banner.title;
  $("tbMsg").textContent = banner.message;
}

function formatStats(label: string, s?: { vpp_v?: number; vrms_v?: number; vmean_v?: number; freq_hz?: number } | null): string {
  if (!s) return `${label}: —`;
  return `${label}  Vpp ${(s.vpp_v ?? 0).toFixed(3)}V | Vrms ${(s.vrms_v ?? 0).toFixed(3)}V | Mean ${(s.vmean_v ?? 0).toFixed(3)}V | ${(s.freq_hz ?? 0).toFixed(1)} Hz`;
}

function updateStateFromSnapshot(snap: Record<string, unknown>): void {
  const banner = (snap.teaching_banner as TeachingBanner | null | undefined) ?? null;
  updateTeachingBanner(banner);

  const psu = snap.psu_telemetry as
    | {
        v_plus?: { measured_v?: number; measured_ma?: number; fault_overcurrent?: boolean };
        v_minus?: { measured_v?: number; measured_ma?: number; fault_overcurrent?: boolean };
        v_pwr?: { measured_v?: number; measured_ma?: number; fault_overcurrent?: boolean };
        usb_pd?: { effective_vpwr_budget_mw?: number; high_power_rails_locked?: boolean };
      }
    | undefined;
  if (psu) {
    const vp = psu.v_plus;
    const vm = psu.v_minus;
    const vpwr = psu.v_pwr;
    const f = (x?: { fault_overcurrent?: boolean }) => (x?.fault_overcurrent ? " [TRIP!]" : "");
    const pdW = (psu.usb_pd?.effective_vpwr_budget_mw ?? 0) / 1000;
    const modeTag = psu.usb_pd?.high_power_rails_locked ? " [5V USB REDUCED]" : ` (PD ${pdW.toFixed(1)}W)`;
    $("psuTelemetry").textContent =
      `V+: ${(vp?.measured_v ?? 0).toFixed(2)}V / ${(vp?.measured_ma ?? 0).toFixed(0)}mA${f(vp)} | ` +
      `V-: ${(vm?.measured_v ?? 0).toFixed(2)}V / ${(vm?.measured_ma ?? 0).toFixed(0)}mA${f(vm)} | ` +
      `V_PWR: ${(vpwr?.measured_v ?? 0).toFixed(2)}V / ${(vpwr?.measured_ma ?? 0).toFixed(0)}mA${f(vpwr)}${modeTag}`;
  }

  const dmm = snap.dmm_reading as
    | { value?: number; unit?: string; overload?: boolean; protection_tripped?: boolean }
    | undefined;
  if (dmm) {
    $("dmmReadout").textContent = dmm.protection_tripped
      ? "DMM: PTC PROTECTION TRIPPED"
      : dmm.overload
        ? "DMM: OVERLOAD"
        : `DMM: ${(dmm.value ?? 0).toFixed(4)} ${dmm.unit || ""}`;
  }

  const bist = snap.last_bist as
    | { all_passed?: boolean; checks?: Array<{ name: string; passed: boolean; measured_value: number; unit: string }> }
    | undefined;
  if (bist && Array.isArray(bist.checks)) {
    const pill = $("bistPill");
    pill.className = `pill ${bist.all_passed ? "online" : "offline"}`;
    pill.textContent = bist.all_passed ? `BIST: PASS (${bist.checks.length})` : "BIST: FAIL";
    $("bistTable").innerHTML = bist.checks
      .map(
        (c) =>
          `<div class="bist-row"><span>${c.name}</span><span class="${c.passed ? "bist-pass" : "bist-fail"}">${c.measured_value.toFixed(2)} ${c.unit} ${c.passed ? "PASS" : "FAIL"}</span></div>`,
      )
      .join("");
  }

  const dap = snap.dap_status as
    | { enabled?: boolean; connected?: boolean; dpidr?: number; target_name?: string; status_message?: string }
    | undefined;
  if (dap) {
    $("dapStatus").textContent = dap.connected
      ? `SWD: ${dap.target_name || "Target"} (DPIDR 0x${(dap.dpidr ?? 0).toString(16)})`
      : `CMSIS-DAP: ${dap.status_message || (dap.enabled ? "Armed" : "Idle")}`;
  }

  const fw = snap.fw_info as
    | { active_version?: string; image_confirmed?: boolean; qspi_size_kb?: number; msc_mode_active?: boolean; status_message?: string }
    | undefined;
  if (fw) {
    $("fwStatus").textContent =
      `FW ${fw.active_version || "?"} (${fw.image_confirmed ? "confirmed" : "unconfirmed"}) | ` +
      `QSPI ${fw.qspi_size_kb ?? 0} KB | MSC=${fw.msc_mode_active ? "ON" : "off"}`;
  }
}

async function pollOnce(): Promise<void> {
  if (!appClient) return;
  try {
    const frame = await appClient.captureScopeWithSamples();
    const ch1 = frame.ch1_volts ?? [];
    const ch2 = frame.ch2_volts ?? [];
    const ch1En = $<HTMLInputElement>("ch1En").checked;
    const ch2En = $<HTMLInputElement>("ch2En").checked;
    const vScaleMax = parseFloat($<HTMLSelectElement>("scopeScale").value) || 5.0;

    renderer.render({ ch1, ch2, ch1Enabled: ch1En, ch2Enabled: ch2En, vScaleMax });
    $("ch1Stats").textContent = formatStats("CH1", frame.ch1_stats);
    $("ch2Stats").textContent = formatStats("CH2", frame.ch2_stats);

    const ch1Bins = ch1En ? computeSpectrumDbv(ch1, frame.sample_rate_hz) : [];
    const ch2Bins = ch2En ? computeSpectrumDbv(ch2, frame.sample_rate_hz) : [];
    renderSpectrumCanvas(
      fftCanvas,
      ch1Bins,
      ch2Bins,
      currentBanner?.plot_marker_hz,
      currentBanner?.plot_marker_label,
    );

    const morseCh1 = decodeMorseWave(ch1, frame.sample_rate_hz);
    const morse = morseCh1.active && morseCh1.elements.length > 0 ? morseCh1 : decodeMorseWave(ch2, frame.sample_rate_hz);
    if (morse.active && morse.elements.length > 0) {
      $("morseText").textContent = morse.text || "(pulse detected)";
      $("morseMeta").textContent = `Elements: ${morse.elements} | Est. ${morse.wpm} WPM`;
    }
  } catch (err) {
    setStatus(`Capture error: ${(err as Error).message}`);
  }
}

function stopPolling(): void {
  if (pollTimer !== null) {
    window.clearInterval(pollTimer);
    pollTimer = null;
  }
}

async function connect(): Promise<void> {
  stopPolling();
  appClient?.close();
  appClient = null;
  await usbClient?.disconnect();
  usbClient = null;

  mode = $<HTMLSelectElement>("transportMode").value as "app_rpc" | "webusb";

  if (mode === "webusb") {
    try {
      if (!DirectWebUsbClient.isSupported()) {
        throw new Error("WebUSB requires Chrome/Edge over HTTPS or localhost");
      }
      usbClient = new DirectWebUsbClient();
      const dev = await usbClient.connect();
      const ok = await usbClient.ping(7);
      setConnected(true, `WebUSB: ${dev.serialNumber}`);
      setStatus(`Direct WebUSB connected to ${dev.productName} (${dev.serialNumber}), Ping=${ok}`);
    } catch (err) {
      setConnected(false);
      setStatus(`WebUSB error: ${(err as Error).message}`);
    }
    return;
  }

  const url = $<HTMLInputElement>("rpcUrl").value.trim() || "http://127.0.0.1:8090";
  appClient = new AppRpcClient(url);
  try {
    const snap = await appClient.getState();
    updateStateFromSnapshot(snap);
    appClient.subscribeEvents(updateStateFromSnapshot);
    const info = snap.device_info as { board_name?: string; serial_number?: string } | undefined;
    setConnected(true, info?.serial_number || "APP RPC");
    setStatus(`Connected to nb-app Live Control RPC (${url}) — ${info?.board_name || "NearlyBench"}`);
    await pollOnce();
    pollTimer = window.setInterval(() => {
      if (running) void pollOnce();
    }, 150);
  } catch (err) {
    setConnected(false);
    setStatus(`App RPC connect failed (${url}): ${(err as Error).message}`);
  }
}

$("btnConnect").addEventListener("click", () => void connect());

$("btnRunStop").addEventListener("click", async () => {
  running = !running;
  $("btnRunStop").textContent = running ? "Pause" : "Run";
  if (appClient) {
    await appClient.rpc("app.set_running", { running }).catch(() => {});
  }
});

$("btnSingle").addEventListener("click", async () => {
  running = false;
  $("btnRunStop").textContent = "Run";
  await pollOnce();
});

$("btnBist").addEventListener("click", async () => {
  if (!appClient) return setStatus("Connect first to run Section 9 BIST.");
  setStatus("Running Section 9 Pre-Flight BIST...");
  try {
    const rep = await appClient.rpc<Record<string, unknown>>("app.run_bist", {});
    updateStateFromSnapshot({ last_bist: rep });
    setStatus(`BIST finished: all_passed=${String(rep.all_passed)}`);
  } catch (err) {
    setStatus(`BIST error: ${(err as Error).message}`);
  }
});

$("scopeRate").addEventListener("change", async () => {
  if (!appClient) return;
  const rate = parseInt($<HTMLSelectElement>("scopeRate").value, 10);
  await appClient.rpc("app.configure_scope", { sample_rate_hz: rate, record_length: 256 }).catch(() => {});
});

$("btnApplyAwg").addEventListener("click", async () => {
  if (!appClient) return setStatus("Connect first to control AWG1.");
  try {
    await appClient.rpc("app.set_awg", {
      channel: 0,
      enabled: true,
      waveform: $<HTMLSelectElement>("awgWave").value,
      frequency_hz: parseFloat($<HTMLInputElement>("awgFreq").value),
      amplitude_vpp: parseFloat($<HTMLInputElement>("awgVpp").value),
      offset_v: parseFloat($<HTMLInputElement>("awgOffset").value),
      duty_cycle: 0.5,
    });
    setStatus("AWG1 updated.");
  } catch (err) {
    setStatus(`AWG error: ${(err as Error).message}`);
  }
});

$("btnApplyPsu").addEventListener("click", async () => {
  if (!appClient) return setStatus("Connect first to control PSU.");
  try {
    const tel = await appClient.rpc<Record<string, unknown>>("app.set_psu", {
      v_plus_enabled: true,
      v_plus_v: parseFloat($<HTMLInputElement>("psuVp").value),
      v_minus_enabled: true,
      v_minus_v: parseFloat($<HTMLInputElement>("psuVm").value),
      v_pwr_enabled: true,
      v_pwr_v: parseFloat($<HTMLInputElement>("psuVpwr").value),
    });
    updateStateFromSnapshot({ psu_telemetry: tel });
    setStatus("PSU rails updated.");
  } catch (err) {
    setStatus(`PSU error: ${(err as Error).message}`);
  }
});

$("btnClearFaults").addEventListener("click", async () => {
  if (!appClient) return;
  const tel = await appClient.rpc<Record<string, unknown>>("app.set_psu", { clear_faults: true }).catch(() => null);
  if (tel) updateStateFromSnapshot({ psu_telemetry: tel });
  setStatus("Foldback breaker faults cleared.");
});

$("dmmMode").addEventListener("change", async () => {
  if (!appClient) return;
  const reading = await appClient
    .rpc<Record<string, unknown>>("app.set_dmm", { mode: $<HTMLSelectElement>("dmmMode").value })
    .catch(() => null);
  if (reading) updateStateFromSnapshot({ dmm_reading: reading });
});

$("btnApplyDut").addEventListener("click", async () => {
  if (!appClient) return setStatus("Connect first to switch QEMU Virtual DUT.");
  const dut = $<HTMLSelectElement>("dutSelect").value;
  try {
    await appClient.rpc("app.sim_configure_dut", { dut });
    setStatus(`Virtual DUT switched to ${dut}`);
  } catch (err) {
    setStatus(`DUT switch error: ${(err as Error).message}`);
  }
});

$("btnDapEnable").addEventListener("click", async () => {
  if (!appClient) return setStatus("Connect first to enable CMSIS-DAP.");
  try {
    const info = await appClient.rpc<Record<string, unknown>>("app.dap_configure", {
      enabled: true,
      swd_clock_hz: 1_000_000,
      vref: "3.3",
      switch_tab: true,
    });
    updateStateFromSnapshot({ dap_status: info });
    setStatus("CMSIS-DAP v2 SWD mode enabled.");
  } catch (err) {
    setStatus(`CMSIS-DAP error: ${(err as Error).message}`);
  }
});

$("btnDapProbe").addEventListener("click", async () => {
  if (!appClient) return setStatus("Connect first to probe SWD target.");
  try {
    const info = await appClient.rpc<Record<string, unknown>>("app.dap_probe", {});
    updateStateFromSnapshot({ dap_status: info });
  } catch (err) {
    setStatus(`CMSIS-DAP probe error: ${(err as Error).message}`);
  }
});

$("btnDapReset").addEventListener("click", async () => {
  if (!appClient) return setStatus("Connect first to reset SWD target.");
  try {
    const info = await appClient.rpc<Record<string, unknown>>("app.dap_reset", {
      hold_in_reset: false,
      halt_after_reset: false,
    });
    updateStateFromSnapshot({ dap_status: info });
  } catch (err) {
    setStatus(`CMSIS-DAP reset error: ${(err as Error).message}`);
  }
});

let mscToggle = false;
$("btnFwInfo").addEventListener("click", async () => {
  if (!appClient) return setStatus("Connect first to query firmware info.");
  try {
    const info = await appClient.rpc<Record<string, unknown>>("app.fw_info", {});
    mscToggle = Boolean(info.msc_mode_active);
    updateStateFromSnapshot({ fw_info: info });
  } catch (err) {
    setStatus(`FW info error: ${(err as Error).message}`);
  }
});

$("btnFwConfirm").addEventListener("click", async () => {
  if (!appClient) return setStatus("Connect first to confirm active image.");
  try {
    const st = await appClient.rpc<Record<string, unknown>>("app.fw_confirm", {});
    setStatus(`FW confirm: ${String(st.message ?? "OK")}`);
  } catch (err) {
    setStatus(`FW confirm error: ${(err as Error).message}`);
  }
});

$("btnFwMsc").addEventListener("click", async () => {
  if (!appClient) return setStatus("Connect first to toggle QSPI USB MSC drive.");
  try {
    mscToggle = !mscToggle;
    const st = await appClient.rpc<Record<string, unknown>>("app.fw_msc", { enable: mscToggle });
    setStatus(`QSPI MSC: ${String(st.message ?? "OK")}`);
  } catch (err) {
    setStatus(`QSPI MSC error: ${(err as Error).message}`);
  }
});

// Draw initial empty graticule
renderer.render({ ch1: [], ch2: [], ch1Enabled: true, ch2Enabled: true, vScaleMax: 5.0 });
renderSpectrumCanvas(fftCanvas, [], []);
