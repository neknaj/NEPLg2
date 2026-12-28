# GUI font registered join geometry policy matrix

輪郭の両側に生成した辺を接続し、接合方式ごとに形状と左右の辺の対応関係を検査する。

bevel、miter、round の各方式に加え、辺が平行な場合と突き出し量が上限を超える場合の切り詰め、二次曲線の bevel を検査する。

## registered policy matrix preserves geometry payload

neplg2:test[stdio, normalize_newlines]
case: glyf_stroke_join_geometry_policies
stdout: "test_report name=\"gui_font_registered_join_geometry_policy_matrix\" count=1 failed=0\nassertion index=0 status=ok kind=bool label=\"registered join geometry policy matrix\" expected=\"true\" actual=\"true\" message=\"\"\n"
exit_code: 0
```neplg2
#entry main
#indent 4
#target std

#import "alloc/gui/font/sfnt/glyf" as * with tests
#import "std/test" as *

fn main %impure fn void i32 \void:
    let report %TestReport test_report_new "gui_font_registered_join_geometry_policy_matrix"
    let checked %TestReport test_report_push report assert "registered join geometry policy matrix" gui_sfnt_simple_glyph_render_stroke_join_geometry_test_policy_matrix
    let shown test_report_print_stdout checked
    test_report_exit_code shown
```
