# 単純字形の反復フラグと座標の復号

## 要求点が区間の途中でも反復全体の点数を確認する

先頭 2 バイトはテーブル外のデータである。過剰な反復は該当フラグの位置、
反復数の欠落は不足したバイトの位置を、ファイル先頭からのバイト数で報告する。
反復数の 0 と 255 はそれぞれ 1 点と 256 点に対応する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/io" as *
#import "alloc/gui/font/sfnt/glyf" as *
#import "alloc/gui/font/sfnt/metadata" as *
#import "core/gui/font" as *
#import "core/result" as *
#import "core/test" as *

fn flags %fn i32 fn i32 GuiSfntSimpleGlyphPointStream \count\length:
    let glyph unwrap_ok gui_glyph_id_result 83
    let bounds gui_sfnt_glyph_bounds glyph 0 0 10 12
    let topology gui_sfnt_simple_glyph_topology glyph bounds 1 count 0 0 length
    gui_sfnt_simple_glyph_point_stream topology 0 length length 0 length 0 length 0

fn check_failure %fn GuiSfntParseError fn i32 unit \error\offset:
    match gui_sfnt_parse_error_kind &error:
        GuiSfntParseErrorKind::MalformedGlyfRecord:
            assert_eq offset gui_sfnt_parse_error_offset &error
        _: assert false

fn main %fn void i32 \void:
    let bytes:
        byte_builder_empty
        |> push 0xaa |> unwrap_ok
        |> push 0xbb |> unwrap_ok
        |> push 0x31 |> unwrap_ok
        |> push 0x39 |> unwrap_ok
        |> push 0xff |> unwrap_ok
        |> push 0x39 |> unwrap_ok
        |> push 0 |> unwrap_ok
        |> finish |> unwrap_ok
    let glyf gui_sfnt_table_record 0 2 5
    check_failure unwrap_err gui_sfnt_glyf_read_point_flag_from_stream &bytes glyf flags 256 5 1 3
    check_failure unwrap_err gui_sfnt_glyf_read_point_flag_from_stream &bytes glyf flags 258 2 1 4
    let repeated unwrap_ok gui_sfnt_glyf_read_point_flag_from_stream &bytes glyf flags 258 5 256
    assert_eq 0x39 gui_sfnt_simple_glyph_point_flag_marker_raw_flag &repeated
    assert gui_sfnt_simple_glyph_point_flag_marker_on_curve &repeated
    let last unwrap_ok gui_sfnt_glyf_read_point_flag_from_stream &bytes glyf flags 258 5 257
    assert_eq 257 gui_sfnt_simple_glyph_point_flag_marker_index &last
    let absent unwrap_err gui_sfnt_glyf_read_point_flag_from_stream &bytes glyf flags 258 5 258
    match gui_sfnt_parse_error_kind &absent:
        GuiSfntParseErrorKind::MissingGlyphOutline:
            assert_eq 2 gui_sfnt_parse_error_offset &absent
        _: assert false
    free bytes
    0
