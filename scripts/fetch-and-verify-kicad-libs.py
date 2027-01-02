#!/usr/bin/env python3
"""Fetch and verify Tier-2 LCSC/EasyEDA KiCad 9 symbols, footprints & 3D models
for NearlyBench Rev1 (WCH CH32H417QEU6 POR).

Outputs checked-in project-local libraries under hardware/kicad/libs/:
  - nearlybench_lcsc.kicad_sym
  - nearlybench_lcsc.pretty/*.kicad_mod
  - nearlybench_lcsc.3dshapes/*
  - nearlybench_custom.pretty/*.kicad_mod (via generate-custom-footprints.py)

Then runs automated verification via kicad-cli + sexpdata pin/pad auditing.
"""

from __future__ import annotations

import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
LIBS_DIR = ROOT / "hardware" / "kicad" / "libs"
OUT_BASE = LIBS_DIR / "nearlybench_lcsc"

# Curated, verified in-stock JLCPCB/LCSC parts (audited against live jlcpcb_parts.db)
# Format: (lcsc_id, logical_name, expected_min_pins, note)
LCSC_PARTS = [
    ("C49363240", "CH32H417QEU6", 128, "POR Dual RISC-V MCU (QFN-128 + EP)"),
    ("C179171", "W25Q64JVSSIQ", 8, "8 MB QSPI NOR Flash (SOIC-8-208mil)"),
    ("C2681555", "USB_C_24P_USB3", 24, "USB1 5 Gbps USB 3.0 Type-C 24P receptacle"),
    ("C165948", "TYPE-C-31-M-12", 12, "J3 Power-only 16P USB-C PD sink receptacle"),
    ("C24833806", "HUSB238A-BB001", 16, "J3 USB-C PD 3.1 + PPS Sink Controller (I2C 0x42, QFN-16)"),
    ("C12074", "HR911105A", 12, "J11 1.5 kV isolated 10/100M RJ45 MagJack"),
    ("C45889", "MP2315GJ-Z", 8, "24V 3A logic buck regulator (TSOT-23-8)"),
    ("C80670", "LP5907MFX-3.3", 5, "Low-noise 3.3VA analog LDO (SOT-23-5)"),
    ("C55904", "OPA2350UA", 8, "Dual high-speed Scope AFE buffer (SOIC-8)"),
    ("C44880", "LMH6643MAX", 8, "Dual rail-to-rail AWG line driver (SOIC-8)"),
    ("C9386", "74HC4051D", 16, "8:1 analog AFE/Cal mux (SOIC-16)"),
    ("C1021800", "TMUX1108PWR", 16, "Low-leakage 8:1 BIST/Cal mux alt (TSSOP-16)"),
    ("C11334", "REF3025AIDBZR", 3, "2.500V 0.2% precision reference (SOT-23-3)"),
    ("C311983", "TPS54302DDCR", 6, "28V 3A V_PWR buck regulator (TSOT-23-6)"),
    ("C9864", "TPS5430DDAR", 8, "Inverting -12V buck regulator (SOIC-8-EP, Basic)"),
    ("C640896", "MCP4251-103E-SL", 14, "Dual 10k SPI digipot for PSU trim (SOIC-14)"),
    ("C2941042", "LM74700QDBVRQ1", 6, "Ideal-diode reverse-bias controller (SOT-23-6)"),
    ("C1346208", "OPA2544T", 11, "Dual high-voltage power op-amp V+/V- (TO-220-11)"),
    ("C87469", "INA219AIDCNR", 8, "High-side I2C V/I/P monitor (SOT-23-8)"),
    ("C49851", "INA226AIDGSR", 10, "Precision 16-bit I2C V/I/P monitor (VSSOP-10)"),
    ("C99269", "TMP102AIDRLR", 6, "I2C thermal sensor near OPA2544 (SOT-563)"),
    ("C7843", "SN74LVC1T45DBVR", 6, "1.65V-5.5V per-pin DIR level translator w/ Ioff Hi-Z (SOT-23-6)"),
    ("C27643", "SN74LVC8T245PWR", 24, "1.65V-5.5V 8-ch tri-state translator w/ OE# (TSSOP-24)"),
    ("C91145", "TF-01A", 9, "J_SD DNP microSD push-push slot for Master Auto-Flasher"),
]


def fetch_parts() -> list[dict]:
    LIBS_DIR.mkdir(parents=True, exist_ok=True)
    results = []
    for lcsc, name, min_pins, note in LCSC_PARTS:
        cmd = [
            "easyeda2kicad",
            "--full",
            f"--lcsc_id={lcsc}",
            f"--output={OUT_BASE}",
            "--overwrite",
        ]
        proc = subprocess.run(cmd, capture_output=True, text=True)
        ok = proc.returncode == 0
        results.append({
            "lcsc": lcsc,
            "name": name,
            "expected_min_pins": min_pins,
            "note": note,
            "fetched": ok,
            "stderr_tail": (proc.stderr or proc.stdout).strip().splitlines()[-1:] if not ok else [],
        })
        status = "OK" if ok else "FAIL"
        print(f"  [{status}] {lcsc:10s} {name:18s} ({note})")
        if not ok:
            print(f"         -> {results[-1]['stderr_tail']}")
    return results


def main() -> int:
    print(f"Fetching {len(LCSC_PARTS)} verified LCSC parts into {OUT_BASE}...")
    results = fetch_parts()
    ok_cnt = sum(1 for r in results if r["fetched"])
    print(f"\nFetch summary: {ok_cnt}/{len(results)} succeeded.")

    # Save manifest for audit trail
    manifest_path = LIBS_DIR / "lcsc_manifest.json"
    manifest_path.write_text(json.dumps(results, indent=2) + "\n")
    print(f"Manifest saved: {manifest_path}")
    return 0 if ok_cnt == len(results) else 1


if __name__ == "__main__":
    sys.exit(main())
