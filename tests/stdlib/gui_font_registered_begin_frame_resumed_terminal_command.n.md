# GUI font registered resumed terminal command

終了状態、コマンド、ホストへの通知、完了時の状態を照合する。全項目が成立したときの値は `0xfff` である。

neplg2:test[stdio, normalize_newlines]
stdout: "test_report name=\"gui_font_registered_begin_frame_resumed_terminal_command\" count=1 failed=0\nassertion index=0 status=ok kind=eq_i32 label=\"resumed terminal command\" expected=\"4095\" actual=\"4095\" message=\"\"\n"
exit_code: 0
```neplg2
#entry main
#indent 4
#target std
#import "std/test" as * with tests
#import "std/gui/font/registered_face/simple_glyph/indexed/stroke_compositor_tile_rle_begin_frame_resumed_terminal_command_test" as * with tests
fn main %impure fn void i32 \void:
    let evidence %i32 gui_font_registered_face_simple_glyph_indexed_stroke_compositor_tile_rle_begin_frame_resumed_terminal_command_test_contract
    let report %TestReport test_report_new "gui_font_registered_begin_frame_resumed_terminal_command"
    test_report_exit_code test_report_print_stdout test_report_push report assert_eq "resumed terminal command" 4095 evidence
```
