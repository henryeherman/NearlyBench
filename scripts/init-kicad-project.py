#!/usr/bin/env python3
"""Scaffold the native KiCad 9.0 hierarchical project for NearlyBench Rev1
(WCH CH32H417QEU6 POR) under hardware/kicad/nearlybench_rev1/.

Creates:
  - nearlybench_rev1.kicad_pro  (4-layer net classes: USBSS_90R, ETH_100R, PWR_3A, HV_ISO_1500V, ANALOG_LOW_NOISE)
  - sym-lib-table & fp-lib-table (auto-resolving ../libs/nearlybench_lcsc & nearlybench_custom)
  - nearlybench_rev1.kicad_sch  (root schematic referencing all 8 hierarchical sub-sheets)
  - 01_power_pd_and_rails.kicad_sch .. 08_ext_adc_uhsif_dnp.kicad_sch (clean titled A3/A4 sheets)
  - nearlybench_rev1.kicad_pcb  (4-layer 140x95 mm Edge.Cuts starter board for KiCad 9 / MCP)
"""

from __future__ import annotations

import json
import uuid
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
PROJ_DIR = ROOT / "hardware" / "kicad" / "nearlybench_rev1"

SHEETS = [
    ("01_power_pd_and_rails", "01 - USB-C PD Sink, Soft-Start & Logic/Analog Power Rails"),
    ("02_mcu_clocks_qspi_sd", "02 - CH32H417QEU6 MCU, 25MHz HSE, W25Q64 QSPI, J_PROG & J_SD (DNP)"),
    ("03_usb3_and_eth_1500v", "03 - USB 3.0 SuperSpeed (90R) & 1.5kV Isolated 100M Ethernet (J11)"),
    ("04_scope_afe_and_bist_mux", "04 - Dual Scope AFE (OPA2350), REF3025 & 8:1 BIST/Cal Mux + PA8 Step"),
    ("05_awg_and_dmm", "05 - Dual AWG (LMH6643, 50R >=1W) & +-30V Protected DMM + 3-Decade Cal"),
    ("06_prog_psu_and_thermal", "06 - V_PWR (LM74700 Ideal Diode), +-10V OPA2544, INA219/226, TMP102 & Pulse Loads"),
    ("07_protected_dio_and_dap", "07 - Protected DIO 0-7 (1.8-5.0V), Switchable 4.7k PU/100k PD & Rear 2x6"),
    ("08_ext_adc_uhsif_dnp", "08 - Rev2 16-bit UHSIF External ADC Header (J_EXT_ADC 50-mil 2x14 DNP)"),
]


def deterministic_uuid(key: str) -> str:
    return str(uuid.uuid5(uuid.NAMESPACE_URL, f"https://nearlybench.org/rev1/{key}"))


def make_kicad_pro() -> dict:
    return {
        "board": {
            "3dviewports": [],
            "design_settings": {
                "defaults": {
                    "board_outline_line_width": 0.1,
                    "copper_line_width": 0.2,
                    "copper_text_size_h": 1.5,
                    "copper_text_size_v": 1.5,
                    "copper_text_thickness": 0.3,
                    "other_line_width": 0.15,
                    "silk_line_width": 0.12,
                    "silk_text_size_h": 1.0,
                    "silk_text_size_v": 1.0,
                    "silk_text_thickness": 0.15,
                },
                "rules": {
                    "min_clearance": 0.127,
                    "min_copper_edge_clearance": 0.3,
                    "min_hole_clearance": 0.25,
                    "min_hole_to_hole": 0.25,
                    "min_microvia_diameter": 0.2,
                    "min_microvia_drill": 0.1,
                    "min_silk_clearance": 0.1,
                    "min_through_hole_diameter": 0.3,
                    "min_track_width": 0.127,
                    "min_via_annular_width": 0.1,
                    "min_via_diameter": 0.45,
                },
            },
            "layer_presets": [],
        },
        "meta": {"filename": "nearlybench_rev1.kicad_pro", "version": 3},
        "net_settings": {
            "classes": [
                {
                    "bus_width": 12,
                    "clearance": 0.15,
                    "diff_pair_gap": 0.15,
                    "diff_pair_via_gap": 0.25,
                    "diff_pair_width": 0.15,
                    "line_style": 0,
                    "microvia_diameter": 0.3,
                    "microvia_drill": 0.1,
                    "name": "Default",
                    "pcb_color": "rgba(0, 0, 0, 0.000)",
                    "schematic_color": "rgba(0, 0, 0, 0.000)",
                    "track_width": 0.2,
                    "via_diameter": 0.5,
                    "via_drill": 0.3,
                    "wire_width": 6,
                },
                {
                    "clearance": 0.15,
                    "diff_pair_gap": 0.15,
                    "diff_pair_via_gap": 0.25,
                    "diff_pair_width": 0.22,
                    "name": "USBSS_90R",
                    "track_width": 0.22,
                    "via_diameter": 0.45,
                    "via_drill": 0.25,
                },
                {
                    "clearance": 0.15,
                    "diff_pair_gap": 0.2,
                    "diff_pair_via_gap": 0.25,
                    "diff_pair_width": 0.18,
                    "name": "ETH_100R",
                    "track_width": 0.18,
                    "via_diameter": 0.5,
                    "via_drill": 0.3,
                },
                {
                    "clearance": 0.2,
                    "name": "PWR_3A",
                    "track_width": 0.8,
                    "via_diameter": 0.7,
                    "via_drill": 0.35,
                },
                {
                    "clearance": 2.5,
                    "name": "HV_ISO_1500V",
                    "track_width": 0.3,
                    "via_diameter": 0.6,
                    "via_drill": 0.3,
                },
                {
                    "clearance": 0.25,
                    "name": "ANALOG_LOW_NOISE",
                    "track_width": 0.25,
                    "via_diameter": 0.5,
                    "via_drill": 0.3,
                },
            ],
            "meta": {"version": 4},
        },
        "schematic": {
            "drawing": {
                "default_line_thickness": 6.0,
                "default_text_size": 50.0,
                "pin_symbol_size": 25.0,
            },
            "meta": {"version": 1},
        },
        "text_variables": {
            "BOARD_REV": "Rev1.0",
            "MCU_POR": "WCH CH32H417QEU6 (QFN-128)",
            "TARGET_BOM": "$30.30 @ Qty 25 (JLCPCB)",
        },
    }


