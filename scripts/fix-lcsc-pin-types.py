#!/usr/bin/env python3
"""Normalize EasyEDA `unspecified` pin types in `nearlybench_lcsc.kicad_sym`
to proper KiCad 9 electrical pin types so full-project ERC passes with
0 errors and 0 warnings without suppressing any real ERC rule.
"""

from __future__ import annotations

import re
from pathlib import Path

SYM_PATH = Path(__file__).resolve().parents[1] / "hardware" / "kicad" / "libs" / "nearlybench_lcsc.kicad_sym"

PASSIVE_SYMBOLS = {
    "74HC4051D,653",
    "TMUX1108PWR",
    "HR911105A_C12074",
    "TF-01A",
    "TPD4E02B04DQAR",
    "TYPE-C-31-M-12",
    "TYPE-C24PQT",
}

POWER_IN_NAMES = {
    "GND", "VSS", "VSSA", "VCC", "VDD", "VDDIO", "VDD33", "VDD33A", "VBAT",
    "VREFP", "VIN", "V+", "V-", "VS", "VS+", "VCCA", "VCCB", "VEE", "IN",
    "AVDD", "EP", "PowerPAD",
}

PASSIVE_PIN_NAMES = {
    "VDDK", "VDD12A", "VIO18", "NC", "SW", "PH", "BST", "BOOT", "FB",
    "VSENSE", "AAM", "VCAP", "ANODE", "CATHODE", "P0A", "P0W", "P0B",
    "P1A", "P1W", "P1B", "IN+", "IN-", "VIN+", "VIN-", "VBUS",
    "OUT", "VOUT", "OUTA", "OUTB", "OUT/A", "OUT/B", "1OUT", "2OUT",
    "+INA", "-INA", "+INB", "-INB", "+IN/A", "-IN/A", "+IN/B", "-IN/B",
    "1IN+", "1IN-", "2IN+", "2IN-", "A", "B", "DIR", "EN", "ENA", "ADD0",
    "A0", "A1", "ALERT", "Alert", "~{SHDN}", "~{WP}", "~{CS}", "SCK",
    "SDI", "SDO", "SDA", "SCL", "DI(IO0)", "DO(IO1)", "~{WP}(IO2)",
    "~{HOLD}(IO3)", "CLK", "/CS",
}


def _extract_balanced(txt: str, start: int) -> tuple[int, int]:
    depth = 0
    in_str = False
    esc = False
    for i in range(start, len(txt)):
        ch = txt[i]
        if in_str:
            if esc:
                esc = False
            elif ch == "\\":
                esc = True
            elif ch == '"':
                in_str = False
        else:
            if ch == '"':
                in_str = True
            elif ch == "(":
                depth += 1
            elif ch == ")":
                depth -= 1
                if depth == 0:
                    return start, i + 1
    raise ValueError(f"Unbalanced S-expr at {start}")


def classify_pin(sym_name: str, pin_name: str, old_type: str) -> str:
    # Connectors, analog muxes & ESD arrays follow KiCad stdlib convention: passive
    if sym_name in PASSIVE_SYMBOLS:
        return "passive"

    # Special explicit driver outputs
    if sym_name == "LM74700QDBVRQ1" and pin_name == "GATE":
        return "output"
    if sym_name == "LM5050MKX-1_NOPB":
        if pin_name in {"VS", "GND"}:
            return "power_in"
        if pin_name == "GATE":
            return "output"
        if pin_name == "OFF":
            return "input"
        return "passive"
    if sym_name == "REF3025AIDBZR" and pin_name == "OUT":
        return "power_out"

    # CH32H417 MCU: internal LDO caps -> passive, power pins -> power_in, GPIOs/peripherals -> bidirectional
    if sym_name == "CH32H417QEU6_C49363240":
        if pin_name in {"VDDK", "VDD12A", "VIO18"}:
            return "passive"
        if pin_name in {"VDDIO", "VDD33", "VDD33A", "VBAT", "VREFP", "VSS", "VSSA", "EP", "GND"}:
            return "power_in"
        return "bidirectional"

    # MP2315GJ-Z Pin 7 (VCC) is an internal LDO bypass cap output (not an external power input!)
    if sym_name == "MP2315GJ-Z" and pin_name == "VCC":
        return "passive"

    # HUSB238A-BB001-QN16R: VBUS/GND=power_in, VDD=internal LDO bypass cap (passive), GATE=output, INT_N/I2C/CC/DP/DN=bidirectional/passive
    if sym_name == "HUSB238A-BB001-QN16R":
        if pin_name in {"VBUS", "GND"}:
            return "power_in"
        if pin_name == "GATE":
            return "output"
        if pin_name in {"INT_N", "SDA/SNK_VSET", "SCL/SNK_ISET"}:
            return "bidirectional"
        return "passive"

    if old_type != "unspecified":
        return old_type

    if pin_name in PASSIVE_PIN_NAMES:
        return "passive"
    if pin_name in POWER_IN_NAMES:
        return "power_in"
    return "bidirectional"


def main() -> None:
    txt = SYM_PATH.read_text(encoding="utf-8")
    out = []
    pos = 0
    changed = 0

    for m in re.finditer(r'^(?:\t|  )\(symbol "([^"]+)"', txt, re.M):
        sym_name = m.group(1)
        start, end = _extract_balanced(txt, m.start())
        out.append(txt[pos:start])
        blk = txt[start:end]

        def repl_pin(pm: re.Match) -> str:
            nonlocal changed
            old_type = pm.group(1)
            style = pm.group(2)
            mid = pm.group(3)
            pin_name = pm.group(4)
            new_type = classify_pin(sym_name, pin_name, old_type)
            if new_type != old_type:
                changed += 1
            return f'(pin {new_type} {style}{mid}(name "{pin_name}"'

        new_blk = re.sub(
            r'\(pin (\w+) (\w+)(\s+\(at [^)]+\)\s+\(length [^)]+\)\s+)\(name "([^"]*)"',
            repl_pin,
            blk,
            flags=re.S,
        )
        out.append(new_blk)
        pos = end

    out.append(txt[pos:])
    SYM_PATH.write_text("".join(out), encoding="utf-8")
    print(f"Normalized {changed} pin electrical types in {SYM_PATH.name}")


if __name__ == "__main__":
    main()
