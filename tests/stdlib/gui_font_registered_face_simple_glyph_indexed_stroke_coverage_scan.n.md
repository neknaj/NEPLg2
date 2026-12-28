# 登録した単純グリフの輪郭線の被覆数を検査する

正常走査、状態の回収、処理量の上限、座標の範囲を個別に検査する。各例は独立した所有値を使う。

## 2 画素の走査が完了し、両セルの被覆数が 0 になる

neplg2:test[stdio, normalize_newlines]
case: stroke_coverage_scan_two_pixels
stdout: "test_report name=\"gui_font_registered_face_simple_glyph_indexed_stroke_coverage_scan_normal\" count=1 failed=0\nassertion index=0 status=ok kind=bool label=\"registered coverage scan completes two zero-valued cells\" expected=\"true\" actual=\"true\" message=\"\"\n"
exit_code: 0
```neplg2
#entry main
#indent 4
#target std

#import "alloc/gui/font/registered_face/simple_glyph/indexed/stroke_source_contour" as * with tests
#import "std/test" as *

fn main %impure fn void i32 \void:
    let result %bool gui_font_registered_face_simple_glyph_indexed_stroke_coverage_scan_test_normal_contract
    let report %TestReport test_report_new "gui_font_registered_face_simple_glyph_indexed_stroke_coverage_scan_normal"
    let checked %TestReport test_report_push report assert "registered coverage scan completes two zero-valued cells" result
    let shown test_report_print_stdout checked
    test_report_exit_code shown
```

## 格納失敗後に所有値を回収し、2 セルの書き込みを再開する

neplg2:test[stdio, normalize_newlines]
case: stroke_coverage_resume_after_write_failure
stdout: "test_report name=\"gui_font_registered_face_simple_glyph_indexed_stroke_coverage_scan_recovery\" count=1 failed=0\nassertion index=0 status=ok kind=bool label=\"registered coverage scan resumes after push failure\" expected=\"true\" actual=\"true\" message=\"\"\n"
exit_code: 0
```neplg2
#entry main
#indent 4
#target std

#import "alloc/gui/font/registered_face/simple_glyph/indexed/stroke_source_contour" as * with tests
#import "std/test" as *

fn main %impure fn void i32 \void:
    let result %bool gui_font_registered_face_simple_glyph_indexed_stroke_coverage_scan_test_recovery_contract
    let report %TestReport test_report_new "gui_font_registered_face_simple_glyph_indexed_stroke_coverage_scan_recovery"
    let checked %TestReport test_report_push report assert "registered coverage scan resumes after push failure" result
    let shown test_report_print_stdout checked
    test_report_exit_code shown
```

## 画素ごとの処理量の上限を検査する

neplg2:test[stdio, normalize_newlines]
case: stroke_coverage_scan_work_bound
stdout: "test_report name=\"gui_font_registered_face_simple_glyph_indexed_stroke_coverage_scan_work_bound\" count=1 failed=0\nassertion index=0 status=ok kind=bool label=\"registered coverage scan rejects excessive work\" expected=\"true\" actual=\"true\" message=\"\"\n"
exit_code: 0
```neplg2
#entry main
#indent 4
#target std

#import "alloc/gui/font/registered_face/simple_glyph/indexed/stroke_source_contour" as * with tests
#import "std/test" as *

fn main %impure fn void i32 \void:
    let result %bool gui_font_registered_face_simple_glyph_indexed_stroke_coverage_scan_test_work_bound_contract
    let report %TestReport test_report_new "gui_font_registered_face_simple_glyph_indexed_stroke_coverage_scan_work_bound"
    let checked %TestReport test_report_push report assert "registered coverage scan rejects excessive work" result
    let shown test_report_print_stdout checked
    test_report_exit_code shown
```

## 標本の座標が範囲を超える場合に処理を中断する

neplg2:test[stdio, normalize_newlines]
case: stroke_coverage_reject_sample_coordinate
stdout: "test_report name=\"gui_font_registered_face_simple_glyph_indexed_stroke_coverage_scan_coordinate\" count=1 failed=0\nassertion index=0 status=ok kind=bool label=\"registered coverage scan rejects unsafe coordinate\" expected=\"true\" actual=\"true\" message=\"\"\n"
exit_code: 0
```neplg2
#entry main
#indent 4
#target std

#import "alloc/gui/font/registered_face/simple_glyph/indexed/stroke_source_contour" as * with tests
#import "std/test" as *

fn main %impure fn void i32 \void:
    let result %bool gui_font_registered_face_simple_glyph_indexed_stroke_coverage_scan_test_coordinate_contract
    let report %TestReport test_report_new "gui_font_registered_face_simple_glyph_indexed_stroke_coverage_scan_coordinate"
    let checked %TestReport test_report_push report assert "registered coverage scan rejects unsafe coordinate" result
    let shown test_report_print_stdout checked
    test_report_exit_code shown
```

## 2 の 24 乗を境界として正負両側の整数を検査する

neplg2:test
case: stroke_coverage_exact_float_coordinates
ret: 0
```neplg2
#entry main
#indent 4
#target std

#import "alloc/gui/font/registered_face/simple_glyph/indexed/stroke_source_contour" as * with tests

fn main %fn void i32 \void:
    if gui_font_registered_face_simple_glyph_indexed_stroke_coverage_scan_test_coordinate_limits 0 1
```
