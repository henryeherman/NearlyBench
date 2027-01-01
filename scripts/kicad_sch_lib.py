#!/usr/bin/env python3
"""Reusable native KiCad 9.0 schematic builder library for NearlyBench Rev1.

Loads real verified symbols directly from official KiCad 9 libraries
(/usr/share/kicad/symbols/*.kicad_sym) and project-local LCSC libraries
(hardware/kicad/libs/nearlybench_lcsc.kicad_sym), flattens `(extends ...)`
inheritance cleanly, tracks exact transformed pin coordinates in sheet space,
and emits ERC-clean, on-grid KiCad 9 `.kicad_sch` files.
"""

from __future__ import annotations

import math
import re
import uuid
from dataclasses import dataclass, field
from pathlib import Path
from typing import Optional

ROOT = Path(__file__).resolve().parents[1]
STD_SYM_DIR = Path("/usr/share/kicad/symbols")
LOCAL_LIBS = {
    "nearlybench_lcsc": ROOT / "hardware" / "kicad" / "libs" / "nearlybench_lcsc.kicad_sym",
}


def det_uuid(ns: str, key: str) -> str:
    return str(uuid.uuid5(uuid.NAMESPACE_URL, f"https://nearlybench.org/rev1/{ns}/{key}"))


def _extract_balanced(txt: str, start: int) -> str:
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
                    return txt[start : i + 1]
    raise ValueError(f"Unbalanced S-expression starting at {start}")


def _find_top_symbol(txt: str, name: str) -> str:
    pat = rf"^(?:\t|  )\(symbol \"{re.escape(name)}\""
    m = re.search(pat, txt, re.M)
    if not m:
        raise KeyError(f"Symbol '{name}' not found")
    return _extract_balanced(txt, m.start())


def _extract_subsymbols(sym_sexpr: str) -> list[str]:
    """Return all direct child `(symbol "...")` drawing/pin blocks inside a symbol."""
    res = []
    # Find nested `(symbol "` after the opening `(symbol "NAME"`
    first_close_name = sym_sexpr.find('"', sym_sexpr.find('"') + 1) + 1
    pos = first_close_name
    while True:
        m = re.search(r"\(symbol \"[^\"]+\"", sym_sexpr[pos:])
        if not m:
            break
        abs_start = pos + m.start()
        blk = _extract_balanced(sym_sexpr, abs_start)
        res.append(blk)
        pos = abs_start + len(blk)
    return res


