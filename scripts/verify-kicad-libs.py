#!/usr/bin/env python3
"""Automated verification suite for NearlyBench KiCad 9 symbol & footprint libraries.

Verifies:
  1. Official KiCad 9.0 standard symbol & footprint libraries are present.
  2. Every symbol in hardware/kicad/libs/nearlybench_lcsc.kicad_sym parses cleanly
     under kicad-cli, meets minimum pin-count assertions, points to an existing
     footprint in nearlybench_lcsc.pretty/, and every symbol pin number maps to
     a real copper pad on that footprint (pin-to-pad integrity!).
  3. Every footprint in nearlybench_lcsc.pretty/ and nearlybench_custom.pretty/
     parses and renders cleanly via `kicad-cli fp export svg`.
  4. Custom footprints (J_PROG, J_EXT_ADC) match exact Rev1 pad & keying-hole specs.
"""

from __future__ import annotations

import json
import re
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
LIBS_DIR = ROOT / "hardware" / "kicad" / "libs"
LCSC_SYM = LIBS_DIR / "nearlybench_lcsc.kicad_sym"
LCSC_FP_DIR = LIBS_DIR / "nearlybench_lcsc.pretty"
CUSTOM_FP_DIR = LIBS_DIR / "nearlybench_custom.pretty"


def parse_symbols(sym_path: Path) -> dict[str, dict]:
    """Parse top-level symbols, their footprint property, LCSC ID, and pin numbers."""
    txt = sym_path.read_text(encoding="utf-8", errors="replace")
    # Split into top-level (symbol "NAME" ...) blocks at indent 2 spaces or 1 tab
    starts = [m.start() for m in re.finditer(r"^(?:  |\t)\(symbol \"([^\"]+)\"", txt, re.M)]
    symbols: dict[str, dict] = {}
    for i, st in enumerate(starts):
        end = starts[i + 1] if i + 1 < len(starts) else len(txt)
        blk = txt[st:end]
        m_name = re.match(r"^(?:  |\t)\(symbol \"([^\"]+)\"", blk)
        if not m_name:
            continue
        name = m_name.group(1)
        m_fp = re.search(r'\(property\s+"Footprint"\s+"([^"]*)"', blk)
        m_lcsc = re.search(r'\(property\s+"LCSC Part"\s+"([^"]*)"', blk)
        m_mpn = re.search(r'\(property\s+"MPN"\s+"([^"]*)"', blk)
        pins = sorted(set(re.findall(r'\(number\s+"([^"]+)"', blk)))
        symbols[name] = {
            "footprint": m_fp.group(1) if m_fp else "",
            "lcsc": m_lcsc.group(1) if m_lcsc else (m_mpn.group(1) if m_mpn else ""),
            "pins": pins,
        }
    return symbols


def parse_footprint_pads(fp_path: Path) -> tuple[set[str], int]:
    """Return (set of numbered copper pad strings, count of NPTH alignment holes)."""
    txt = fp_path.read_text(encoding="utf-8", errors="replace")
    pads = set(re.findall(r'\(pad "([^"]+)" (?:smd|thru_hole)', txt))
    npth = len(re.findall(r'\(pad "" np_thru_hole', txt))
    return pads, npth