def write_lib_tables() -> None:
    sym_table = """(sym_lib_table
  (version 7)
  (lib (name "nearlybench_lcsc")(type "KiCad")(uri "${KIPRJMOD}/../libs/nearlybench_lcsc.kicad_sym")(options "")(descr "Verified LCSC/JLCPCB symbols for NearlyBench Rev1 (CH32H417QEU6 POR)"))
)
"""
    fp_table = """(fp_lib_table
  (version 7)
  (lib (name "nearlybench_lcsc")(type "KiCad")(uri "${KIPRJMOD}/../libs/nearlybench_lcsc.pretty")(options "")(descr "Verified LCSC/JLCPCB footprints for NearlyBench Rev1"))
  (lib (name "nearlybench_custom")(type "KiCad")(uri "${KIPRJMOD}/../libs/nearlybench_custom.pretty")(options "")(descr "Custom verified Rev1 footprints (J_PROG staggered pogo, J_EXT_ADC 50-mil DNP)"))
)
"""
    (PROJ_DIR / "sym-lib-table").write_text(sym_table)
    (PROJ_DIR / "fp-lib-table").write_text(fp_table)


def write_subsheet(slug: str, title: str, page_num: int) -> None:
    u = deterministic_uuid(f"sheet:{slug}")
    sch = f"""(kicad_sch
  (version 20250114)
  (generator "nearlybench_scaffold")
  (generator_version "1.0")
  (uuid "{u}")
  (paper "A3")
  (title_block
    (title "{title}")
    (date "2027-01-01")
    (rev "Rev1.0")
    (company "NearlyBench Open Hardware")
    (comment 1 "POR MCU: WCH CH32H417QEU6 (QFN-128, 25MHz HSE)")
    (comment 2 "Sheet {page_num} of {len(SHEETS) + 1} - Ready for KiCad 9 / KiCAD-MCP-Server schematic capture")
  )
  (lib_symbols)
  (sheet_instances
    (path "/"
      (page "{page_num}")
    )
  )
)
"""
    (PROJ_DIR / f"{slug}.kicad_sch").write_text(sch)


def write_root_schematic() -> None:
    root_uuid = deterministic_uuid("root")
    sheet_blocks = []
    # Arrange 8 hierarchical sheet boxes cleanly in a 2x4 grid on A3 (420x297 mm)
    for idx, (slug, title) in enumerate(SHEETS):
        col = idx % 2
        row = idx // 2
        x = 35.56 + col * 182.88
        y = 35.56 + row * 58.42
        w = 162.56
        h = 43.18
        su = deterministic_uuid(f"sheet_box:{slug}")
        page_num = idx + 2
        sheet_blocks.append(
            f"""  (sheet
    (at {x:.2f} {y:.2f})
    (size {w:.2f} {h:.2f})
    (exclude_from_sim no)
    (in_bom yes)
    (on_board yes)
    (dnp no)
    (fields_autoplaced yes)
    (stroke (width 0.1524) (type solid))
    (fill (color 245 248 255 1.0000))
    (uuid "{su}")
    (property "Sheetname" "{title}"
      (at {x:.2f} {y - 1.5:.2f} 0)
      (effects (font (size 1.778 1.778) bold) (justify left bottom))
    )
    (property "Sheetfile" "{slug}.kicad_sch"
      (at {x:.2f} {y + h + 2.0:.2f} 0)
      (effects (font (size 1.27 1.27)) (justify left top))
    )
    (instances
      (project "nearlybench_rev1"
        (path "/{root_uuid}/{su}"
          (page "{page_num}")
        )
      )
    )
  )"""
        )

    sch = f"""(kicad_sch
  (version 20250114)
  (generator "nearlybench_scaffold")
  (generator_version "1.0")
  (uuid "{root_uuid}")
  (paper "A3")
  (title_block
    (title "NearlyBench Rev1 - Top-Level Hierarchical Architecture")
    (date "2027-01-01")
    (rev "Rev1.0")
    (company "NearlyBench Open Hardware")
    (comment 1 "POR MCU: WCH CH32H417QEU6 (QFN-128) | 25 MHz HSE | ~$30.30 Qty 25 BOM")
    (comment 2 "1.5 kVrms Isolated 100M Ethernet (J11) + 5 Gbps USBSS (USB1) + USB-C PD (J3)")
    (comment 3 "DNP Service/Expansion: J_PROG (2x4 2.54mm), J_SD (SPI3 microSD), J_EXT_ADC (50-mil 2x14 UHSIF)")
  )
  (lib_symbols)
{chr(10).join(sheet_blocks)}
  (sheet_instances
    (path "/"
      (page "1")
    )
  )
)
"""
    (PROJ_DIR / "nearlybench_rev1.kicad_sch").write_text(sch)