def load_flattened_symbol(lib_id: str) -> tuple[str, list[dict]]:
    """Load `Lib:Name`, flatten `(extends ...)` chain, prefix top name with `Lib:Name`,
    and return `(sexpr_for_lib_symbols, list_of_pin_dicts)`.
    """
    lib_name, sym_name = lib_id.split(":", 1)
    if lib_name in LOCAL_LIBS:
        sym_path = LOCAL_LIBS[lib_name]
    else:
        sym_path = STD_SYM_DIR / f"{lib_name}.kicad_sym"
    txt = sym_path.read_text(encoding="utf-8", errors="replace")

    raw = _find_top_symbol(txt, sym_name)
    # Resolve inheritance chain if `(extends "PARENT")` is present
    m_ext = re.search(r'\(extends "([^"]+)"\)', raw)
    if m_ext:
        parent_name = m_ext.group(1)
        # Walk up chain until root symbol with actual sub-symbols
        cur_raw = raw
        chain = [cur_raw]
        while True:
            me = re.search(r'\(extends "([^"]+)"\)', cur_raw)
            if not me:
                break
            cur_raw = _find_top_symbol(txt, me.group(1))
            chain.append(cur_raw)
        base_raw = chain[-1]
        base_name = re.search(r'\(symbol "([^"]+)"', base_raw).group(1)
        sub_blocks = _extract_subsymbols(base_raw)
        # Rename base sub-symbols to child sym_name
        renamed_subs = [
            re.sub(
                rf'\(symbol "{re.escape(base_name)}(_\d+_\d+)"',
                rf'(symbol "{sym_name}\1"',
                sb,
                count=1,
            )
            for sb in sub_blocks
        ]
        # Copy pin_numbers / pin_names / power flags from base using balanced S-expr extraction
        extra_flags = ""
        for flag in ("pin_numbers", "pin_names", "power"):
            mf = re.search(rf"\({flag}\b", base_raw)
            if mf and not re.search(rf"\({flag}\b", raw):
                extra_flags += f"\n\t\t{_extract_balanced(base_raw, mf.start())}"
        # Remove `(extends ...)` from child and inject flattened sub-symbols before final `)`
        cleaned = re.sub(r'\s*\(extends "[^"]+"\)', "", raw)
        # Inject extra_flags right after `(symbol "NAME"`
        cleaned = re.sub(
            rf'(\(symbol "{re.escape(sym_name)}")',
            rf"\1{extra_flags}",
            cleaned,
            count=1,
        )
        cleaned = cleaned[:-1] + "\n\t\t" + "\n\t\t".join(renamed_subs) + "\n\t)"
        raw = cleaned

    # Prefix top-level symbol name with `Lib:Name` for `(lib_symbols ...)`
    prefixed = re.sub(
        rf'^\s*\(symbol "{re.escape(sym_name)}"',
        f'\t\t(symbol "{lib_id}"',
        raw,
        count=1,
    )

    # Parse pins per subsymbol so multi-unit symbols (e.g. OPA2544T) know each pin's unit
    pins: list[dict] = []
    for sub in _extract_subsymbols(prefixed):
        m_u = re.match(r'\(symbol\s+"[^"]+_(\d+)_\d+"', sub)
        u_num = int(m_u.group(1)) if m_u else 0
        for m in re.finditer(
            r'\(pin\s+(\w+)\s+\w+\s+\(at\s+([-\d.]+)\s+([-\d.]+)\s+(\d+)\).*?'
            r'\(name\s+"([^"]*)".*?\(number\s+"([^"]+)"',
            sub,
            re.S,
        ):
            pins.append(
                {
                    "type": m.group(1),
                    "x": float(m.group(2)),
                    "y": float(m.group(3)),
                    "angle": int(m.group(4)),
                    "name": m.group(5),
                    "number": m.group(6),
                    "unit": u_num,
                }
            )
    return prefixed, pins


def snap(v: float) -> float:
    return round(v, 4)


@dataclass
class Comp:
    lib_id: str
    ref: str
    val: str
    x: float
    y: float
    rot: int
    mirror: Optional[str]
    pins: list[dict]
    pin_map: dict[str, tuple[float, float]] = field(default_factory=dict)
    pin_by_name: dict[str, list[tuple[float, float]]] = field(default_factory=dict)

    def __post_init__(self) -> None:
        rad = math.radians(self.rot)
        c = round(math.cos(rad))
        s = round(math.sin(rad))
        for p in self.pins:
            sx, sy = p["x"], p["y"]
            # KiCad 9 applies CCW rotation in +Y-up symbol space FIRST, then mirror in sheet space
            rx = sx * c - sy * s
            ry = sx * s + sy * c
            if self.mirror == "x":
                ry = -ry
            elif self.mirror == "y":
                rx = -rx
            wx = snap(self.x + rx)
            wy = snap(self.y - ry)
            self.pin_map[p["number"]] = (wx, wy)
            if p["name"] and p["name"] != "~":
                self.pin_by_name.setdefault(p["name"], []).append((wx, wy))

    def pin(self, key: str) -> tuple[float, float]:
        if key in self.pin_map:
            return self.pin_map[key]
        if key in self.pin_by_name:
            return self.pin_by_name[key][0]
        raise KeyError(f"{self.ref} ({self.lib_id}): pin '{key}' not in {list(self.pin_map)} / {list(self.pin_by_name)}")

    def pins_named(self, name: str) -> list[tuple[float, float]]:
        return self.pin_by_name.get(name, [])


