# GUI font SFNT glyf outline point stream item collection path sink action PathCommandTag drain doctests

2 点を結ぶ往路と復路の各辺について、移動と直線の種別を記録する。
辺の所有者が未記録なら格納領域を回収する。追記後は 3 命令で中断し、
復路の最後の命令だけを補って 4 件の種別を読み戻す。

点列の字形が異なる場合、点列が未完成の場合、辺の所属輪郭が 1 件だけ格納された場合を区別する。

source policy coverage labels:

- path_sink_action_path_command_tag_drain_types_ok
- path_sink_action_path_command_tag_drain_authority_checks_ok
- path_sink_action_path_command_tag_drain_partial_restart_ok
- path_sink_action_path_command_tag_drain_logical_index_mapping_ok
- path_sink_action_path_command_tag_drain_edge_owner_non_consuming_ok
- path_sink_action_path_command_tag_drain_span_event_source_checks_ok
- path_sink_action_path_command_tag_drain_push_failure_recovers_path_command_tag_owner_ok
- path_sink_action_path_command_tag_drain_push_error_metadata_before_storage_ok
- path_sink_action_path_command_tag_drain_completion_returns_complete_owner_only_ok
- path_sink_action_path_command_tag_drain_step_budget_no_source_no_push_ok
- path_sink_action_path_command_tag_drain_no_fallback_no_byte_backed_no_traversal_no_raster

## 各辺の 2 命令を別々の位置に格納する

neplg2:test
case: glyf_path_command_tags_and_edge_recovery
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/gui/font/sfnt/glyf" as *
#import "core/gui/font" as *
#import "core/result" as *
#import "core/test" as *

fn line %impure fn GuiGlyphId impure fn bool GuiSfntSimpleGlyphOutlinePointStreamItemCollection \glyph\on_curve:
    let capacity gui_sfnt_simple_glyph_outline_storage_capacity glyph 1 2 2 2 4
    let limit gui_sfnt_simple_glyph_outline_point_stream_item_collection_limit 2
    let empty unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_alloc &capacity &limit
    let first gui_sfnt_simple_glyph_point glyph 0 3 -2 on_curve false
    let second gui_sfnt_simple_glyph_point glyph 1 8 4 true true
    let prefix unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_push empty gui_sfnt_simple_glyph_outline_point_stream_item first
    unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_push prefix gui_sfnt_simple_glyph_outline_point_stream_item second

fn line_summary %fn GuiSfntSimpleGlyphOutlineStorageCapacity GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionDrainSummary \capacity:
    let state gui_sfnt_simple_glyph_path_sink_action_apply_state 4 0 0 4
    let summary gui_sfnt_simple_glyph_path_sink_action_consumer_consume_summary state GuiSfntSimpleGlyphPathSinkActionApplyStatus::NoAction GuiSfntSimpleGlyphPathSinkActionConsumerApplyAdvance::EndContour
    gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_drain_summary capacity summary

fn expect_tag %fn &GuiSfntSimpleGlyphOutlineStorage fn i32 fn GuiSfntSimpleGlyphPathCommandTag unit \storage\index\expected:
    let tag unwrap_ok gui_sfnt_simple_glyph_outline_storage_read_path_command_tag storage index
    assert gui_sfnt_simple_glyph_path_command_tag_eq &expected &tag

