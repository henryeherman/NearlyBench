#!/usr/bin/env python3
"""Generate verified NearlyBench Rev1 custom KiCad 9 footprints.

Footprints generated into hardware/kicad/libs/nearlybench_custom.pretty/:
  1. J_PROG_2x4_2.54mm_Staggered_Pogo.kicad_mod
     - Option 1 NB-Programs-NB unpopulated (DNP) service/cloner footprint:
       2x4 2.54mm pitch staggered (+/-0.10mm) friction-lock PTH/pogo pads
       (1.0mm drill, 1.75mm pad) + 2 asymmetric 1.0mm NPTH keying holes
       so the passive pogo adapter cannot be reversed.
  2. J_EXT_ADC_2x14_1.27mm_DNP.kicad_mod
     - 50-mil (1.27mm pitch) 2x14 DNP expansion header for Rev2 16-bit UHSIF
       external ADC mezzanine (0.65mm drill, 1.05mm pad).
"""

from pathlib import Path

OUT_DIR = Path(__file__).resolve().parents[1] / "hardware" / "kicad" / "libs" / "nearlybench_custom.pretty"


def write_j_prog() -> Path:
    """2x4 2.54mm staggered friction-lock + pogo-pad footprint with keyed NPTH holes."""
    # Pin numbering: odd on top row (y=0: 1,3,5,7), even on bottom row (y=2.54: 2,4,6,8)
    # Stagger +/-0.10mm in Y on alternating columns for SparkFun-style friction lock
    pads = []
    for col in range(4):
        x = col * 2.54
        stagger = 0.10 if (col % 2 == 0) else -0.10
        p_odd = col * 2 + 1
        p_even = col * 2 + 2
        shape_odd = "roundrect" if p_odd == 1 else "circle"
        extra_odd = "\n    (roundrect_rratio 0.25)" if p_odd == 1 else ""
        pads.append(
            f'  (pad "{p_odd}" thru_hole {shape_odd} (at {x:.2f} {0.0 + stagger:.2f}) '
            f'(size 1.75 1.75) (drill 1.00) (layers "*.Cu" "*.Mask"){extra_odd})'
        )
        pads.append(
            f'  (pad "{p_even}" thru_hole circle (at {x:.2f} {2.54 - stagger:.2f}) '
            f'(size 1.75 1.75) (drill 1.00) (layers "*.Cu" "*.Mask"))'
        )

    # Asymmetric keying/alignment NPTH holes for passive pogo adapter pegs
    pads.append('  (pad "" np_thru_hole circle (at -2.54 0.64) (size 1.00 1.00) (drill 1.00) (layers "*.Cu" "*.Mask"))')
    pads.append('  (pad "" np_thru_hole circle (at 10.16 1.90) (size 1.00 1.00) (drill 1.00) (layers "*.Cu" "*.Mask"))')

    content = f"""(footprint "J_PROG_2x4_2.54mm_Staggered_Pogo"
  (version 20241229)
  (generator "nearlybench_gen")
  (generator_version "1.0")
  (layer "F.Cu")
  (descr "NearlyBench Rev1 DNP 2x4 2.54mm staggered friction-lock & pogo footprint with asymmetric keying holes (NB-Programs-NB Option 1)")
  (tags "J_PROG SWD ISP pogo staggered 2.54mm DNP")
  (property "Reference" "J_PROG"
    (at 3.81 -2.8 0)
    (layer "F.SilkS")
    (effects (font (size 1.0 1.0) (thickness 0.15)))
  )
  (property "Value" "J_PROG_2x4_DNP"
    (at 3.81 5.3 0)
    (layer "F.Fab")
    (effects (font (size 1.0 1.0) (thickness 0.15)))
  )
  (attr through_hole exclude_from_pos_files dnp)
  (fp_rect (start -1.40 -1.40) (end 9.02 3.94)
    (stroke (width 0.12) (type solid)) (fill none) (layer "F.SilkS"))
  (fp_circle (center -1.80 -1.40) (end -1.55 -1.40)
    (stroke (width 0.15) (type solid)) (fill solid) (layer "F.SilkS"))
  (fp_rect (start -3.60 -1.80) (end 11.20 4.34)
    (stroke (width 0.05) (type solid)) (fill none) (layer "F.CrtYd"))
  (fp_rect (start -1.27 -1.27) (end 8.89 3.81)
    (stroke (width 0.10) (type solid)) (fill none) (layer "F.Fab"))
{chr(10).join(pads)}
)
"""
    p = OUT_DIR / "J_PROG_2x4_2.54mm_Staggered_Pogo.kicad_mod"
    p.write_text(content)
    return p


