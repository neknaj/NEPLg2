# 輪郭線の合成結果と失敗時の解放

同じ字形から独立した 16 × 16 画素の出力面を構築する。各例は取得した所有者を一度だけ消費する。
エラーの発生段階を借用して確認し、処理を再開しない場合の解放関数にエラーを渡す。

## 境界画素を更新し、範囲外で回収した出力面の更新領域を調べる

最初の更新領域は x が 7 と 8 の 2 画素である。行末の 15 を更新すると幅は 9 になる。範囲外の 16 への書き込みは更新領域を変化させない。

neplg2:test
case: stroke_dirty_rect_boundary_write
ret: 0
```neplg2
#entry main
#target std
#no_prelude
#import "alloc/gui/font/registered_face/simple_glyph/indexed/stroke_source_contour" as *
#import "alloc/gui/font/registered_face/simple_glyph/indexed/stroke_compositor_tile_rle_count_fixture" as fixture
#import "core/gui" as *
#import "core/cast" as *
#import "core/option" as *
#import "core/result" as *
#import "core/test" as *

fn check_dirty %fn &GuiFontRegisteredFaceSimpleGlyphIndexedStrokePackedMaskResourceSoftwareDrainCompletedOwner fn i32 unit \completed\expected_width:
    match gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_completed_owner_dirty completed:
        DirtyRegion::Rect rect:
            assert_eq 7 x &rect
            assert_eq 3 y &rect
            assert_eq expected_width width &rect
            assert_eq 1 height &rect
        _: assert false

fn main %impure fn void i32 \void:
    let completed unwrap fixture::gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_test_completed 601
    check_dirty &completed 2
    let full %u8 cast 255
    let color rgba8888_new full full full full
    let updated unwrap_ok gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_completed_owner_test_write_pixel completed 15 3 color
    check_dirty &updated 9
    let recovered unwrap_err gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_completed_owner_test_write_pixel updated 16 3 color
    check_dirty &recovered 9
    gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_completed_owner_free recovered
    0
```

## 不正なフレーム番号を検出した段階ごとにエラーを解放する

無効なフレーム番号 0 を使用する。フレーム、行範囲、バイト列の各入口から呼び出し、それぞれが返すエラーを解放する。フレームのエラーから回収した所有者を直接解放する経路も調べる。

neplg2:test
case: stroke_release_invalid_frame_bridges
ret: 0
```neplg2
#entry main
#target std
#no_prelude
#import "alloc/gui/font/registered_face/simple_glyph/indexed/stroke_source_contour" as *
#import "alloc/gui/font/registered_face/simple_glyph/indexed/stroke_compositor_tile_rle_count_fixture" as fixture
#import "alloc/gui/render2d/compositor_frame_entry" as { gui_rgba8888_compositor_frame_entry_config }
#import "core/option" as *
#import "core/result" as *
#import "core/test" as *

fn main %impure fn void i32 \void:
    let invalid gui_rgba8888_compositor_frame_entry_config 0 2
    let first unwrap fixture::gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_test_completed 611
    let frame_error unwrap_err gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_completed_owner_into_compositor_frame_entry first invalid
    match gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_compositor_frame_entry_bridge_error_stage &frame_error:
        GuiFontRegisteredFaceSimpleGlyphIndexedStrokePackedMaskResourceSoftwareDrainCompositorFrameEntryBridgeErrorStage::FrameEntryPrepare: unit
        _: assert false
    gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_compositor_frame_entry_bridge_error_free frame_error
    let second unwrap fixture::gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_test_completed 612
    let recoverable unwrap_err gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_completed_owner_into_compositor_frame_entry second invalid
    let recovery gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_compositor_frame_entry_bridge_error_recovery recoverable
    gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_compositor_frame_entry_bridge_recovery_free recovery
    let third unwrap fixture::gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_test_completed 613
    let range_error unwrap_err gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_completed_owner_into_compositor_batch_range third invalid
    match gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_compositor_batch_range_bridge_error_stage &range_error:
        GuiFontRegisteredFaceSimpleGlyphIndexedStrokePackedMaskResourceSoftwareDrainCompositorBatchRangeBridgeErrorStage::FrameEntryBridge: unit
        _: assert false
    gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_compositor_batch_range_bridge_error_free range_error
    let fourth unwrap fixture::gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_test_completed 614
    let storage_error unwrap_err gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_completed_owner_into_compositor_byte_storage fourth invalid
    match gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_compositor_byte_storage_bridge_error_stage &storage_error:
        GuiFontRegisteredFaceSimpleGlyphIndexedStrokePackedMaskResourceSoftwareDrainCompositorByteStorageBridgeErrorStage::BatchRangeBridge: unit
        _: assert false
    gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_compositor_byte_storage_bridge_error_free storage_error
    0
```