fn main %impure fn void i32 \void:
    let source line unwrap_ok gui_glyph_id_result 528 true
    let capacity gui_sfnt_simple_glyph_outline_point_stream_item_collection_capacity &source
    let limit gui_sfnt_simple_glyph_outline_storage_limit 1 2 2 4
    let prefix:
        gui_sfnt_simple_glyph_outline_storage_alloc &capacity &limit |> unwrap_ok
        |> gui_sfnt_simple_glyph_outline_storage_push_scalar_slot 1 |> unwrap_ok
        |> gui_sfnt_simple_glyph_outline_storage_push_scalar_slot 3 |> unwrap_ok
        |> gui_sfnt_simple_glyph_outline_storage_push_scalar_slot 8 |> unwrap_ok
        |> gui_sfnt_simple_glyph_outline_storage_push_scalar_slot -2 |> unwrap_ok
        |> gui_sfnt_simple_glyph_outline_storage_push_scalar_slot 4 |> unwrap_ok
    let start unwrap_ok gui_sfnt_simple_glyph_outline_scalar_region_cursor_try_from_capacity &capacity GuiSfntSimpleGlyphOutlineScalarRegion::PathCommandTag
    let first_owner gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_start_owner prefix line_summary capacity start
    let other line unwrap_ok gui_glyph_id_result 530 true
    let unrelated unwrap_err gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_start_owner_drain_to_complete_budget &other first_owner 1
    match gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_drain_error_kind &unrelated:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPathCommandTagDrainErrorKind::CollectionSummaryCapacityMismatch: unit
        _: assert false
    let owner gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_drain_error_owner unrelated
    gui_sfnt_simple_glyph_outline_point_stream_item_collection_free other
    let failure unwrap_err gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_start_owner_drain_to_complete_budget &source owner 1
    match gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_drain_error_kind &failure:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPathCommandTagDrainErrorKind::EdgeOwnerReadFailed: unit
        _: assert false
    let recovered gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_drain_error_owner failure
    let cursor gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_start_owner_cursor &recovered
    let summary gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_start_owner_summary &recovered
    assert_eq 7 gui_sfnt_simple_glyph_outline_scalar_region_cursor_next_index &cursor
    let first_edge:
        gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_start_owner_storage recovered
        |> gui_sfnt_simple_glyph_outline_storage_push_scalar_slot 0 |> unwrap_ok
    let waiting gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_start_owner first_edge summary cursor
    let bound gui_sfnt_simple_glyph_outline_point_stream_item_collection_limit 2
    let incomplete unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_alloc &capacity &bound
    let absent unwrap_err gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_start_owner_drain_to_complete_budget &incomplete waiting 1
    match gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_drain_error_kind &absent:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPathCommandTagDrainErrorKind::ContourSpanSourceFailed: unit
        _: assert false
    let unready gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_drain_error_owner absent
    gui_sfnt_simple_glyph_outline_point_stream_item_collection_free incomplete
    let blocked unwrap_err gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_start_owner_drain_to_complete_budget &source unready 1
    match gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_drain_error_kind &blocked:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPathCommandTagDrainErrorKind::TagPushFailed: unit
        _: assert false
    let prior gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_start_owner_storage gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_drain_error_owner blocked
    assert_eq 6 gui_sfnt_simple_glyph_outline_storage_scalar_slots_len &prior
    let edges unwrap_ok gui_sfnt_simple_glyph_outline_storage_push_scalar_slot prior 0
    let retry gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_start_owner edges summary cursor
    let step unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_start_owner_drain_to_complete_budget &source retry 3
    let partial match step:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPathCommandTagDrainTerminal::StepBudgetExhausted saved: saved
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPathCommandTagDrainTerminal::PathCommandTagCompleted unexpected:
            gui_sfnt_simple_glyph_outline_storage_free gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_complete_owner_storage unexpected
            test_fail "expected one pending command"
    let middle gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_start_owner_cursor &partial
    assert_eq 10 gui_sfnt_simple_glyph_outline_scalar_region_cursor_next_index &middle
    match unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_start_owner_drain_to_complete_budget &source partial 1:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPathCommandTagDrainTerminal::PathCommandTagCompleted done:
            let storage gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_complete_owner_storage done
            assert_eq 11 gui_sfnt_simple_glyph_outline_storage_scalar_slots_len &storage
            expect_tag &storage 0 GuiSfntSimpleGlyphPathCommandTag::MoveTo
            expect_tag &storage 1 GuiSfntSimpleGlyphPathCommandTag::LineTo
            expect_tag &storage 2 GuiSfntSimpleGlyphPathCommandTag::MoveTo
            expect_tag &storage 3 GuiSfntSimpleGlyphPathCommandTag::LineTo
            gui_sfnt_simple_glyph_outline_storage_free storage
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPathCommandTagDrainTerminal::StepBudgetExhausted unexpected:
            gui_sfnt_simple_glyph_outline_storage_free gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_start_owner_storage unexpected
            assert false
    gui_sfnt_simple_glyph_outline_point_stream_item_collection_free source
    0
```
