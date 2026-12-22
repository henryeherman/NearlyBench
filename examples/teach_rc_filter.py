#!/usr/bin/env python3
"""
NearlyBench Live Guided Lab Demo — Undergraduate RC Low-Pass Filter & Safety Lab
Zero external dependencies (Python stdlib only).

Usage:
  Terminal 1: make sim-up
  Terminal 2: make app          (watch the live GUI react to each step!)
  Terminal 3: python3 examples/teach_rc_filter.py
"""

import argparse
import json
import time
import urllib.request


def app_rpc(url: str, method: str, params: dict | None = None):
    payload = json.dumps({
        "jsonrpc": "2.0",
        "id": 1,
        "method": method,
        "params": params or {},
    }).encode("utf-8")
    req = urllib.request.Request(
        f"{url.rstrip('/')}/rpc",
        data=payload,
        headers={"Content-Type": "application/json"},
        method="POST",
    )
    with urllib.request.urlopen(req, timeout=30) as resp:
        data = json.loads(resp.read().decode("utf-8"))
    if "error" in data:
        raise RuntimeError(f"RPC error ({method}): {data['error']}")
    return data["result"]


def main():
    parser = argparse.ArgumentParser(description="Live guided RC filter lab via nb-app RPC")
    parser.add_argument("--url", default="http://127.0.0.1:8090", help="nb-app Control RPC URL")
    parser.add_argument("--pause", type=float, default=2.5, help="Seconds to pause between steps")
    args = parser.parse_args()

    print(f"Connecting to live nb-app at {args.url}...")
    state = app_rpc(args.url, "app.get_state")
    print(f"Connected={state['connected']} Board={state.get('device_info', {}).get('board_name')}")

    # Step 1: Configure virtual RC Low-Pass Filter (1 kOhm, 100 nF -> fc = 1591.5 Hz)
    app_rpc(args.url, "app.sim_configure_dut", {
        "dut": "rc_lowpass",
        "r_ohms": 1000.0,
        "c_farads": 100e-9,
        "usb_pd_wattage_w": 45,
    })
    app_rpc(args.url, "app.set_tab", {"tab": "scope"})
    app_rpc(args.url, "app.set_awg", {
        "channel": 0, "enabled": True, "waveform": "sine",
        "frequency_hz": 500.0, "amplitude_vpp": 4.0,
    })
    app_rpc(args.url, "app.configure_scope", {"sample_rate_hz": 50000, "record_length": 256})
    app_rpc(args.url, "app.set_teaching_banner", {
        "step_badge": "Step 1/4",
        "severity": "info",
        "title": "RC Low-Pass Filter — Passband (500 Hz < fc = 1.59 kHz)",
        "message": "AWG1 drives 4.0 Vpp at 500 Hz into R=1k, C=100nF. Notice CH2 (cyan) almost matches CH1 (yellow)!",
        "plot_marker_hz": 1591.5,
        "plot_marker_label": "fc = 1.59 kHz",
    })
    cap1 = app_rpc(args.url, "app.capture_scope")
    print(f"Step 1 (500 Hz): CH2 Vpp = {cap1['ch2_stats']['vpp_v']:.3f} V")
    time.sleep(args.pause)

    # Step 2: Move into the stopband (5 kHz)
    app_rpc(args.url, "app.set_awg", {
        "channel": 0, "enabled": True, "waveform": "sine",
        "frequency_hz": 5000.0, "amplitude_vpp": 4.0,
    })
    app_rpc(args.url, "app.configure_scope", {"sample_rate_hz": 200000, "record_length": 256})
    app_rpc(args.url, "app.set_teaching_banner", {
        "step_badge": "Step 2/4",
        "severity": "tip",
        "title": "RC Low-Pass Filter — Stopband Attenuation (5 kHz > fc)",
        "message": "Above fc=1.59 kHz the capacitor shunts high frequencies to GND. Watch CH2 drop to ~1.2 Vpp and lag in phase!",
        "plot_marker_hz": 1591.5,
        "plot_marker_label": "fc = 1.59 kHz",
    })
    cap2 = app_rpc(args.url, "app.capture_scope")
    print(f"Step 2 (5 kHz):  CH2 Vpp = {cap2['ch2_stats']['vpp_v']:.3f} V")
    time.sleep(args.pause)

    # Step 3: Live Bode Plot Sweep
    app_rpc(args.url, "app.set_teaching_banner", {
        "step_badge": "Step 3/4",
        "severity": "challenge",
        "title": "Automated Bode Sweep (100 Hz -> 20 kHz)",
        "message": "Watching |H(f)| roll off at -20 dB/decade and cross -3 dB right at the green theoretical fc marker!",
        "plot_marker_hz": 1591.5,
        "plot_marker_label": "Theory fc (1.59 kHz)",
    })
    bode = app_rpc(args.url, "app.run_bode_sweep", {
        "f_start": 100.0, "f_stop": 20000.0, "steps": 14, "vpp": 4.0, "switch_tab": True,
    })
    print(f"Step 3 (Bode):   Estimated -3 dB fc = {bode['estimated_fc_hz']:.1f} Hz")
    time.sleep(args.pause)

    # Step 4: Student-Proof Foldback Protection Demo
    app_rpc(args.url, "app.set_tab", {"tab": "power_dmm"})
    app_rpc(args.url, "app.set_psu", {"v_plus_enabled": True, "v_plus_v": 5.0, "clear_faults": True})
    app_rpc(args.url, "app.sim_inject_fault", {"short_v_plus": True})
    psu = app_rpc(args.url, "app.set_psu", {"v_plus_enabled": True, "v_plus_v": 5.0})
    app_rpc(args.url, "app.set_teaching_banner", {
        "step_badge": "Step 4/4",
        "severity": "warning",
        "title": "Student-Proof Electronic Circuit Breaker Demo!",
        "message": "We injected a dead short on V+! Notice the 300 mA foldback breaker tripped safely with no blown fuses. Removing short & resetting...",
    })
    print(f"Step 4 (Short):  V+ fault_overcurrent = {psu['v_plus']['fault_overcurrent']}")
    time.sleep(args.pause)

    app_rpc(args.url, "app.sim_inject_fault", {})
    psu_ok = app_rpc(args.url, "app.set_psu", {"v_plus_enabled": True, "v_plus_v": 5.0, "clear_faults": True})
    app_rpc(args.url, "app.set_teaching_banner", {
        "step_badge": "Complete",
        "severity": "tip",
        "title": "Lab Complete — Breaker Recovered!",
        "message": "V+ recovered cleanly to 5.0 V with zero fuse replacement. Try dragging sliders yourself or asking the AI tutor!",
    })
    print(f"Recovered:       V+ fault_overcurrent = {psu_ok['v_plus']['fault_overcurrent']}, V+ = {psu_ok['v_plus']['measured_v']:.2f} V")


if __name__ == "__main__":
    main()