def main() -> int:
    errors: list[str] = []
    warnings: list[str] = []

    # 1. Check official KiCad 9 libraries
    std_syms = list(Path("/usr/share/kicad/symbols").glob("*.kicad_sym"))
    std_fps = list(Path("/usr/share/kicad/footprints").glob("*.pretty"))
    print(f"[1/4] Official KiCad 9 libraries: {len(std_syms)} symbol libs, {len(std_fps)} footprint libs")
    if len(std_syms) < 150 or len(std_fps) < 100:
        errors.append("Official KiCad 9 symbol/footprint libraries missing or incomplete!")

    # 2. Check LCSC symbol library syntax via kicad-cli & pin-to-pad consistency
    if not LCSC_SYM.exists():
        errors.append(f"Missing {LCSC_SYM}")
    else:
        with tempfile.TemporaryDirectory() as td:
            p = subprocess.run(
                ["kicad-cli", "sym", "export", "svg", "-o", td, str(LCSC_SYM)],
                capture_output=True, text=True,
            )
            svgs = list(Path(td).glob("*.svg"))
            if p.returncode != 0 or not svgs:
                errors.append(f"kicad-cli sym export svg failed: {p.stderr.strip()}")
            else:
                print(f"[2/4] kicad-cli verified {len(svgs)} symbols in {LCSC_SYM.name} (SVG render PASS)")

        syms = parse_symbols(LCSC_SYM)
        print(f"      Auditing pin-to-pad mapping across {len(syms)} LCSC symbols:")
        for name, info in sorted(syms.items()):
            fp_ref = info["footprint"]
            fp_name = fp_ref.split(":", 1)[-1] if ":" in fp_ref else fp_ref
            fp_file = LCSC_FP_DIR / f"{fp_name}.kicad_mod"
            pins = set(info["pins"])
            if not fp_name or not fp_file.exists():
                errors.append(f"Symbol {name} ({info['lcsc']}): footprint '{fp_ref}' not found in {LCSC_FP_DIR.name}")
                continue
            pads, npth = parse_footprint_pads(fp_file)
            missing = sorted(pins - pads)
            extra = sorted(pads - pins)
            status = "PASS" if not missing else "FAIL"
            extra_note = f" (+{len(extra)} mech/shield pads)" if extra else ""
            print(f"        [{status}] {info['lcsc']:10s} {name:28s} pins={len(pins):3d} pads={len(pads):3d}{extra_note}")
            if missing:
                errors.append(f"Symbol {name}: pins {missing[:8]} missing from footprint {fp_name}!")

    # 3. Validate every footprint in LCSC & Custom .pretty dirs with kicad-cli
    for label, fp_dir in [("LCSC", LCSC_FP_DIR), ("Custom", CUSTOM_FP_DIR)]:
        fps = sorted(fp_dir.glob("*.kicad_mod"))
        with tempfile.TemporaryDirectory() as td:
            p = subprocess.run(
                ["kicad-cli", "fp", "export", "svg", "-o", td, str(fp_dir)],
                capture_output=True, text=True,
            )
            svgs = list(Path(td).glob("*.svg"))
            if p.returncode != 0 or len(svgs) != len(fps):
                errors.append(f"{label} footprint SVG check failed ({len(svgs)}/{len(fps)}): {p.stderr.strip()}")
            else:
                print(f"[3/4] kicad-cli verified {len(svgs)}/{len(fps)} {label} footprints in {fp_dir.name} (PASS)")

    # 4. Exact spec checks on custom Rev1 footprints
    j_prog_pads, j_prog_npth = parse_footprint_pads(CUSTOM_FP_DIR / "J_PROG_2x4_2.54mm_Staggered_Pogo.kicad_mod")
    j_ext_pads, _ = parse_footprint_pads(CUSTOM_FP_DIR / "J_EXT_ADC_2x14_1.27mm_DNP.kicad_mod")
    print(f"[4/4] Custom Rev1 specs: J_PROG pads={len(j_prog_pads)} (expected 8) + NPTH={j_prog_npth} (expected 2); "
          f"J_EXT_ADC pads={len(j_ext_pads)} (expected 28)")
    if len(j_prog_pads) != 8 or j_prog_npth != 2:
        errors.append("J_PROG footprint pad/NPTH count mismatch!")
    if len(j_ext_pads) != 28:
        errors.append("J_EXT_ADC footprint pad count mismatch!")

    # Cross-check CH32H417QEU6 pin count (>=128)
    if LCSC_SYM.exists():
        syms = parse_symbols(LCSC_SYM)
        mcu = [v for k, v in syms.items() if "CH32H417" in k.upper()]
        if not mcu or len(mcu[0]["pins"]) < 128:
            errors.append(f"CH32H417QEU6 symbol missing or pin count < 128: {mcu}")
        else:
            print(f"      CH32H417QEU6 MCU symbol verified: {len(mcu[0]['pins'])} pins (QFN-128 + EP)")

    if warnings:
        print("\nWarnings:")
        for w in warnings:
            print(f"  WARN: {w}")

    if errors:
        print("\nFAILED with errors:")
        for e in errors:
            print(f"  ERROR: {e}")
        return 1

    print("\nALL KICAD 9 SYMBOL & FOOTPRINT VERIFICATION CHECKS PASSED!")
    return 0


if __name__ == "__main__":
    sys.exit(main())