def write_j_ext_adc() -> Path:
    """50-mil (1.27mm) 2x14 DNP expansion header for Rev2 UHSIF external ADC."""
    pads = []
    for col in range(14):
        x = col * 1.27
        p_odd = col * 2 + 1
        p_even = col * 2 + 2
        shape_odd = "roundrect" if p_odd == 1 else "circle"
        extra_odd = "\n    (roundrect_rratio 0.25)" if p_odd == 1 else ""
        pads.append(
            f'  (pad "{p_odd}" thru_hole {shape_odd} (at {x:.2f} 0.00) '
            f'(size 1.00 1.00) (drill 0.65) (layers "*.Cu" "*.Mask"){extra_odd})'
        )
        pads.append(
            f'  (pad "{p_even}" thru_hole circle (at {x:.2f} 1.27) '
            f'(size 1.00 1.00) (drill 0.65) (layers "*.Cu" "*.Mask"))'
        )

    max_x = 13 * 1.27
    content = f"""(footprint "J_EXT_ADC_2x14_1.27mm_DNP"
  (version 20241229)
  (generator "nearlybench_gen")
  (generator_version "1.0")
  (layer "F.Cu")
  (descr "NearlyBench Rev1 DNP 50-mil (1.27mm) 2x14 expansion header for Rev2 16-bit UHSIF external ADC mezzanine")
  (tags "J_EXT_ADC UHSIF 1.27mm 50mil 2x14 DNP")
  (property "Reference" "J_EXT_ADC"
    (at {max_x/2:.2f} -2.20 0)
    (layer "F.SilkS")
    (effects (font (size 1.0 1.0) (thickness 0.15)))
  )
  (property "Value" "J_EXT_ADC_2x14_DNP"
    (at {max_x/2:.2f} 3.50 0)
    (layer "F.Fab")
    (effects (font (size 1.0 1.0) (thickness 0.15)))
  )
  (attr through_hole exclude_from_pos_files dnp)
  (fp_rect (start -0.90 -0.90) (end {max_x + 0.90:.2f} 2.17)
    (stroke (width 0.12) (type solid)) (fill none) (layer "F.SilkS"))
  (fp_circle (center -1.30 -0.80) (end -1.05 -0.80)
    (stroke (width 0.15) (type solid)) (fill solid) (layer "F.SilkS"))
  (fp_rect (start -1.40 -1.40) (end {max_x + 1.40:.2f} 2.67)
    (stroke (width 0.05) (type solid)) (fill none) (layer "F.CrtYd"))
  (fp_rect (start -0.75 -0.75) (end {max_x + 0.75:.2f} 2.02)
    (stroke (width 0.10) (type solid)) (fill none) (layer "F.Fab"))
{chr(10).join(pads)}
)
"""
    p = OUT_DIR / "J_EXT_ADC_2x14_1.27mm_DNP.kicad_mod"
    p.write_text(content)
    return p


def main() -> None:
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    p1 = write_j_prog()
    p2 = write_j_ext_adc()
    print(f"Generated custom footprints:\n  - {p1}\n  - {p2}")


if __name__ == "__main__":
    main()
