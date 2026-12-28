# GUI font SFNT glyf outline point stream item collection path command stream sink owner

移動、直線、二次曲線、線分を生成しない命令を各 1 件含む計画では、
パスに 11 個、ラスタライズ用に 12 個の値を格納する容量を要する。
領域の確保前に不整合の種類と算術上限を区別し、線分を生成しない命令だけの場合は両方の容量を 0 とする。

移動命令 1 件は i32 を 3 個使用する。領域に格納できる移動命令数の上限に 1 を加え、命令数と格納数を計算できてもバイト数の上限で確保が拒否されることを検査する。

source policy coverage labels:

- path_command_stream_sink_owner_types_ok
- path_command_stream_sink_owner_plan_accessors_ok
- path_command_stream_sink_owner_precise_validation_kinds_ok
- path_command_stream_sink_owner_checked_add_mul_ok
- path_command_stream_sink_owner_capacity_derivation_ok
- path_command_stream_sink_owner_skip_only_zero_capacity_ok
- path_command_stream_sink_owner_allocation_order_ok
- path_command_stream_sink_owner_second_alloc_cleanup_ok
- path_command_stream_sink_owner_no_fallback_no_byte_backed_no_traversal_no_push_no_render

## 容量の再検査と空の格納領域

neplg2:test
case: glyf_validate_path_sink_capacity
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/gui/font/sfnt/glyf" as *
#import "core/math" as *
#import "core/mem/layout" as *
#import "core/option" as *
#import "core/result" as *
#import "core/test" as *

fn main %impure fn void i32 \void:
    let wrong_path gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_plan 4 4 2 1 1 1 1 4 2 3
    let path_error unwrap_err gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_owner_alloc &wrong_path
    match gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_owner_alloc_error_kind &path_error:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathCommandStreamSinkOwnerAllocErrorKind::PathSegmentCapacityMismatch: unit
        _: assert false
    let wrong_raster gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_plan 4 4 2 1 1 1 1 3 1 3
    let raster_error unwrap_err gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_owner_alloc &wrong_raster
    match gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_owner_alloc_error_kind &raster_error:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathCommandStreamSinkOwnerAllocErrorKind::RasterEdgeCapacityMismatch: unit
        _: assert false
    let too_many gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_plan 306783379 306783379 306783379 0 0 306783379 0 306783379 306783379 306783378
    let overflow unwrap_err gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_owner_capacity_from_plan &too_many
    match gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_owner_alloc_error_kind &overflow:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathCommandStreamSinkOwnerAllocErrorKind::CountOverflow: unit
        _: assert false
    let max_slots div_s max_alloc_payload_bytes 4
    let last_move div_s max_slots 3
    let moves add last_move 1
    let too_wide gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_plan moves moves 0 moves 0 0 0 moves 0 last_move
    let size unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_owner_capacity_from_plan &too_wide
    let required gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_owner_capacity_path_sink_scalar_capacity &size
    assert gt required max_slots
    let failed unwrap_err gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_owner_alloc &too_wide
    match gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_owner_alloc_error_kind &failed:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathCommandStreamSinkOwnerAllocErrorKind::PathSinkScalarStorageAllocFailed: unit
        _: assert false
    let saved unwrap gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_owner_alloc_error_capacity &failed
    assert_eq required gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_owner_capacity_path_sink_scalar_capacity &saved
    match unwrap gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_owner_alloc_error_storage_error &failed:
        StdErrorKind::OutOfMemory: unit
        _: assert false
    let plan gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_plan 4 4 2 1 1 1 1 3 2 3
    let owner unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_owner_alloc &plan
    let stored gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_owner_plan &owner
    assert_eq 4 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_plan_emitted_count &stored
    assert_eq 1 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_plan_skip_no_segment_count &stored
    let capacity gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_owner_capacity &owner
    assert_eq 3 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_owner_capacity_path_segment_capacity &capacity
    assert_eq 2 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_owner_capacity_raster_edge_capacity &capacity
    assert_eq 11 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_owner_path_sink_scalars_cap &owner
    assert_eq 12 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_owner_raster_mask_scalars_cap &owner
    assert_eq 0 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_owner_path_sink_scalars_len &owner
    assert_eq 0 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_owner_raster_mask_scalars_len &owner
    gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_owner_free owner
    let skips gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_plan 2 2 0 0 0 0 2 0 0 1
    let zero unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_owner_alloc &skips
    assert_eq 0 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_owner_path_sink_scalars_cap &zero
    assert_eq 0 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_owner_raster_mask_scalars_cap &zero
    gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_owner_free zero
    0
```