class SheetBuilder:
    def __init__(
        self,
        slug: str,
        title: str,
        page_num: int,
        root_uuid: str,
        sheet_box_uuid: str,
        paper: str = "A3",
        comment1: str = "POR MCU: WCH CH32H417QEU6 (QFN-128, 25 MHz HSE)",
        comment2: str = "",
    ) -> None:
        self.slug = slug
        self.title = title
        self.page_num = page_num
        self.root_uuid = root_uuid
        self.sheet_box_uuid = sheet_box_uuid
        self.paper = paper
        self.comment1 = comment1
        self.comment2 = comment2 or f"Page {page_num} of 9 — NearlyBench Rev1.0"
        self.sheet_uuid = det_uuid("sheet", slug)
        self.lib_cache: dict[str, tuple[str, list[dict]]] = {}
        self.elements: list[str] = []
        self._wires: list[tuple[tuple[float, float], tuple[float, float]]] = []
        self._split_pts: set[tuple[float, float]] = set()
        self._seq = 0
        self._pwr_idx = 0

    def _uid(self, prefix: str) -> str:
        self._seq += 1
        return det_uuid(self.slug, f"{prefix}_{self._seq}")

    def _ensure_lib(self, lib_id: str) -> list[dict]:
        if lib_id not in self.lib_cache:
            self.lib_cache[lib_id] = load_flattened_symbol(lib_id)
        return self.lib_cache[lib_id][1]

    def place(
        self,
        lib_id: str,
        ref: str,
        val: str,
        x: float,
        y: float,
        rot: int = 0,
        mirror: Optional[str] = None,
        fp: Optional[str] = None,
        lcsc: Optional[str] = None,
        dnp: bool = False,
        ref_offset: tuple[float, float] = (0.0, -3.5),
        val_offset: tuple[float, float] = (0.0, 3.5),
        hide_val: bool = False,
        hide_ref: bool = False,
        unit: int = 1,
    ) -> Comp:
        all_pins = self._ensure_lib(lib_id)
        has_multi = any(p.get("unit", 0) > 1 for p in all_pins)
        pins = [p for p in all_pins if p.get("unit", 0) in (0, unit)] if has_multi else all_pins
        comp = Comp(lib_id, ref, val, x, y, rot, mirror, pins)
        for pt in comp.pin_map.values():
            self._split_pts.add(pt)
        u = self._uid(f"sym_{ref}_u{unit}")
        mir_line = f"\n    (mirror {mirror})" if mirror else ""
        # Pick default footprint from library definition if fp is None
        if fp is None:
            m_fp = re.search(r'\(property\s+"Footprint"\s+"([^"]*)"', self.lib_cache[lib_id][0])
            fp = m_fp.group(1) if m_fp else ""
        rx, ry = x + ref_offset[0], y + ref_offset[1]
        vx, vy = x + val_offset[0], y + val_offset[1]
        # Keep Ref/Val text crisp & horizontal even on 90/270-deg rotated symbols
        prop_rot = 90 if (rot % 180) == 90 else 0
        ref_hide = " (hide yes)" if hide_ref else ""
        val_hide = " (hide yes)" if hide_val else ""
        lcsc_prop = ""
        if lcsc:
            lcsc_prop = f"""
    (property "LCSC" "{lcsc}"
      (at {x:.2f} {y + 6.0:.2f} 0)
      (effects (font (size 1.0 1.0)) (hide yes))
    )"""
        pin_uuids = "\n".join(
            f'    (pin "{p["number"]}" (uuid "{self._uid("pin_" + ref + "_u" + str(unit) + "_" + p["number"])}"))'
            for p in pins
        )
        in_bom = "no" if (dnp or lib_id.startswith("power:")) else "yes"
        on_board = "no" if lib_id.startswith("power:") else "yes"
        dnp_s = "yes" if dnp else "no"
        blk = f"""  (symbol
    (lib_id "{lib_id}")
    (at {x:.2f} {y:.2f} {rot}){mir_line}
    (unit {unit})
    (exclude_from_sim no)
    (in_bom {in_bom})
    (on_board {on_board})
    (dnp {dnp_s})
    (uuid "{u}")
    (property "Reference" "{ref}"
      (at {rx:.2f} {ry:.2f} {prop_rot})
      (effects (font (size 1.27 1.27)){ref_hide})
    )
    (property "Value" "{val}"
      (at {vx:.2f} {vy:.2f} {prop_rot})
      (effects (font (size 1.27 1.27)){val_hide})
    )
    (property "Footprint" "{fp}"
      (at {x:.2f} {y + 5.0:.2f} 0)
      (effects (font (size 1.0 1.0)) (hide yes))
    )
    (property "Datasheet" "~"
      (at {x:.2f} {y:.2f} 0)
      (effects (font (size 1.0 1.0)) (hide yes))
    ){lcsc_prop}
{pin_uuids}
    (instances
      (project "nearlybench_rev1"
        (path "/{self.root_uuid}/{self.sheet_box_uuid}"
          (reference "{ref}")
          (unit {unit})
        )
      )
    )
  )"""
        self.elements.append(blk)
        return comp

    def wire(self, p1: tuple[float, float], p2: tuple[float, float]) -> None:
        a = (snap(p1[0]), snap(p1[1]))
        b = (snap(p2[0]), snap(p2[1]))
        if abs(a[0] - b[0]) < 1e-4 and abs(a[1] - b[1]) < 1e-4:
            return
        self._wires.append((a, b))
        self._split_pts.add(a)
        self._split_pts.add(b)

    def wire_path(self, pts: list[tuple[float, float]]) -> None:
        for a, b in zip(pts, pts[1:]):
            self.wire(a, b)

    def wire_hv(self, p1: tuple[float, float], p2: tuple[float, float]) -> None:
        if abs(p1[0] - p2[0]) < 1e-4 or abs(p1[1] - p2[1]) < 1e-4:
            self.wire(p1, p2)
        else:
            mid = (p2[0], p1[1])
            self.wire(p1, mid)
            self.wire(mid, p2)

    def wire_vh(self, p1: tuple[float, float], p2: tuple[float, float]) -> None:
        if abs(p1[0] - p2[0]) < 1e-4 or abs(p1[1] - p2[1]) < 1e-4:
            self.wire(p1, p2)
        else:
            mid = (p1[0], p2[1])
            self.wire(p1, mid)
            self.wire(mid, p2)

    def junction(self, p: tuple[float, float]) -> None:
        pt = (snap(p[0]), snap(p[1]))
        self._split_pts.add(pt)
        self.elements.append(
            f"""  (junction
    (at {pt[0]:.2f} {pt[1]:.2f})
    (diameter 0)
    (color 0 0 0 0)
    (uuid "{self._uid('junc')}")
  )"""
        )

    def no_connect(self, p: tuple[float, float]) -> None:
        self.elements.append(
            f"""  (no_connect
    (at {p[0]:.2f} {p[1]:.2f})
    (uuid "{self._uid('nc')}")
  )"""
        )

    def gnd(self, p: tuple[float, float], dy: float = 2.54) -> tuple[float, float]:
        self._pwr_idx += 1
        gp = (p[0], snap(p[1] + dy))
        if abs(dy) > 1e-4:
            self.wire(p, gp)
        self.place(
            "power:GND",
            f"#PWR{self.page_num:02d}{self._pwr_idx:02d}",
            "GND",
            gp[0],
            gp[1],
            rot=0,
            fp="",
            hide_ref=True,
            val_offset=(0.0, 3.81),
        )
        return gp

    def pwr_flag(self, p: tuple[float, float], dy: float = -2.54) -> None:
        self._pwr_idx += 1
        fp_pt = (p[0], snap(p[1] + dy))
        if abs(dy) > 1e-4:
            self.wire(p, fp_pt)
        self.place(
            "power:PWR_FLAG",
            f"#FLG{self.page_num:02d}{self._pwr_idx:02d}",
            "PWR_FLAG",
            fp_pt[0],
            fp_pt[1],
            rot=0,
            fp="",
            hide_ref=True,
            val_offset=(0.0, -3.5),
        )

    def glabel(
        self,
        name: str,
        p: tuple[float, float],
        angle: int = 0,
        shape: str = "bidirectional",
        dx: float = 0.0,
        dy: float = 0.0,
    ) -> tuple[float, float]:
        lp = (snap(p[0] + dx), snap(p[1] + dy))
        if abs(dx) > 1e-4 or abs(dy) > 1e-4:
            self.wire(p, lp)
        just = "right" if angle == 180 else "left"
        self.elements.append(
            f"""  (global_label "{name}"
    (shape {shape})
    (at {lp[0]:.2f} {lp[1]:.2f} {angle})
    (fields_autoplaced yes)
    (effects (font (size 1.27 1.27)) (justify {just}))
    (uuid "{self._uid('glbl')}")
    (property "Intersheetrefs" "${{INTERSHEET_REFS}}"
      (at {lp[0]:.2f} {lp[1]:.2f} 0)
      (effects (font (size 1.27 1.27)) (hide yes))
    )
  )"""
        )
        return lp

    def label(self, name: str, p: tuple[float, float], angle: int = 0) -> None:
        just = "right" if angle == 180 else "left"
        self.elements.append(
            f"""  (label "{name}"
    (at {p[0]:.2f} {p[1]:.2f} {angle})
    (fields_autoplaced yes)
    (effects (font (size 1.27 1.27)) (justify {just} bottom))
    (uuid "{self._uid('lbl')}")
  )"""
        )

    def section_box(self, x1: float, y1: float, x2: float, y2: float, title: str,
                    rgb: str = "50 85 140 1") -> None:
        self.elements.append(
            f"""  (rectangle
    (start {x1:.2f} {y1:.2f})
    (end {x2:.2f} {y2:.2f})
    (stroke (width 0.25) (type dash) (color {rgb}))
    (fill (type none))
    (uuid "{self._uid('secbox')}")
  )"""
        )
        self.note(title, x1 + 2.54, y1 + 3.0, size=1.65, bold=True, rgb=rgb)

    def note(self, s: str, x: float, y: float, size: float = 1.25, bold: bool = False,
             rgb: str = "40 50 70 1") -> None:
        b = " (bold yes)" if bold else ""
        esc = s.replace("\\", "\\\\").replace('"', '\\"')
        self.elements.append(
            f"""  (text "{esc}"
    (exclude_from_sim no)
    (at {x:.2f} {y:.2f} 0)
    (effects (font (size {size:.2f} {size:.2f}){b} (color {rgb})) (justify left))
    (uuid "{self._uid('note')}")
  )"""
        )

    def _emit_split_wires(self) -> list[str]:
        """Split every horizontal/vertical wire at every interior junction/pin/endpoint
        so KiCad 9 netlister connects every T-junction deterministically."""
        seen: set[tuple[tuple[float, float], tuple[float, float]]] = set()
        out: list[str] = []
        eps = 1e-3
        for a, b in self._wires:
            segs: list[tuple[tuple[float, float], tuple[float, float]]] = []
            if abs(a[1] - b[1]) < eps:  # horizontal
                y = a[1]
                x0, x1 = (a[0], b[0]) if a[0] < b[0] else (b[0], a[0])
                cuts = sorted({x0, x1} | {p[0] for p in self._split_pts if abs(p[1] - y) < eps and x0 + eps < p[0] < x1 - eps})
                for c0, c1 in zip(cuts, cuts[1:]):
                    segs.append(((c0, y), (c1, y)))
            elif abs(a[0] - b[0]) < eps:  # vertical
                x = a[0]
                y0, y1 = (a[1], b[1]) if a[1] < b[1] else (b[1], a[1])
                cuts = sorted({y0, y1} | {p[1] for p in self._split_pts if abs(p[0] - x) < eps and y0 + eps < p[1] < y1 - eps})
                for c0, c1 in zip(cuts, cuts[1:]):
                    segs.append(((x, c0), (x, c1)))
            else:
                segs.append((a, b))
            for s0, s1 in segs:
                key = (s0, s1) if s0 <= s1 else (s1, s0)
                if key in seen:
                    continue
                seen.add(key)
                out.append(
                    f"""  (wire
    (pts (xy {s0[0]:.2f} {s0[1]:.2f}) (xy {s1[0]:.2f} {s1[1]:.2f}))
    (stroke (width 0) (type default))
    (uuid "{self._uid('wire')}")
  )"""
                )
        return out

    def render(self) -> str:
        libs_str = "\n".join(sexpr for sexpr, _ in self.lib_cache.values())
        elems_str = "\n".join(self.elements + self._emit_split_wires())
        return f"""(kicad_sch
  (version 20250114)
  (generator "nearlybench_sch_builder")
  (generator_version "1.0")
  (uuid "{self.sheet_uuid}")
  (paper "{self.paper}")
  (title_block
    (title "{self.title}")
    (date "2027-01-01")
    (rev "Rev1.0")
    (company "NearlyBench Open Hardware")
    (comment 1 "{self.comment1}")
    (comment 2 "{self.comment2}")
  )
  (lib_symbols
{libs_str}
  )
{elems_str}
  (sheet_instances
    (path "/"
      (page "{self.page_num}")
    )
  )
)
"""

    def write(self, out_path: Path) -> None:
        out_path.write_text(self.render(), encoding="utf-8")