def write_starter_pcb() -> None:
    """Create a clean 4-layer 140x95 mm starter PCB (Edge.Cuts) for Rev1."""
    pcb = """(kicad_pcb
  (version 20241229)
  (generator "nearlybench_scaffold")
  (generator_version "1.0")
  (general
    (thickness 1.6)
    (legacy_teardrops no)
  )
  (paper "A3")
  (title_block
    (title "NearlyBench Rev1 - 4-Layer PCB (140 x 95 mm)")
    (date "2027-01-01")
    (rev "Rev1.0")
    (company "NearlyBench Open Hardware")
  )
  (layers
    (0 "F.Cu" signal)
    (1 "In1.Cu" power "GND")
    (2 "In2.Cu" power "PWR")
    (31 "B.Cu" signal)
    (32 "B.Adhes" user "B.Adhesive")
    (33 "F.Adhes" user "F.Adhesive")
    (34 "B.Paste" user)
    (35 "F.Paste" user)
    (36 "B.SilkS" user "B.Silkscreen")
    (37 "F.SilkS" user "F.Silkscreen")
    (38 "B.Mask" user)
    (39 "F.Mask" user)
    (44 "Edge.Cuts" user)
    (45 "Margin" user)
    (46 "B.CrtYd" user "B.Courtyard")
    (47 "F.CrtYd" user "F.Courtyard")
    (48 "B.Fab" user)
    (49 "F.Fab" user)
  )
  (setup
    (stackup
      (layer "F.SilkS" (type "Top Silk Screen"))
      (layer "F.Paste" (type "Top Solder Paste"))
      (layer "F.Mask" (type "Top Solder Mask") (thickness 0.01))
      (layer "F.Cu" (type "copper") (thickness 0.035))
      (layer "dielectric 1" (type "prepreg") (thickness 0.2104) (material "FR4") (epsilon_r 4.6) (loss_tangent 0.02))
      (layer "In1.Cu" (type "copper") (thickness 0.0152))
      (layer "dielectric 2" (type "core") (thickness 1.065) (material "FR4") (epsilon_r 4.6) (loss_tangent 0.02))
      (layer "In2.Cu" (type "copper") (thickness 0.0152))
      (layer "dielectric 3" (type "prepreg") (thickness 0.2104) (material "FR4") (epsilon_r 4.6) (loss_tangent 0.02))
      (layer "B.Cu" (type "copper") (thickness 0.035))
      (layer "B.Mask" (type "Bottom Solder Mask") (thickness 0.01))
      (layer "B.Paste" (type "Bottom Solder Paste"))
      (layer "B.SilkS" (type "Bottom Silk Screen"))
      (copper_finish "ENIG")
      (dielectric_constraints yes)
    )
    (pad_to_mask_clearance 0.05)
    (allow_soldermask_bridges_in_footprints no)
  )
  (net 0 "")
  (gr_rect
    (start 50 50)
    (end 190 145)
    (stroke (width 0.15) (type default))
    (fill none)
    (layer "Edge.Cuts")
    (uuid "11111111-2222-4333-8444-555555555555")
  )
)
"""
    (PROJ_DIR / "nearlybench_rev1.kicad_pcb").write_text(pcb)


def main() -> None:
    PROJ_DIR.mkdir(parents=True, exist_ok=True)
    (PROJ_DIR / "nearlybench_rev1.kicad_pro").write_text(
        json.dumps(make_kicad_pro(), indent=2) + "\n"
    )
    write_lib_tables()
    write_root_schematic()
    for idx, (slug, title) in enumerate(SHEETS):
        write_subsheet(slug, title, idx + 2)
    write_starter_pcb()
    print(f"Scaffolded KiCad 9 hierarchical project in {PROJ_DIR} ({len(SHEETS) + 1} sheets + 4L 140x95mm PCB)")


if __name__ == "__main__":
    main()