## 行の処理量とタイルの設定を拒否した後に解放する

有効なフレームで、負の処理量、行数 0 のタイル、末尾の次のタイル番号を別々に指定する。

neplg2:test
case: stroke_release_invalid_batch_and_tile
ret: 0
```neplg2
#entry main
#target std
#no_prelude
#import "alloc/gui/font/registered_face/simple_glyph/indexed/stroke_source_contour" as *
#import "alloc/gui/font/registered_face/simple_glyph/indexed/stroke_compositor_tile_rle_count_fixture" as fixture
#import "alloc/gui/render2d/compositor_frame_entry" as { gui_rgba8888_compositor_frame_entry_config }
#import "alloc/gui/render2d/row_tile_plan" as { GuiRgba8888RowTilePlanConfig }
#import "core/option" as *
#import "core/result" as *
#import "core/test" as *

fn main %impure fn void i32 \void:
    let config gui_rgba8888_compositor_frame_entry_config 621 2
    let first unwrap fixture::gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_test_completed 621
    let budget_error unwrap_err gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_completed_owner_compositor_batch_drain_budget first config -1
    match gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_compositor_batch_drain_error_stage &budget_error:
        GuiFontRegisteredFaceSimpleGlyphIndexedStrokePackedMaskResourceSoftwareDrainCompositorBatchDrainErrorStage::BatchDrain: unit
        _: assert false
    gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_compositor_batch_drain_error_free budget_error
    let second unwrap fixture::gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_test_completed 622
    let empty GuiRgba8888RowTilePlanConfig 0
    let plan_error unwrap_err gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_completed_owner_into_compositor_tile_plan second config empty
    match gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_compositor_tile_plan_bridge_error_stage &plan_error:
        GuiFontRegisteredFaceSimpleGlyphIndexedStrokePackedMaskResourceSoftwareDrainCompositorTilePlanBridgeErrorStage::TilePlanPrepare: unit
        _: assert false
    gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_compositor_tile_plan_bridge_error_free plan_error
    let third unwrap fixture::gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_test_completed 623
    let single GuiRgba8888RowTilePlanConfig 1
    let index_error unwrap_err gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_completed_owner_into_compositor_tile_payload third config single 1
    match gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_compositor_tile_payload_bridge_error_stage &index_error:
        GuiFontRegisteredFaceSimpleGlyphIndexedStrokePackedMaskResourceSoftwareDrainCompositorTilePayloadBridgeErrorStage::TilePayloadPrepare: unit
        _: assert false
    gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_compositor_tile_payload_bridge_error_free index_error
    0
```

## 未処理の描画命令を完了できなかった場合に解放する

処理量 0 で合成を停止し、完了処理が状態を拒否することを確認する。エラーが保持する描画命令と出力面をまとめて解放する。

neplg2:test
case: stroke_release_incomplete_draw
ret: 0
```neplg2
#entry main
#target std
#no_prelude
#import "alloc/gui/font/registered_face/simple_glyph/indexed/stroke_source_contour" as * with tests
#import "alloc/gui/render2d/software_surface" as { gui_rgba8888_software_surface_create }
#import "core/result" as *
#import "core/test" as *

fn stop %impure fn GuiFontRegisteredFaceSimpleGlyphIndexedStrokePackedMaskResourcePreparedCommandOwner impure fn i32 bool \prepared\budget:
    let surface unwrap_ok gui_rgba8888_software_surface_create 16 16
    let owner unwrap_ok gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_start prepared surface
    let paused unwrap_ok gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_poll owner budget
    let error unwrap_err gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_complete paused
    let refused %bool match gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_complete_error_kind &error:
        GuiFontRegisteredFaceSimpleGlyphIndexedStrokePackedMaskResourceSoftwareDrainCompleteErrorKind::StatusNotCompleted: true
        _: false
    gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_complete_error_free error
    refused

fn main %impure fn void i32 \void:
    assert gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_with_prepared_test_contract 631 0 stop
    0

```