```

## 座標の復号が失敗しても格納領域を回収して再試行できる

最初の 2 点は同じフラグで、X は正の 1 バイト差分、Y は負の 1 バイト差分を持つ。
3 点目の X は符号付きの 2 バイト差分、Y は前の点と同じ値である。
読取りを要求しない軸には入力範囲外の位置を指定し、先頭の X 座標には 1 バイト分しか渡さない。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/io" as *
#import "alloc/gui/font/sfnt/glyf" as *
#import "alloc/gui/font/sfnt/metadata" as *
#import "core/gui/font" as *
#import "core/option" as *
#import "core/result" as *
#import "core/test" as *

fn check_overrun %fn GuiSfntParseError unit \error:
    match gui_sfnt_parse_error_kind &error:
        GuiSfntParseErrorKind::MalformedGlyfRecord:
            assert_eq 0 gui_sfnt_parse_error_offset &error
        _: assert false

fn check_point %fn &GuiSfntSimpleGlyphOutlineStorage fn i32 fn i32 fn i32 unit \storage\index\x\y:
    let point unwrap_ok gui_sfnt_simple_glyph_outline_storage_read_point_coordinate storage index
    assert_eq x gui_sfnt_simple_glyph_outline_point_coordinate_x &point
    assert_eq y gui_sfnt_simple_glyph_outline_point_coordinate_y &point

fn main %impure fn void i32 \void:
    let glyph unwrap_ok gui_glyph_id_result 30
    let bounds gui_sfnt_glyph_bounds glyph 0 -10 17 0
    let topology gui_sfnt_simple_glyph_topology glyph bounds 1 3 0 0 9
    let capacity gui_sfnt_simple_glyph_outline_storage_capacity glyph 1 3 3 3 6
    let limit gui_sfnt_simple_glyph_outline_storage_limit 1 3 3 6
    let empty_storage unwrap_ok gui_sfnt_simple_glyph_outline_storage_alloc &capacity &limit
    let contour unwrap_ok gui_sfnt_simple_glyph_outline_scalar_region_cursor_try_from_capacity &capacity GuiSfntSimpleGlyphOutlineScalarRegion::ContourEndpoint
    let endpoint gui_sfnt_simple_glyph_contour_endpoint_slot 0 2
    let pushed unwrap_ok gui_sfnt_simple_glyph_outline_storage_push_contour_endpoint empty_storage contour endpoint none
    let storage gui_sfnt_simple_glyph_contour_endpoint_push_storage pushed
    let bytes:
        byte_builder_empty
        |> push 0x39 |> unwrap_ok
        |> push 3 |> unwrap_ok
        |> push 0x1f |> unwrap_ok
        |> push 1 |> unwrap_ok
        |> push 0x20 |> unwrap_ok
        |> push 10 |> unwrap_ok
        |> push 7 |> unwrap_ok
        |> push 0xff |> unwrap_ok
        |> push 0xfb |> unwrap_ok
        |> push 4 |> unwrap_ok
        |> push 6 |> unwrap_ok
        |> finish |> unwrap_ok
    let bad_table gui_sfnt_table_record 0 0 2
    let bad_stream gui_sfnt_simple_glyph_point_stream topology 0 2 2 0 2 0 2 0
    let glyf gui_sfnt_table_record 0 2 9
    let first gui_sfnt_simple_glyph_point_stream topology 0 3 3 1 999 999 9 0
    let xs gui_sfnt_simple_glyph_point_stream topology 0 3 3 4 999 999 9 0
    let ys gui_sfnt_simple_glyph_point_stream topology 0 3 999 999 7 2 9 0
    let x_cursor unwrap_ok gui_sfnt_simple_glyph_outline_scalar_region_cursor_try_from_capacity &capacity GuiSfntSimpleGlyphOutlineScalarRegion::PointX
    let x_error unwrap_err gui_sfnt_glyf_read_push_point_x &bytes bad_table bad_stream storage x_cursor 0
    match gui_sfnt_simple_glyph_point_x_read_push_error_kind &x_error:
        GuiSfntSimpleGlyphPointXReadPushErrorKind::ReadFailed:
            check_overrun unwrap gui_sfnt_simple_glyph_point_x_read_push_error_parse_error &x_error
        _: assert false
    let before_x gui_sfnt_simple_glyph_point_x_read_push_error_storage x_error
    assert_eq 1 gui_sfnt_simple_glyph_outline_storage_scalar_slots_len &before_x
    let x0 unwrap_ok gui_sfnt_glyf_read_push_point_x &bytes glyf first before_x x_cursor 0
    let xc1 gui_sfnt_simple_glyph_point_x_read_push_cursor &x0
    let x1 unwrap_ok gui_sfnt_glyf_read_push_point_x &bytes glyf xs gui_sfnt_simple_glyph_point_x_read_push_storage x0 xc1 1
    let xc2 gui_sfnt_simple_glyph_point_x_read_push_cursor &x1
    let x2 unwrap_ok gui_sfnt_glyf_read_push_point_x &bytes glyf xs gui_sfnt_simple_glyph_point_x_read_push_storage x1 xc2 2
    let x_storage gui_sfnt_simple_glyph_point_x_read_push_storage x2
    let y_cursor unwrap_ok gui_sfnt_simple_glyph_outline_scalar_region_cursor_try_from_capacity &capacity GuiSfntSimpleGlyphOutlineScalarRegion::PointY
    let y_error unwrap_err gui_sfnt_glyf_read_push_point_y &bytes bad_table bad_stream x_storage y_cursor 0
    match gui_sfnt_simple_glyph_point_y_read_push_error_kind &y_error:
        GuiSfntSimpleGlyphPointYReadPushErrorKind::ReadFailed:
            check_overrun unwrap gui_sfnt_simple_glyph_point_y_read_push_error_parse_error &y_error
        _: assert false
    let before_y gui_sfnt_simple_glyph_point_y_read_push_error_storage y_error
    assert_eq 4 gui_sfnt_simple_glyph_outline_storage_scalar_slots_len &before_y
    let y0 unwrap_ok gui_sfnt_glyf_read_push_point_y &bytes glyf ys before_y y_cursor 0
    let yc1 gui_sfnt_simple_glyph_point_y_read_push_cursor &y0
    let y1 unwrap_ok gui_sfnt_glyf_read_push_point_y &bytes glyf ys gui_sfnt_simple_glyph_point_y_read_push_storage y0 yc1 1
    let yc2 gui_sfnt_simple_glyph_point_y_read_push_cursor &y1
    let y2 unwrap_ok gui_sfnt_glyf_read_push_point_y &bytes glyf ys gui_sfnt_simple_glyph_point_y_read_push_storage y1 yc2 2
    let complete gui_sfnt_simple_glyph_point_y_read_push_storage y2
    free bytes
    assert_eq 7 gui_sfnt_simple_glyph_outline_storage_scalar_slots_len &complete
    check_point &complete 0 10 -4
    check_point &complete 1 17 -10
    check_point &complete 2 12 -10
    gui_sfnt_simple_glyph_outline_storage_free complete
    0
```
