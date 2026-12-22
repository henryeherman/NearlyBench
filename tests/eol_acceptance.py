#!/usr/bin/env python3
"""
NearlyBench End-of-Line (EOL) Production Acceptance Test Runner (Qty 25 JLCPCB Run).
Talks to nb-app's Live Control RPC (:8090) so a technician sees every step live on screen
while emitting a per-serial-number pass/fail JSON report.
"""

from __future__ import annotations

import argparse
import datetime
import json
import pathlib
import sys
import urllib.request


def rpc(url: str, method: str, params: dict | None = None):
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
        body = json.loads(resp.read().decode("utf-8"))
    if "error" in body:
        raise RuntimeError(f"RPC error ({method}): {body['error']}")
    return body["result"]


def main() -> int:
    parser = argparse.ArgumentParser(description="NearlyBench EOL Production Acceptance Runner")
    parser.add_argument("--url", default="http://127.0.0.1:8090", help="nb-app Control RPC URL")
    parser.add_argument("--out-dir", default="/tmp", help="Directory for JSON EOL report")
    args = parser.parse_args()

    state = rpc(args.url, "app.get_state")
    info = state.get("device_info") or {}
    serial = info.get("serial_number", "UNKNOWN")

    rpc(args.url, "app.set_teaching_banner", {
        "step_badge": "EOL",
        "severity": "info",
        "title": f"Running Production Acceptance Test — {serial}",
        "message": "Executing Section 9 BIST, Self-Calibration, and AWG->Scope loopback verification...",
    })

    bist = rpc(args.url, "app.run_bist", {"switch_tab": True})
    cal = rpc(args.url, "app.run_self_cal")

    # Loopback check (1 kHz 2 Vpp sine on AWG1)
    if info.get("is_simulator"):
        rpc(args.url, "app.sim_configure_dut", {"dut": "loopback"})
    rpc(args.url, "app.set_awg", {
        "channel": 0, "enabled": True, "waveform": "sine",
        "frequency_hz": 1000.0, "amplitude_vpp": 2.0,
    })
    rpc(args.url, "app.configure_scope", {"sample_rate_hz": 100_000, "record_length": 256})
    cap = rpc(args.url, "app.capture_scope")
    ch1_vpp = (cap.get("ch1_stats") or {}).get("vpp_v", 0.0)
    loopback_ok = 1.7 <= ch1_vpp <= 2.3

    overall_pass = bool(bist.get("all_passed")) and bool(cal.get("valid")) and loopback_ok

    report = {
        "timestamp_utc": datetime.datetime.now(datetime.timezone.utc).isoformat(),
        "serial_number": serial,
        "board_name": info.get("board_name"),
        "firmware_version": info.get("firmware_version"),
        "overall_pass": overall_pass,
        "bist": bist,
        "calibration": cal,
        "loopback_ch1_vpp": ch1_vpp,
        "loopback_ok": loopback_ok,
    }

    out_path = pathlib.Path(args.out_dir) / f"eol_report_{serial}.json"
    out_path.write_text(json.dumps(report, indent=2), encoding="utf-8")

    rpc(args.url, "app.set_teaching_banner", {
        "step_badge": "PASS" if overall_pass else "FAIL",
        "severity": "tip" if overall_pass else "warning",
        "title": f"EOL Acceptance {'PASSED' if overall_pass else 'FAILED'} — {serial}",
        "message": f"Report written to {out_path} (BIST={bist.get('all_passed')}, CalCRC={cal.get('crc32'):#010x}, CH1={ch1_vpp:.3f} Vpp)",
    })

    print(json.dumps({"serial": serial, "overall_pass": overall_pass, "report": str(out_path)}, indent=2))
    return 0 if overall_pass else 1


if __name__ == "__main__":
    sys.exit(main())
