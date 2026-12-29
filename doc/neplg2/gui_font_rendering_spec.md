# NEPLg2 GUI font rendering specification

作成日: 2026-06-13

## 目的

この文書は GUI font rendering の public contract を定義する。詳細な table parsing、rasterization、layout algorithm は `gui_font_rendering_detailed_design.md` に置き、段階的な作業順序は `gui_font_rendering_implementation_plan.md` に置く。

NEPLg2 GUI は Web、native、bare、offscreen、headless で同じ application code を動かす。そのため、font は browser font object、DOM、Canvas2D text API、CoreText、DirectWrite、fontconfig を標準 API の authority にしない。Host は font bytes と resource access を提供し、NEPL 側の font/layout/rendering library が metrics、shaping、rasterization、描画後 bounds を計算する。

## 登録済みの書体による文字列の描画

[`rasterize`](../../stdlib/alloc/gui/font/raster.nepl) は登録済みの書体と描画条件を借用し、上の行から順に詰めた RGBA8888 の画像を返す。第 2 引数が `str` なら左から右への横書きになる。`GuiFontRasterText` なら本文と組方向を指定できる。返された `ByteBuf` は呼び出し側が所有し、使い終わったら `free` で解放する。失敗した場合の作業領域は描画器が解放する。

```neplg2
#import "alloc/gui/font/registered_face" as *
#import "alloc/gui/font/raster" as *
#import "alloc/io/bytebuf" as *
#import "core/cast" as *
#import "core/gui/color" as *
#import "core/gui/font" as { GuiWritingMode }
#import "core/result" as *

fn sample %fn &GuiFontRegisteredFace Result ByteBuf GuiFontRasterError \face:
    let fg rgba8888_new %u8 cast 243 %u8 cast 123 %u8 cast 29 %u8 cast 219
    let bg rgba8888_new %u8 cast 5 %u8 cast 15 %u8 cast 44 %u8 cast 255
    let style GuiFontRasterStyle 80 40 4 31 28 fg bg
    rasterize face "AあO" &style

fn sample_columns %fn &GuiFontRegisteredFace fn &GuiFontRasterStyle Result ByteBuf GuiFontRasterError \face\style:
    let run GuiFontRasterText "あい\nうえ" GuiWritingMode::VerticalRl
    rasterize face run style
```

`GuiFontRasterStyle` の寸法と座標には画素を用いる。原点は画像の左上である。

| フィールド | 指定する値 |
| --- | --- |
| `width`, `height` | 画像の幅と高さ。各 1～8192 |
| `x`, `baseline` | 横書きの開始位置または縦書きの先頭列の左端と、先頭文字の基準線の y 座標。各 −8192～8192。右向きと下向きを正とする |
| `em` | 1 em に対応する長さ。1～1024 |
| `foreground`, `background` | 文字色と背景色。各成分は 0～255、色成分はアルファ乗算前の値 |

### 組方向と字送り

- `HorizontalLtr` は `str` を直接渡す場合と同じ横書きである。[hmtx の送り幅](https://learn.microsoft.com/en-us/typography/opentype/spec/hmtx) を書体の単位で積算し、配置時に端数を保持する。改行時は行頭に戻り、基準線を 1 em 下げる。
- `VerticalRl` は幅 1 em の列に、各字の横送り幅の中央を合わせて上から下へ並べる。1 字ごとに 1 em 下へ進む。改行時は左へ 1 em 移動して最初の基準線に戻る。上の例は右の列に「あい」、左の列に「うえ」を描く。
- `HorizontalRtl` と `VerticalLr` では `GuiFontRasterError::UnsupportedWritingMode` を返す。

[`measure`](../../stdlib/alloc/gui/font/measure.nepl) は書体と `GuiFontRasterText` への参照、1 em の画素数を受け取り、組版領域の幅、高さ、上端から最初の基準線までの距離を返す。`measure` と `rasterize` は LF、CR、CRLF をそれぞれ 1 回の改行として扱う。連続する改行の間や、末尾の改行の後にできる空行、空列も数える。

| 組方向 | 組版領域の幅 | 組版領域の高さ |
| --- | --- | --- |
| 横書き | 最長行の送り幅を画素単位に切り上げた値 | 行数 × 1 em |
| 縦書き | 列数 × 1 em | 最長列の字数 × 1 em |

字形の輪郭は組版領域から張り出すことがある。縦書きでは文字数と列数から寸法を計算し、字形の有無は描画時に検査する。

縦書きでは、[Unicode の縦組み時の向き](https://www.unicode.org/Public/18.0.0/ucd/VerticalOrientation.txt)が `Tu` または `Tr` である文字について、書体の [`vert` による字形の置換](https://learn.microsoft.com/en-us/typography/opentype/spec/gsub)を優先する。小書き仮名や長音符などに専用字形がある場合は、その字形を正立させる。正立する漢字や英数字は元の字形を保つ。

専用字形を取得できない場合は、「、」「。」、一部の括弧、「…」「‥」に対応する [Unicode の縦組み用互換文字](https://www.unicode.org/Public/UCD/latest/ucd/UnicodeData.txt) を調べる。互換文字もない場合は「、」「。」を右上に 0.5 em ずつ移し、対象の括弧とリーダーを時計回りに 90 度回す。専用字形のない長音符「ー」も時計回りに 90 度回す。

### 輪郭と画素

1 em あたりの書体の単位数は [head の unitsPerEm](https://learn.microsoft.com/en-us/typography/opentype/spec/head) を用いる。空の輪郭でも字を送り、空の文字列では背景だけを返す。

文字ごとに `cmap` で字形を選び、[glyf の単純グリフ](https://learn.microsoft.com/en-us/typography/opentype/spec/glyf) の座標を順に読む。隣接する制御点の中点を補い、2 次ベジェ曲線をパラメータの等間隔な 8 区間に分ける。座標は各画素の 4 分の 1 を書体の単位数に対応付けた整数で表し、分割点の端数は 0 に向けて切り捨てる。

各軸の 1/4 と 3/4 の位置に標本点を取る。F5be の偶奇規則に従い、標本点から右に延ばした半直線と辺の交差数が奇数なら字形の内側と判定する。辺の y 座標の範囲は下限を含み上限を除く。文字が重なるときは内側にある標本点の和集合を取る。画素ごとに 4 点中の被覆点数を求め、`gui_rgba8888_source_over_alpha_mask` で文字色と背景色を合成する。作業用の標本配列は 1 画素あたり 4 バイトであり、合成時に同じ領域を出力画像に使う。

対象は [`cmap` の形式 4](https://learn.microsoft.com/en-us/typography/opentype/spec/cmap) で選べる基本多言語面の単純グリフである。基本多言語面の外にある符号位置は `UnsupportedCmapEncoding`、対応先のない文字は `MissingGlyphMapping` として扱う。`GuiFontRasterError::Font` は SFNT の原因と書体データ中のバイト位置を保持する。`rasterize` は画像外の部分を切り取り、画像外の文字にも同じ字形検査を適用する。

[字形の置換](../../stdlib/alloc/gui/font/sfnt/gsub.nepl)は `GSUB` の単一置換と、それを参照する拡張表に対応する。未対応の置換方式に遭遇した場合は、その文字に対する途中の置換を破棄し、互換文字または元の字形から配置を決める。表の範囲を超える参照や不正な字形番号は `MalformedGsubRecord` とし、原因となったバイト位置を返す。

改行を除き、Unicode の符号位置ごとに 1 字を割り当てる。複合グリフ、単一置換以外の GSUB、GPOS、`vmtx` による縦方向の字送り、カーニング、ヒンティング、結合文字の一体配置、縦中横、自動折り返しは未対応である。

### ホストの有無による画素の比較

[画素の比較試験](../../nodesrc/test_gui_font_pixels.js)は同梱の `HackGenConsoleNF-Regular.ttf` を、外部関数を持たない Wasm、Web のフォント取得 API、ネイティブのフォント取得 API の 3 経路で登録する。両ホストの呼び出しは Node.js 上で模擬する。80 × 40 画素と 104 × 72 画素の画像について、各経路の出力と Web のフレームへ転送した全バイトを照合する。

横書きの既存画像では [fontTools](https://fonttools.readthedocs.io/en/latest/ttLib/) から得た輪郭に基づく参照画像の SHA-256 を照合する。複数行の横書きや縦書きでは字形と位置を個別に指定し、JavaScript で各標本点から辺との交差を数えて期待画素を求める。単文字、英数字と和文の 2 行と 2 列、改行の種類、空行、空列、空白、句読点、括弧、長音符を検査する。未対応方向、寸法の範囲外、未登録の文字、複合グリフ、照合値の不一致、ホストの読み出し失敗では画像の公開を拒否する。

U+0020 と U+3000 には書体の送り幅を適用する。空白に識別用の輪郭を持つ書体でも、横書きと縦書きの両方で空白の画素は描画しない。

2026 年 12 月 29 日の検査では、複数行の寸法と描画、専用字形の選択、エラー時の動作を含む 134 件が通過した。画像を生成した 37 入力で、外部関数を持たない Wasm と、Node.js で模擬した Web およびネイティブの出力を比較し、計 1,393,152 バイトが一致した。

## Web プレビューのベクターフォント描画

[`text`](../../stdlib/platforms/gui/web/stdout_protocol.nepl) は末尾の引数が `str` なら本文をそのまま、`i32` なら十進表記を出力する。組方向を省くと `HorizontalLtr` になる。`VerticalRl` を指定すると縦書きになる。改行を含む文字列も 1 回の呼び出しで渡せる。文字サイズが 0 以下なら `GuiError::InvalidGeometry`、未対応の組方向なら `GuiError::Unsupported` を返す。

```neplg2
#target std
#import "core/gui" as *
#import "core/result" as *
#import "platforms/gui/web" as *

fn count_label %impure fn GuiPoint impure fn Rgba8888 Result unit GuiError \origin\color:
    text origin 16 GuiWebTextAlign::Left color 42

fn vertical_label %impure fn GuiPoint impure fn Rgba8888 Result unit GuiError \origin\color:
    text origin 16 GuiWritingMode::VerticalRl GuiWebTextAlign::Left color "春夏\n秋冬"
```

横書きでは原点の y が先頭行の上端、縦書きでは原点の x が先頭列の左端になる。`GuiWebTextAlign` の `Left`、`Center`、`Right` は、文字が進む方向に沿って組版領域の先頭、中央、末尾を原点に合わせる。縦書きでは上端、中央、下端に対応する。基準線の位置は書体の寸法から求める。

プレビューは [`font-preview.wasm` の NEPL 実装](../../web/gui/font-preview.nepl) で `fonts/HackGenConsoleNF-Regular.ttf` の輪郭を描画する。指定色と不透明度を用いて他の図形と命令順に合成する。書体の取得、字形の選択、描画、転送の失敗はエラーとして通知し、ビットマップフォントによる代替描画は行わない。F5nl は書体データの配置と描画命令の転送を確認した時点の記録である。

## Zenn 方針との対応

- platform 依存 resource access は `std/gui` と `platforms/gui/*` に閉じ込める。
- `core/gui` は no_alloc value、enum、struct、Result-friendly contract だけを持つ。
- 欠損や未対応は fallback せず、`Option` または typed `Result` として扱う。
- metrics、writing mode、font selection、glyph paint は raw number や string sentinel ではなく enum / struct で表す。
- error value と error display は分離する。
- 契約と現在の実装を文書で分ける。

## F5el real loop driver checkpoint

2026-06-18 の F5el では、std layer row tile RLE present host span operation presenter executor session turn virtual scheduler real loop driver boundary を追加する。`RealLoopDriverPolicy` は F5ef loop policy だけを保持し、F5ek step policy、scheduler policy、timer policy、backend executor、clock、queue を重複保持しない。`start` は F5ef `loop_step` と F5eg `loop_action_from_result` を 1 回ずつ呼び、`after_step` は F5ek result を `StateReady` / `YieldPending` / `Completed` として match する。`StateReady` は `loop_resume` へ戻し、`remaining_count == 0` は budget-yield semantics に従って yield action へ進め、error / completion / `CompleteAck` / fallback / silent no-op へ変換しない。

## F5em headless app-loop step checkpoint

2026-06-18 の F5em では、std layer row tile RLE present host span operation presenter executor session turn virtual scheduler headless app-loop step boundary を追加する。`HeadlessAppLoopStepPolicy` は F5el `RealLoopDriverPolicy` と F5ek `RealLoopStepPolicy` だけを保持し、F5ef loop policy、scheduler policy、timer policy、backend clock、executor backend、queue、platform API を直接保持しない。`start` は F5el `real_loop_driver_start` を 1 回だけ呼び、`advance` は previous `NeedInput` action と caller supplied F5ek input を受け、F5ek `real_loop_step` を 1 回、成功時だけ F5el `real_loop_driver_after_step` を 1 回呼ぶ。`Completed` は terminal output だけであり advance input ではない。`Complete` action は caller が `CompleteAck` を渡すまで `NeedInput` のまま保持し、F5em は ack を合成しない。`remaining_count == 0` は F5em で解釈せず、F5el / F5ec の budget-yield semantics に任せる。fallback と silent no-op は行わない。

## F5en bounded headless app-loop runner checkpoint

2026-06-18 の F5en では、std layer row tile RLE present host span operation presenter executor session turn virtual scheduler bounded headless app-loop runner boundary を追加する。これは fixed-slot script を使う deterministic test boundary であり、not long-running real backend loop である。`HeadlessAppLoopRunnerPolicy` は F5em `HeadlessAppLoopStepPolicy` と `max_advance_count` だけを保持し、F5ek / F5el の内部 policy、backend clock、executor backend、queue、platform API を保持しない。`HeadlessAppLoopRunnerScript` は 3 slot の `Option RealLoopStepInput`、`count`、`cursor` だけを保持し、slot hole、負 cursor、capacity 超過は `ScriptInvalid` として typed error にする。`InputMissing` は `NeedInput` に対する次 input が本当に存在しない場合だけ返し、`ClockDelta`、`ExecutorOutcome`、`CompleteAck` を合成しない。`BudgetExhausted` は `max_advance_count == 0` または bounded drain の budget を使い切った場合の terminal result であり、F5em `advance` を呼ばない。`Completed` は script を消費しない。fallback と silent no-op は行わない。

## F5eo backend clock delta checkpoint

2026-06-18 の F5eo では、std layer row tile RLE present host span operation presenter executor session turn virtual scheduler backend clock delta boundary を追加する。これは Web / native / bare / headless backend が取得した monotonic clock sample を、F5ek `RealLoopStepInput::ClockDelta` へ変換する pure std boundary である。`BackendClockPolicy` は `max_delta_ms` だけを保持し、`BackendClockSample` は caller supplied `monotonic_ms`、`BackendClockState` は previous `last_monotonic_ms` だけを保持する。sample / state は public value なので、`start` と `advance` は constructor を信用せず entry で再検査する。`start` は baseline state を返し delta を発行しない。`advance` は negative policy、negative sample、forged negative state、backward time、too-large delta を typed error として返し、error payload は policy / state / sample / previous / current / delta / max を回収可能な形で保持する。zero delta は no-op や error にせず `ClockDelta 0` として返す。delta が `max_delta_ms` を超えた場合は clamp せず `DeltaTooLarge` を返す。F5eo は actual clock source、sleep、timer backend、executor outcome、complete ack、queue、platform API、DOM、Canvas、minifb、video memory、fallback、silent no-op を実装しない。

## F5ep Web monotonic clock source checkpoint

2026-06-18 の F5ep では、Web formal monotonic clock source backend boundary を追加する。`platforms/gui/web/clock` は `nepl_gui_web.monotonic_clock_ms` の単一 `i32` return ABI を受け、0 以上を `performance.now` 由来の floored millisecond sample、-1 を unsupported、その他の負値を `BackendFailure` として扱う。Web worker は `performance.now` を呼んだ後、`Number.isFinite`、0 以上、`i32::MAX` 以下、integer 化後の妥当性を検査してから Wasm 境界へ返す。`i32::MAX` ms を超えた sample は wrap や clamp ではなく `BackendFailure` である。NEPL wrapper は negative sentinel を `GuiError` へ写した後だけ F5eo `BackendClockSample` constructor を呼ぶ。`Date.now`、`setTimeout`、`setInterval`、stdout protocol、polling loop、queue、DOM、Canvas、fallback、silent no-op は clock source として使わない。native / bare / headless の actual clock source は後続 slice で実装する。

## F5eq Headless scripted monotonic clock source checkpoint

2026-06-18 の F5eq では、Headless scripted monotonic clock source backend boundary を追加する。`platforms/gui/headless/clock` は deterministic headless / offscreen test 用の actual clock input source であり、wall clock ではなく fixed-slot script から F5eo `BackendClockSample` を 1 件ずつ返す。script は `Option BackendClockSample` の 3 slot、`count`、`cursor` だけを保持し、`count` は 0 から 3、`cursor` は 0 から `count`、slot は count に一致する `Some` / `None` shape でなければならない。constructor は raw i32 sample を F5eo constructor で検査してから保持し、poll も public script を信用せず count / cursor / slot shape / sample を再検査する。`cursor == count` は `Option::None` を返し、zero sample や delta を合成しない。timer、queue、host import、platform API、wall clock、fallback、silent no-op は使わない。native / bare actual clock source と long-running backend loop は後続 slice で実装する。

## F5er Native formal monotonic clock source checkpoint

2026-06-18 の F5er では、Native formal monotonic clock source backend boundary を追加する。`platforms/gui/native/clock` は `nepl_gui_native.monotonic_clock_ms` の単一 `i32` return ABI を受け、0 以上を native `Instant` 由来の monotonic millisecond sample、-1 を unsupported、その他の負値を `BackendFailure` として扱う。Rust `nepl-gui-native` 側は elapsed millisecond を `i32::MAX` 以下で検査し、超過は wrap や clamp ではなく backend failure sentinel にする。NEPL wrapper は negative sentinel を `GuiError` へ写した後だけ F5eo `BackendClockSample` constructor を呼ぶ。timer、sleep、queue、window loop、present、scheduler backend、minifb rendering、stdout protocol、fallback、silent no-op は clock source として使わない。bare actual clock source、native / bare scheduler backend、long-running real backend loop は後続 slice で実装する。

## F5es Bare formal monotonic clock source checkpoint

2026-06-18 の F5es では、Bare formal monotonic clock source backend boundary を追加する。`platforms/gui/bare/clock` は `nepl_gui_bare.monotonic_clock_ms` の単一 `i32` return ABI を受け、0 以上を embedding host が明示提供する monotonic millisecond sample、-1 を `Unsupported`、その他の負値を `BackendFailure` として扱う。Bare stdlib は universal wall clock を仮定せず、Web `performance.now`、native `Instant`、wall clock、timer、sleep、queue、window loop、present、scheduler backend、minifb rendering、stdout protocol、fallback、silent no-op を clock source として使わない。`nodesrc/run_test.js` の `nepl_gui_bare` 既定 import は doctest-only unsupported source であり hidden fallback や hidden mock ではない。native / bare scheduler backend、long-running real backend loop は後続 slice で実装する。

## F5et Native and Bare scheduler clock one-tick helper boundary

2026-06-18 の F5et では、Native and Bare scheduler clock one-tick helper boundary を追加する。これは not long-running scheduler backend であり、platform clock source が返した sample を F5eo `BackendClockPolicy` / `BackendClockState` と組み合わせ、F5eo `backend_clock_start` / `backend_clock_advance` へ渡す 1 tick 分の helper である。API は F5eo `BackendClockPolicy` そのものを受け、新しい scheduler policy、timer policy、loop policy を作らない。tick は `ClockDelta` を直接合成せず、F5eo が返す `BackendClockAdvance` を返す。start sample failure は policy と `GuiError`、tick sample failure は policy / state / `GuiError` を保持し、F5eo lower error は再分類せず lower error として保持する。timer、sleep、queue、while loop、present、minifb、Canvas、video memory、fallback、silent no-op は使わない。

## F5eu Native and Bare scheduler clock action input helper boundary

2026-06-18 の F5eu では、Native and Bare scheduler clock action input helper boundary を追加する。これは action input helper only であり、not long-running scheduler backend である。F5eg `YieldToClock` / `AwaitTimerAdvance` typed action payload と F5et `scheduler_clock_tick` を接続し、success payload は original action、新しい `BackendClockState`、F5eo 由来の F5ek `RealLoopStepInput` を保持する。error payload は original action、input clock state、lower platform scheduler clock error を保持する。general `LoopAction`、`ExecuteHostAction`、`Complete` は受け取らず、`ExecutorOutcome` や `CompleteAck` は合成しない。timer、sleep、queue、while loop、present、minifb、Canvas、DOM、video memory、fallback、silent no-op は使わない。

## F5ev Native and Bare scheduler executor outcome input helper boundary

2026-06-18 の F5ev では、Native and Bare scheduler executor outcome input helper boundary を追加する。これは backend-facing input boundary であり、not long-running scheduler backend である。F5eg `ExecuteHostAction` typed payload と caller supplied `Result unit GuiError` outcome を受け、F5ek `RealLoopStepInput::ExecutorOutcome` へ total packaging し、original action と一緒に保持する。helper は does not return Result であり、typed action と explicit outcome が渡された時点で unsupported path は型で除外される。`YieldToClock`、`AwaitTimerAdvance`、`Complete` は対象外であり、`ClockDelta` や `CompleteAck` は合成しない。F5ei executor complete、F5ek real loop step、action sink / driver、support validation、timer、sleep、queue、while loop、present、minifb、Canvas、DOM、video memory、fallback、silent no-op は使わない。

## F5fg Native presenter operation identity input boundary

2026-06-18 の F5fg では、Native presenter operation identity input boundary を追加する。これは presenter-facing input boundary であり、not long-running scheduler backend である。F5ev is the scheduler step input boundary; F5fg is the native presenter-facing identity input boundary. F5fg は typed `ExecuteHostAction` payload だけを受け、action owner を F5ev ready payload に移す前に borrowed accessor で pending span operation identity を読む。

identity は `GuiRgba8888RowTileRlePresentHostSpanOperation` の `WindowBegin`、`WindowRunSpan`、`WindowEnd`、`OffscreenBegin`、`OffscreenRunSpan`、`OffscreenEnd`、`DeviceBegin`、`DeviceRunSpan`、`DeviceEnd` を保持する。scheduler completion payload は `gui_native_scheduler_executor_input` を再利用して作り、F5fg では `RealLoopStepInput::ExecutorOutcome` を再実装しない。backend execution、raw status mapping、scheduler step、queue、timer、window loop、minifb、Canvas、DOM、video memory、fallback、silent no-op は使わない。

## F5ew Native and Bare scheduler executor one-step bridge boundary

2026-06-18 の F5ew では、Native and Bare scheduler executor one-step bridge boundary を追加する。これは backend-facing one-step bridge であり、not long-running scheduler backend である。Native は `GuiNativeSchedulerExecutorInputReady`、Bare は `GuiBareSchedulerExecutorInputReady` と borrowed F5ek policy を受ける。ready payload の original `ExecuteHostAction` を `LoopAction::ExecuteHostAction` として包み、packaged `RealLoopStepInput::ExecutorOutcome` input と一緒に F5ek `real_loop_step` へ 1 回だけ渡す。戻り値は F5ek の `Result RealLoopStepResult RealLoopStepError` をそのまま返し、success / failure outcome、`ClockDelta`、`CompleteAck`、unsupported error は合成しない。action sink / driver、support validation、clock / timer helper、queue、while loop、present、minifb、Canvas、DOM、video memory、fallback、silent no-op は使わない。

## F5ex Native and Bare scheduler host action executor backend bridge

2026-06-18 の F5ex では、Native and Bare scheduler host action executor backend bridge を追加する。これは typed `ExecuteHostAction` から actual platform host import へ進む backend-facing boundary であり、not long-running scheduler backend である。`ExecuteHostAction` は general `LoopAction` に戻さず、borrowed accessor で `execute` と pending span operation を読む。platform bridge は pending operation の variant を wildcard なしで網羅し、begin / run / end のいずれかの host import を 1 回だけ呼ぶ。host status は `Result unit GuiError` に変換し、`Unsupported`、`InvalidCommand`、`ResourceExhausted`、`BackendFailure` などの typed error として返す。Bare embedding host が executor ABI を提供しない場合も fallback や silent no-op にはせず、`Unsupported` を `Result` として返す。

F5ex の current implementation は、`platforms/gui/native/scheduler_host_executor` と `platforms/gui/bare/scheduler_host_executor` である。これらは operation 実行 outcome を F5ev `scheduler_executor_input` に包み、F5ew `scheduler_executor_step` へ渡す。F5fj 以降の native は `window_presenter_session_begin` / `window_presenter_session_run` / `window_presenter_session_end` を formal import 名とし、F5fk 以降の bare は `display_presenter_session_begin` / `display_presenter_session_run` / `display_presenter_session_end` を formal import 名とする。F5ex/F5fj/F5fk は F5ev/F5ew を再利用するため、scheduler completion の authority は F5ek/F5dt 側に残る。long-running scheduler loop、queue、while loop、timer wait、present loop、FHD 60fps 実測、2D compositor drain、minifb / DOM / Canvas / video memory 操作、old action sink / driver、fallback は後続 slice で扱うか、禁止された責務として保持する。

## 必須 contract

### Font identity

Font identity は表示名や path suffix ではなく、登録済み resource と face index から作る。

```text
GuiFontFaceId:
    raw i32

GuiGlyphId:
    raw i32

GuiFontResourceId:
    raw i32

GuiResourceHash:
    raw i32

GuiFontResourcePath:
    path str

GuiFontResourceRequest:
    path GuiFontResourcePath
    face_index Option i32
    expected_hash Option GuiResourceHash
    decode_policy GuiFontDecodePolicy

GuiFontRegisteredFace:
    resource_id GuiFontResourceId
    face_id GuiFontFaceId
    selected_face_index i32
    resource GuiFontResourceBytes
    metadata GuiSfntMetadata
```

`face_index` は collection font の face 選択を明示する。存在しない face index は先頭 face へ fallback せず error にする。

この文書で public name として使う font identity は `GuiFontFaceId`、`GuiGlyphId`、`GuiFontResourceId`、`GuiResourceHash`、`GuiFontResourcePath` に統一する。古い設計文書に残る `FontFaceId`、`GlyphId`、`ResourceHash` は同じ概念の旧表記であり、新規実装では使わない。

`GuiFontResourcePath` の `path str` は typed resource path string であり、display name、family name、path suffix、browser-provided font name の authority ではない。

`GuiFontResourcePath` の canonical 表記は leading slash を持たない resource path である。初期 bundled fixture は `fonts/HackGenConsoleNF-Regular.ttf` と表す。Web VFS の内部 file path はこの canonical path に `/` を 1 つだけ前置した `/fonts/HackGenConsoleNF-Regular.ttf` であり、public font identity ではない。Resource lookup は canonical path 全体の一致で行い、`HackGenConsoleNF-Regular.ttf` のような suffix match、font family name、browser-provided display name を authority として使ってはならない。

Resource path の normalization は platform boundary で一度だけ行う。空 path、absolute path、backslash、empty segment、`.`、`..` は typed error として拒否し、別 path へ推測変換しない。

F5nm 以降、target-independent な font resource data contract の `gui_font_resource_path_validate_result` はこの rejection set を `GuiFontResourcePathErrorKind` として返し、compatibility constructor の `gui_font_resource_path_result` は同じ失敗を `GuiError::InvalidCommand` へ写像する。F5no 以降、この data contract の実体は `alloc/gui/font/resource` が所有し、`std/gui/font_resource` は既存 std import path の facade として再公開する。

F5no 以降、`alloc/gui/font/registered_face` の `GuiFontRegisteredFace` は `GuiFontResourceBytes` owner、checked `GuiFontResourceId`、checked `GuiFontFaceId`、SFNT metadata、metadata 由来 selected face index を同時に保持する。`GuiSfntMetadata` と ids だけで registered face owner を偽造できないように、owner には module-private proof を含める。これは global registry table や font family selection ではなく、formal font engine が同じ bytes owner と selected face を後続 layout / rasterizer へ渡すための境界である。

`GuiFontRegisteredFace` は `SfntOnly` decode policy だけを受け入れる。`SfntAndWoff` / `AllSupportedContainers` は WOFF decode 境界が来るまで `UnsupportedDecodePolicy` として parse 前に拒否し、resource owner を error に保持する。SFNT parse failure は `GuiSfntParseError` を保持し、fallback face selection や browser / OS font API へ進まない。

F5np 以降、`alloc/gui/font/registered_face_table` の `GuiFontRegisteredFaceTable` は `GuiFontRegisteredFace` を消費して、resource id / face id の table membership を表す。table は `GuiFontRegisteredFaceRecord` という Copy metadata record だけを保持し、`GuiFontRegisteredFaceTableEntry` が実 `GuiFontRegisteredFace` owner を保持する。成功時は table と entry owner を同時に返すため、metadata record だけが残って bytes owner を失う partial registration を作らない。

F5np の table registration は `DuplicateResourceId` と `DuplicateFaceId` を `vec::push` より前に拒否する。push failure は `TablePushFailed` として table と rejected face owner を回収できる。record projection は `GuiFontRegisteredFace` から resource metadata と SFNT metadata / metrics を再導出し、selected face index、face count、units per em、glyph count、byte length、decode policy を fail-closed に検査する。これは font family selection、text shaping、layout / rasterization / presentation の完成ではない。browser `FontFace`、Canvas `fillText`、OS font handle、display name authority、path suffix fallback は table membership の evidence ではない。

F5nq 以降、`alloc/gui/font/registered_face_glyph_lookup` は `GuiFontRegisteredFaceTableEntry` を借用し、table layer の entry validator が entry record と face owner から再導出した record を全 field で照合してから `gui_sfnt_lookup_glyph_id` を 1 回だけ呼ぶ。成功時は `GuiFontRegisteredFaceGlyphMapping` として table record、code point、`GuiGlyphId` の Copy evidence を返す。失敗時は owner を消費せず、同じ record、code point、`GuiSfntParseError` または `GuiFontRegisteredFaceTableEntryValidationError` を `GuiFontRegisteredFaceGlyphLookupError` として返す。glyph lookup error は shared validation payload を直接保持し、`InvalidFaceProjection` と `RecordMismatch` を失わない。F5nq は selected face index を table membership 由来の authority とし、resource request、display name、path suffix、browser / OS font API を glyph lookup authority にしない。

F5nq は text shaping、layout、hmtx / glyf lookup、glyph mask、rasterization、render2d、Web compositor presentation を完成させない。`GuiFontRegisteredFaceTable` の Copy record だけ、browser `FontFace`、Canvas `fillText`、host text measurement、fallback font は glyph lookup success evidence ではない。

F5nr 以降、`alloc/gui/font/registered_face_horizontal_metric_lookup` は借用した `GuiFontRegisteredFaceTableEntry` と F5nq の `GuiFontRegisteredFaceGlyphMapping` を同時に受け取る。table layer の entry validator が返す canonical record と mapping record を照合し、同じ entry owner の bytes、canonical selected face index、mapping 内の `GuiGlyphId` だけを使って `gui_sfnt_lookup_horizontal_metric` を 1 回だけ呼ぶ。別 entry 由来の mapping は hmtx parse 前に `MappingRecordMismatch` として拒否する。

成功時の `GuiFontRegisteredFaceGlyphHorizontalMetric` は mapping と raw font-unit `GuiSfntHorizontalMetric` を保持する Copy evidence である。失敗時の `GuiFontRegisteredFaceHorizontalMetricLookupError` は entry record、mapping、optional table entry validation error、optional `GuiSfntParseError` を保持し、entry owner を消費しない。`MissingTable`、`MalformedHmtxRecord`、`MissingGlyphMetric` は fallback や host measurement に置換せず typed lower error として保持する。F5nr は scaling、text shaping、layout、glyf lookup、rasterization、render2d、platform API、Web presentation を完成させない。

F5ns 以降、`alloc/gui/font/registered_face_simple_glyph_lookup` は借用した `GuiFontRegisteredFaceTableEntry` と F5nq mapping を受け、shared entry validation と mapping record 照合の後に、registered face が登録時から保持する `GuiSfntMetadata` を使って point-stream source を 1 回だけ解決する。success の `GuiFontRegisteredFaceSimpleGlyphPointStream` は mapping と、canonical `glyf` table record / `GuiSfntSimpleGlyphPointStream` を束ねた `GuiSfntSimpleGlyphPointStreamSource` の Copy evidence を保持する。別 entry 由来 mapping は `glyf` read 前に拒否し、SFNT metadata、cmap、hmtx lookup を再実行しない。

point stream 内の offset / length は registered face bytes 内 `glyf` table に対する範囲であり、source evidenceもbytes ownerではない。後続 point decode / path construction は同じ entry と F5ns evidence を借用し、entry validation と mapping record を再照合してからbytesを読む。entry close後のCopy sourceだけをoutline authorityとして使ってはならない。`MissingTable`、`UnsupportedLocaFormat`、`MalformedGlyfRecord`、`MissingGlyphOutline`、`UnsupportedGlyphOutlineFormat` はtyped lower errorとして保持し、fallback glyphやhost font APIへ切り替えない。F5nsはpoint coordinate decode、path construction、metricとの結合、scaling、shaping / layout、rasterization、render2d、platform presentationを完成させない。

F5nt 以降、`alloc/gui/font/registered_face_simple_glyph_reader` は同じ entry と F5ns evidence を借用し、entry / mapping provenance、face-owned metadataのcanonical `glyf` record、source topology glyphを再検証した後、source evidenceからlogical pointを順次復元する。登録時 metadata、topology、flag / coordinate rangeを再解析しない。sequential cursorはsource identity、logical index、raw flag cursor、active repeat run、x / y byte cursor、累積座標、contour endpoint cursorを保持し、raw cursor constructorを公開しない。registered cursorはF5ns evidenceとlower cursorを一体化し、stepは別source/evidenceを受けず`entry + cursor`だけで進む。各stepは償却O(1)、全point / contourはO(p + c)である。既存random-access point APIと、それをpointごとに呼ぶ旧outline drainはO(p^2)となるため、新しいfull outline / path pipelineの基盤にしてはならない。

F5nu 以降、`alloc/gui/font/registered_face_simple_glyph_collection` はF5nt reader cursorと既存`GuiSfntSimpleGlyphOutlinePointStreamItemCollection` ownerを一体化し、1 stepにつき1 logical pointだけをclassified itemへ変換してcollectionへ追加する。startはregistered evidence validationをallocationより先に行い、foreign evidenceではstorageを確保しない。capacityはsource topologyのexact point countから導出し、caller-supplied item limitを超える場合はtyped allocation errorを返す。stepはownerを消費し、p回の`Collecting owner`の後、次のEnd stepで`Completed collected_owner`を返す。push失敗ではcollectionを回収してpre-step cursorへ戻すため、retryで同じpointを再decodeし未commit pointを飛ばさない。owner-bearing terminal / errorはnon-Copyであり、errorはborrowed metadata accessor、consuming owner recovery、freeを公開する。reader / collection push / completion invariant failureはcollection ownerを失わず、全point収集はO(p + c)、追加storageはO(p)とする。completed ownerはF5ns evidenceとclassified collectionを保持し、既存contour/path consumerが借用できるが、このphaseではpath command、metric join、scale、shaping / layout、rasterization、render2d、platform presentationへ進まない。

F5nv 以降、`alloc/gui/font/sfnt/glyf_span_index`はcompleted classified point collectionを消費し、contour spanを一度だけ順次導出するindexed collection ownerを作る。既存`gui_sfnt_simple_glyph_outline_point_stream_item_collection_contour_span`は1 lookupごとにcollection全体を走査するため、path actionごとに使用するとO(a * p)になる。新しいfull path pipelineはこのfull-scan lookupを使わず、F5nv indexのO(1) span lookupをauthorityとする。

builder ownerはcollection、exact contour-capacityのspan storage、next point index、next contour index、current contour start indexを所有する。startはcomplete collection invariantとcaller contour limitを検査してからspan storageを確保する。point stepはcollection itemをindex順にexactly once読み、point index、glyph、point由来kindを検証し、endpoint itemのときだけ1 spanを追加して同じbuilder owner型を返す。p回のpoint step後、別のcompletion APIがitemを読まずcontour count、final endpoint、span len / capを検証し、non-Copy indexed collection ownerへ移す。pointが残るcompletion、または完了済みbuilderへのpoint stepはtyped progress errorとする。resourceを二重に持つownerをterminal enumへ包まず、各APIが一種類のownerを直接返す。read / payload validation / push / completion failureはcollectionとpartial indexを失わないowner-bearing typed errorとする。

indexed ownerはcollectionとspan storageを分離せず、borrowed collection accessorと`&indexed_owner + contour_index`だけを受けるO(1) checked span lookupを公開する。lookupは`vec::get`をexactly onceだけ使い、collection item readと旧full-scan helperを呼ばない。全index buildはpoint数pとcontour数cに対してO(p + c)、追加storage O(c)である。F5nvはregistered provenance、path action、outline storage、path command、metric join、layout、raster / render2d、platform、fallbackへ進まない。F5nwはF5nu completed ownerをF5nv indexed ownerへ移すregistered adapterを追加し、その後のpath scanはindexed span以外のspan discoveryを禁止する。

F5nw 以降、`alloc/gui/font/registered_face_simple_glyph_collection`はF5nu completed ownerのevidenceとcollectionをprivate transferで同時にF5nv builderへ移す。従来のpublic `gui_font_registered_face_simple_glyph_collected_owner_take_collection`は削除し、collectionだけをprovenanceから分離するpublic APIを残さない。index start、point step、completionの各失敗はevidenceとcollectionまたはpartial indexを含むownerを回収可能にし、登録済みfaceとの対応を失わない。成功した`GuiFontRegisteredFaceSimpleGlyphIndexedOwner`はregistered evidenceとF5nv indexed ownerを同じnon-Copy ownerに束ね、lower ownerやraw collectionを取り出すconsuming accessorを公開しない。

entry、mapping record、canonical `glyf` table、source glyphの検証は`alloc/gui/font/registered_face_simple_glyph_provenance`の独立したCopy validation result / typed errorをauthorityとする。readerはshared errorをreader errorへ明示的にmappingし、index startはshared errorを保持したまま元completed ownerを返す。reader固有cursor identityはshared provenanceとは分離する。

同phaseではexisting `sfnt/glyf`のpoint、edge、curve、event実装を、checked spanを明示的に受けるpure coreと旧full-scan adapterへ分割する。`alloc/gui/font/sfnt/glyf_indexed_path`はこのshared coreだけを呼び、検証ロジックを複製しない。checked-span contour stepはcursor glyphに加えてcursor contour indexとspan contour indexをevent lookup前に照合し、不一致を`CursorContourMismatch`として返す。`alloc/gui/font/registered_face_simple_glyph_indexed_path`はregistered indexed owner、policy、private traversal stateを同じnon-Copy ownerに束ねる。stateは`PendingContour contour_index`、`ActiveContour span cursor`、`Completed`のenumで表し、public step / drainはこのownerだけを消費して返す。`PendingContour`を最初に進めるときだけF5nv index lookupをexactly once行い、同じspanをcontour終了まで再利用する。budget drainは`Completed`判定、budget 0判定、stepの順であり、nonterminal budget 0はlookupとcollection readを行わない。budget結果は常に1つのpath ownerとCopy status `Emitted sink_step` / `Completed` / `StepBudgetExhausted`を返し、owner-bearing variantを複数持つterminal enumにはしない。これによりcallerはstatusを読んでから唯一のownerを回収できる。1 sink step成功時だけbudgetを1消費する。F5nwはeventを`gui_sfnt_simple_glyph_path_sink_step_from_contour_step`へ渡すところまで含み、off-curveと`KeepOpen` / `EmitCloseAfterFinalEvent` policyを既存pure projectionで適用する。座標一致からclosureを推測しない。

F5nwのindex buildと全contour sink-step traversalはpoint数p、contour数c、sink step数aに対してO(p + c + a)、storage O(c)である。F5nwはindexed contour sink-step traversalまでを完了境界とし、既存path action cursor / summary、endpoint / edge / command tag drain、command value / stream、stroke provenanceのindexed owner移行はF5nxで行う。F5nx完了前にそれらをnew full path pipelineの完了と扱わない。

F5nx以降のnew registered path storage pipelineは、F5nwが保持するregistered evidence、collection、contour span indexをsource authorityとして継承する。action、outline storage、command storage、stroke provenanceの各phaseは別のnon-Copy owner型で表し、前phase ownerを消費して次phase ownerを返す連続owner chainとする。全phaseを1つの巨大enum ownerへ格納せず、どのphase ownerもregistered authorityを内部に保持する。raw collection、lower indexed owner、path owner、storageだけを分離するpublic consuming accessor、phase ownerのpublic constructor、別glyph由来resourceをpairingするpublic APIを提供しない。

F5nxはF5nwで完了済みのshared provenance validationを再実行して別authorityを作らない。F5nxcでoutline storageを確保する前には、継承したcompleted action ownerから導出したglyph / contour / point / edge / command capacityとcaller limitだけを検査する。allocation後の各phaseは同じregistered authorityを輸送し、foreign collectionやCopy summaryを再注入してprovenanceを再構成しない。失敗時はlower error metadataをowner回収前に読み、同じphase ownerを回収可能なtyped errorを返す。

F5nxのbudget resultは各phaseで唯一のownerとCopy statusを持つ。owner-bearing terminal variantを複数作らない。budget単位はphase-localなsuccessful operationであり、terminal確認、budget 0確認、最大1 operationの順で進む。terminalはbudget 0より優先され、nonterminal budget 0はlookup、read、allocation、pushを行わない。action phaseではPrimaryとTailを別operationとして数え、TailがNoActionでも省略しない。全migration完了後のindex build、action、storage、command、stroke source traversalは合計O(p + c + a)、追加storage O(p + c + a)である。

F5nxbのregistered action summaryは、registered indexed ownerとborrowed sink policyだけをpublic start入力とする。同じcall内でindexed ownerのcollectionからcanonical outline capacityをCopyし、F5nxa action ownerとzero apply stateを作る。途中まで進んだF5nxa owner、caller supplied apply state / capacity / summary、raw path ownerをsummary startへ渡すpublic APIは提供しない。

summary ownerはF5nxa action owner、canonical capacity、apply state、private phaseを一体所有する。phase payloadはRunning Option last-status、Rejected reason、Completed concrete last-statusであり、terminal phaseとterminal metadataを別fieldにしない。旧collection-backed consumer summaryのCopy continuation / advanceは保持しない。EmitEvent、Reject、CloseContour、NoActionのpure state更新だけはshared apply helperをexactly once再利用する。Rejectはparse failureではなくdomain terminalであり、更新済みreject countとstatusをcommitした後、同じsink stepのTailと後続pathを消費しない。CompletedはF5nxa full-path progressだけをauthorityとし、contour-local close / no-actionから推測しない。F5nxa progressはprivate action stateのNeedSinkStepとTailPendingをActive、CompletedだけをCompletedへ写す。lower pathがfinal Primary後にCompletedでもTailPendingはActiveであり、final Tailを適用するまでsummary completionへ進まない。

summary budgetはterminal、remaining stepsが0以下、最大1 actionの順で進む。non-reject actionを適用したcallはApplied statusを返し、final Tail適用後のowner phaseはCompletedになる。次回budget callはbudget値に関係なくCompletedを返す。Reject適用callはRejected reasonを返し、以後のbudget callもlower actionを進めずRejectedを返す。budget resultは常に唯一のsummary ownerとCopy statusを持つ。F5nxcへ渡せるauthorityはCompleted phaseをchecked sealしたcompleted ownerだけであり、Rejected ownerはdiagnostics / free専用とする。completed / rejected terminal ownerはlast apply statusを非optionalで返し、rejected ownerだけがreject reasonを非optionalで返す。

F5nxcのregistered outline storage allocationは、F5nxb completed ownerとborrowed outline storage limitだけをpublic inputとする。completed ownerからcanonical capacityをCopyし、既存のtyped outline storage allocatorをexactly once呼ぶ。success ownerはcompleted ownerとallocated storageを分離不能にnested ownershipで保持し、caller supplied capacity、apply state、old collection-backed drain summary、F5an storage ownerを受けない。allocation failureはlower allocation errorと元completed ownerを同じmove-only errorに保持し、lower kind / capacity / limit / capacity checkをborrowで読んだ後にcompleted ownerをexactly once回収またはfreeできる。

F5nxc limit判定のprecedenceはcontour、point、edge、commandで固定する。contourが失敗した場合はlater limit値に関係なくContourCapacityExceeded、contourが通りpointが失敗した場合はlater値に関係なくPointCapacityExceeded、contour / pointが通りedgeが失敗した場合はcommand値に関係なくEdgeCapacityExceeded、先行3項目が通りcommandが失敗した場合はCommandCapacityExceededを返す。各first-failing fieldのpositive-low、zero、negativeはすべてcapacity exceededであり、0以下をunlimitedとして扱わない。全項目がexact以上の場合だけallocationへ進む。

F5nxc ownerはcanonical capacity、apply state、concrete last status、storage capacity、scalar slot count / len / cap、typed full invariant checkのCopy projectionとfreeだけを公開する。completed ownerやraw storageを単独でtakeするAPIは提供しない。full invariant checkはValidまたはtyped invalid kindであり、canonical capacity shape、completed capacityとstorage capacityのglyph、contour、point、edge、path command pair、path command count、scalar slot count、empty len、exact capのどこが不一致かを区別する。F5nxd以降はF5nxc owner全体をconsuming transitionへ渡し、owner-bound storage operationを通して進める。public raw splitやcallbackによるauthority分離は行わない。

F5nxd contour endpoint populationはF5nxc owner全体を消費し、F5nxcのempty invariantをstart時にexactly once検査した後、endpoint population固有ownerへauthorityを移す。最初のendpoint commit後はstorageがemptyでなくなるため、F5nxc invariantを継続状態の検査に再利用しない。F5nxdはActive cursor/previous endpointまたはCompleted cursor/last endpointをprivate stateとして持ち、capacity identity、ContourEndpoint cursor、storage len/cursor next、previous endpointをphase固有invariantで検査する。

F5nxd stepはregistered contour span indexだけをsourceとし、next contour spanをowner-bound O(1) lookupでexactly once読み、span end point indexからtyped endpoint slotを作り、F5nxc owner-bound pushをexactly once呼ぶ。success/errorの双方がsame registered authorityを保持する。byte-backed endpoint read、raw collection traversal、caller supplied endpoint、raw storage take/refは使わない。checked completed sealだけがF5nxeへ渡せるauthorityであり、F5nxdはPointX cursorを開始しない。

F5nxe PointX populationはF5nxd checked completed endpoint ownerだけをpublic start inputとする。外部collection、capacity、cursor、point index、PointX slotを受けない。start全体の失敗優先順位はcompleted endpoint invariant、canonical point countとowner-bound collection item count、checked PointX cursor construction、PointX phase invariantの順である。phase invariant内部のinvalid kind順位とは別の契約であり、先行start stageが失敗した場合は後続stageを評価しない。success ownerはF5nxd completed ownerとprivate `Active cursor | Completed cursor` stateをnested ownershipで保持し、raw collection/storage/indexed ownerを分離するpublic APIを持たない。

start error kindは`EndpointCompletionInvariantInvalid | CollectionItemCountMismatch | CursorStartFailed | PhaseInvariantInvalid`である。errorは元F5nxd completed owner、kind、endpoint invariant check、expected/actual item count、optional cursor error、PointX phase invariant checkを保持する。metadataはowner takeより先にborrowで読み、ownerはexactly once回収するかerror全体をfreeする。sealed collectionはregistered authorityとcollection ownership、collectionのcapacity/count/len/cap整合を保持するが、各item payloadのglyph/index/kindを事前保証しないためF5nxe stepが必ず再検証する。

PointXのlogical item indexは`cursor.next - cursor.start`だけから導出する。storage progressは`storage len == contour count + logical item index`であり、absolute scalar indexをcollection item indexとして使わない。stepはterminal確認、budget 0以下、owner-bound item read exactly once、item glyph/index/kind validation、typed PointX slot construction、owner-bound PointX push exactly onceの順で進む。1 successful operationはitem validationとpushを完了した1 point commitである。read、validation、push failureではcursor next、storage len、logical item indexを変更せずsame F5nxe ownerを回収できるtyped errorを返す。lower PointX push errorが返すstorageはfailure前と同じlenでなければならず、F5nxeは回収ownerを再構築した直後にphase invariantを再検査し、その結果をpush errorの`recovered_invariant` metadataへ保持する。read、identity validation、already completed errorではこのmetadataは`None`である。0以下のbudgetではread/pushを行わず、Completedはbudgetより優先する。

最終PointX push callは`Pushed slot`を返しつつ返却ownerをCompletedへ遷移させ、次のbudget callは値に関係なくCompletedを返す。checked completed sealはCompleted stateかつphase invariant Validの場合だけrunning owner全体をnested ownershipで保持するF5nxe completed ownerを返す。F5nxeはPointY cursorを開始せず、F5nxfだけがF5nxe completed ownerを入力authorityとしてPointY phaseを開始する。byte-backed coordinate再読取、旧F5ar外部collection drain、path traversalによる座標再導出、fallback、silent repair、panic、unreachable、PointY/edge/command/stroke/raster/render/platform APIをF5nxeから呼ばない。

F5nxfはF5nxe completed ownerを分解せず、owner-bound item readで得たlogical pointのyだけをPointY regionへcommitする。PointY cursorのlogical indexは`next - start`、期待storage長は`contour_count + point_count + logical index`であり、PointX region全体の完了を省略できない。item glyph/index/kindはpush前に再検証し、read/push failureはsame registered authorityと失敗前cursorを保持する。最終push後はCompletedとなるがEdge cursorは開始せず、checked completed PointY ownerだけをF5nxgへ渡す。

F5nxgはchecked completed PointY owner全体をauthorityとしてEdge region cursorを開始する。`PendingContour`だけがowner内indexed sourceからcontour spanをO(1) lookupでexactly once取得し、`ActiveContour`は保存済みchecked spanを各edgeで再利用する。edge scalarはlogical point順にcontour owner indexを保持し、2 contours / 4 pointsでは`0, 0, 1, 1`となる。contour終端のwrapはexisting checked-span edge coreだけで解決し、endpoint marker走査、full scan、raw collection/storage splitを行わない。budget 0以下はlookup/pushを行わず、Completedはbudgetより優先する。lookup/read/push failureはsame registered authorityと失敗前stateを保持し、checked sealだけがF5nxhへ渡る。

F5nxhはF5nxg checked completed Edge owner全体だけを入力authorityとしてPathCommandTag regionを構築する。外部collection、capacity、cursor、span、edge、event、tag scalarを受け取らない。private stateは`PendingContour(contour_index, expected_start, cursor) | ActiveContour(checked_span, expected_start, cursor) | Completed(cursor)`であり、`PendingContour`だけがowner-bound indexed span lookupをexactly once行い、`ActiveContour`は保存済みspanを再利用する。startのfail-fast precedenceはEdge completion invariant、checked PathCommandTag cursor construction、PathCommandTag phase invariantの順である。

F5nxiはF5nxh checked completed PathCommandTag owner全体だけを入力authorityとし、registered command value lookup、bounded cursor、stream preparationを一つのowner chainへ統合する。command valueはlogical command indexに対応するstored tagとowner-bound checked-span event sourceを照合して得る。cursorはnext/endを保持し、summaryは`total_count`、各command kind count、`last_path_command_index`を保持する。初期summaryは全countが0、lastが-1であり、全drainの計算量はO(command + contour)、追加領域はO(1)である。

budgetはCompleted、remaining 0以下、最大1 lookup/summary commitの順に判定する。failureはsame completed PathCommandTag authority、失敗前cursor、失敗前summaryをtyped errorへ保持する。checked sealはcursor end、summary total、kind count合計、last index、phase invariantを検査し、completed prepare ownerだけをF5nxj command sink plan / allocation / writerへ渡す。raw collection/storage split、caller supplied tag/event/value、sink mutation、stroke、raster、render、platformへ進まない。

F5nxjはF5nxi checked completed prepare owner全体だけを入力authorityとし、`PlanReady -> Allocated -> Writing -> Completed`のregistered outer ownerでcommand sink plan、scalar storage allocation、writer completionを連結する。planはF5nxi summaryからchecked算術で導出し、旧prepare terminalやcaller supplied countをauthorityにしない。legacy F5ay/F5az/F5baのstorage-only capacity算術、2本のVec allocation、command scalar append algorithmは変更せず再利用するが、plan、storage、writerをregistered source ownerから分離してtake/pairingできない。

F5nxk authority adapterはF5nxj completed owner全体を保持する。command metadataとindexed contour spanを照合した後、sealed registered authorityから同じspanをowner-bound curve coreへexactly once渡し、sink eventはcurveからpure projectionする。command value、span、curve、eventを同じCopy commandへ束ね、raw collection、nested source、writerを公開しない。stroke metric provenance drainはsummary由来のexact draw capacityを持ち、terminal-before-budget、1 step 1 command、push-success-before-commitを守る。checked sealはcursor、kind counts、metric count、Vec len/capを再検査し、sealed ownerからCopy provenanceをO(1)で読む。actual numeric metric joinは後続とする。

F5nxlではF5ku actual metric ownerをopaque authorityとして扱い、count summary、owner-bound O(1) metric read、single freeだけを公開する。production checkpoint bridgeはcompleted legacy writerを消費してrequest / plan / cursor / metric drainを有限budgetで完走し、private段階の失敗ownerを公開errorから分離しない。registered transitionはsourceを成功checkpointまたは失敗errorと一体所有する。registered joinはF5nxk provenanceとactual metricを同じowner-bound metric indexで照合し、kind、segment index、line / quadratic座標、stroke widthが一致したCopy joined recordだけを返す。raw Vec / plan owner split、caller-supplied metric、checked commandからのstroke width推測、legacy full scanは禁止する。Line / Quadratic writer runtimeだけをregistered drawable fixtureやjoin完成と見なしてはならない。

F5nxmはF5nxl join ownerを唯一のmove-only authorityとして、一件ずつ既存F5kx offset geometryへ射影する。registered型をF5kxへ逆importせず、中立Copy provenanceとactual metric projectionだけを渡す。F5kxのprovenance guard、normal、finite guard、stroke width照合、quadratic partial degeneracyを再利用し、topology、source curve、normal、offset端点をCopy結果に保持する。geometry失敗では進行済みownerとrejected joined valueを同じtyped errorに残し、terminal-before-budgetとsingle freeを維持する。

join stepはterminalをbudgetより先に判定し、budget exhaustedではauthorityとcursorを変えない。進行時はprovenance、actual、provenance metric indexとactual segment index、variant、checked curve座標、canonical stroke widthの順に検査し、成功後だけcursorをcommitする。path command indexはMove / Skipを含むcommand列の独立metadataであり、draw/metric列のsegment indexとは比較しない。失敗errorは同じmove-only join ownerを回収可能に保持する。

join開始はF5nxk completed authorityを一度だけ消費してregistered source、sealed provenance、actual checkpointを一体化し、metric / Line / Quadratic countとactual storage shapeを走査前に検査する。canonical stroke widthは同じactual buildへ渡したpaintから保持し、actual値から期待値を作らない。開始失敗はbuild failureまたはpost-build mismatchの全authorityをowner-bearing errorに保持する。

Writingはcompleted prepare authorityをborrowしたowner-bound read-atとprivate cursorを使い、Completed、remaining 0以下、command read、legacy writer push、cursor commitの順に高々1commandを処理する。allocation/start/read failureはmetadataを読むまでregistered authorityを保持し、回収またはsingle freeできる。multi-scalar push途中のfailureはlegacy owner-bearing errorからmetadataを読むまでpartial writerを保持し、その場でsingle freeしてretryable通常ownerへ戻さない。outer cleanup-only errorはregistered authority、保存済み分類、failure cursorだけを保持する。checked sealはcursor end、written/kind counts、last index、plan/capacity、scalar len/capを再検査し、registered completed writer ownerだけをF5nxkへ渡す。raw collection/storage split、foreign pairing、旧full scan、stroke、rasterization、render、platformへ進まない。

Pendingからspan lookupに成功した後のtag/edge/event read failureでは、recovered ownerがchecked spanを保持するActiveへ進んでよい。これはcommand cursorとsummaryを進めないO(1) cache transitionでありsuccessful command commitではない。retryは同じActive spanを再利用し、contour lookupを繰り返さない。

logical path command indexは`cursor.next - cursor.start`だけから導出し、`edge_index = div_s logical_index 2`、`event_slot_ordinal = rem_s logical_index 2`とする。ordinalは0と1だけを許し、checked spanから導出したcontour-local edge indexとexisting checked-span event coreへ渡す。event success後だけstable PathCommandTag scalarへ写し、owner-bound tag pushをexactly once行う。2 contours / 4 edgesでは8 tagsをlogical index 0から7の順でcommitし、absolute storage indexをedge indexとして使わない。

stepはterminal確認、budget 0以下、Pending span lookup、checked-span event read、event kindからstable tagへのexact projection、tag pushの順である。F5nxhにはstored tagとの独立identity比較はなく、checked event payloadから得たkindを`gui_sfnt_simple_glyph_path_command_tag_from_sink_event_kind`でtagへ写し、そのtagだけをslotとscalarのsourceにする。Completedはbudgetより優先し、0以下ではlookup/read/pushを行わない。lookup/read/push failureはsame registered authorityと失敗前stateを保持し、lower push metadataはowner takeより前に保存する。checked sealはCompletedかつphase invariant Validの場合だけF5nxiへ渡す。F5nxhはcommand value、cursor/stream preparation、stroke、raster、render、platform APIへ進まない。

### SFNT representative names

SFNT `name` table から得る display 用 metadata は、path suffix、browser-provided display name、OS font family lookup ではなく、font bytes 内の record だけを authority とする。

初期 slice が返す representative name は次に限定する。

```text
GuiSfntNames:
    family Option str      nameID 1
    subfamily Option str   nameID 2
    full_name Option str   nameID 4
```

選択順位は nameID ごとに次で固定する。

1. platformID 3, encodingID 1, languageID 0x0409: Windows Unicode BMP, UTF-16BE ASCII subset
2. platformID 3, any other encoding/language: selected if no rank 1 exists, then `UnsupportedNameEncoding`
3. platformID 1, encodingID 0, languageID 0: Macintosh Roman ASCII subset
4. platformID 1, any other encoding/language: selected if no higher rank exists, then `UnsupportedNameEncoding`

その他 platform の record は representative candidate ではない。nameID 1 / 2 / 4 の candidate が存在しない場合、その field は `Option::None` である。

`name` table が存在しない場合は `MissingTable`、format 0 以外は `UnsupportedNameTableFormat`、record range や UTF-16BE 奇数 length は `MalformedNameRecord`、ASCII subset 外の文字は `UnsupportedNameCharacter` で返す。空文字の selected representative は layout / UI display の metadata として不正なので `MalformedNameRecord` とする。

### SFNT cmap glyph mapping

SFNT `cmap` table から得る character-to-glyph mapping は、font bytes 内の mapping table だけを authority とする。Host font substitution、OS character map、browser text API、resource path suffix は使わない。

初期 slice は Unicode BMP の最小実用経路だけを扱う。

```text
gui_sfnt_lookup_glyph_id:
    bytes &ByteBuf
    face_index Option i32
    code_point i32
    -> Result GuiGlyphId GuiSfntParseError
```

Subtable selection は deterministic である。

1. `cmap` encoding record のうち platformID 3 / encodingID 1 を選択する。
2. 同じ platformID 3 / encodingID 1 が複数ある場合は最初に出現した record を使う。
3. それ以外の record は F4c の candidate ではない。対象 record がなければ `UnsupportedCmapEncoding` を返す。
4. 選択 record の subtable format が 4 でなければ `UnsupportedCmapTableFormat` を返す。別 record へ切り替えない。

`cmap` table 自体がない場合は `MissingTable` である。code point が BMP 外、つまり `0..65535` の範囲外の場合は、format 4 では表現できないので `UnsupportedCmapEncoding` で返す。BMP 内だが segment が存在しない場合、computed glyph id が 0 の場合、または glyphIdArray entry が 0 の場合は `MissingGlyphMapping` で返す。Glyph 0 を成功値として返してはならない。

Format 4 parser は `cmap` table header が declared table length 内に収まること、選択 subtable offset が encoding record array より後ろを指すこと、`length` が `cmap` table record 内に収まること、`segCountX2` が 0 でなく偶数であること、`reservedPad` が 0 であること、endCode / startCode / idDelta / idRangeOffset の各 array が subtable 内に収まること、idRangeOffset の指す glyphIdArray entry がその idRangeOffset word の位置から計算して subtable 内に収まることを検査する。不正な範囲は `MalformedCmapRecord` として返す。

### SFNT horizontal metrics

SFNT `hmtx` table から得る horizontal metrics は、font bytes 内の `hhea` / `maxp` / `hmtx` table だけを authority とする。Host text measurement、browser text API、fixed-cell test utility、glyph name、family name、path suffix は使わない。

初期 slice は horizontal writing の glyph advance と left side bearing だけを扱う。

```text
GuiSfntHorizontalMetric:
    glyph GuiGlyphId
    advance_width i32
    left_side_bearing i32

gui_sfnt_lookup_horizontal_metric:
    bytes &ByteBuf
    face_index Option i32
    glyph GuiGlyphId
    -> Result GuiSfntHorizontalMetric GuiSfntParseError
```

`GuiGlyphId` の public constructor は 1 以上の raw value だけを成功にする。SFNT metric lookup ではさらに `maxp.numGlyphs` に対して `1 <= glyphRaw < numGlyphs` を要求する。この project contract では glyph 0 を renderable glyph として成功させないため、glyph 0 や `glyphRaw >= numGlyphs` は `MissingGlyphMetric` である。防御的に forged value が 0 以下として渡された場合も `MissingGlyphMetric` とする。

`gui_sfnt_parse_metadata` は `hmtx` table record を directory summary に記録してよいが、`hmtx` decode を成功条件にしてはならない。F4a metadata の `hhea` 最小長は line metrics 用の 10 byte のままである。`hhea.numberOfHMetrics` を読むための `hhea.length >= 36` は `gui_sfnt_lookup_horizontal_metric` だけの契約である。

`hmtx` validation は declared table length に対して table-relative に行う。

- `hmtx` table がなければ `MissingTable`。
- `hhea.length < 36`、`numberOfHMetrics <= 0`、`numberOfHMetrics > numGlyphs` は `MalformedHmtxRecord`。
- 必要な `hmtx` declared length は `numberOfHMetrics * 4 + (numGlyphs - numberOfHMetrics) * 2` である。これを満たさない場合は `MalformedHmtxRecord`。
- `glyphRaw < numberOfHMetrics` の場合は `longHorMetric[glyphRaw]` から `advanceWidth u16` と `lsb i16` を読む。
- `glyphRaw >= numberOfHMetrics` の場合は最後の `longHorMetric` の `advanceWidth` と、後続 leftSideBearing array の `glyphRaw - numberOfHMetrics` 番目を読む。

File 末尾に余分な byte があっても、declared `hmtx.length` が不足している場合は成功にしてはならない。

### SFNT glyph header bounds

SFNT `loca` / `glyf` table から得る glyph bounds は、font bytes 内の `head` / `maxp` / `loca` / `glyf` table だけを authority とする。Host text measurement、browser text API、fixed-cell test utility、glyph name、family name、path suffix、別 glyph への置換は使わない。

初期 slice は glyph header の bounding box だけを扱う。contour flags、coordinate array、composite component、CFF / CFF2 charstring、rasterization は後続 phase で扱う。

```text
GuiSfntGlyphBounds:
    glyph GuiGlyphId
    x_min i32
    y_min i32
    x_max i32
    y_max i32

gui_sfnt_lookup_glyph_bounds:
    bytes &ByteBuf
    face_index Option i32
    glyph GuiGlyphId
    -> Result GuiSfntGlyphBounds GuiSfntParseError
```

`gui_sfnt_parse_metadata` は `loca` / `glyf` table record を directory summary に記録してよいが、glyph bounds lookup を成功条件にしてはならない。F4a metadata の `head` 最小長は `unitsPerEm` 用の 20 byte のままである。`head.indexToLocFormat` を読むための `head.length >= 52` は `gui_sfnt_lookup_glyph_bounds` だけの契約である。

`loca` / `glyf` validation は declared table length に対して table-relative に行う。

- `loca` または `glyf` table がなければ `MissingTable`。
- `head.length < 52` は `MalformedGlyfRecord`。
- `head.indexToLocFormat == 0` は short loca offset として u16 value を 2 倍する。
- `head.indexToLocFormat == 1` は long loca offset として u32 value を読む。u32 value が i32 範囲外なら `MalformedGlyfRecord`。
- `head.indexToLocFormat` が 0 / 1 以外なら `UnsupportedLocaFormat`。
- 必要な `loca` declared length は format 0 で `(numGlyphs + 1) * 2`、format 1 で `(numGlyphs + 1) * 4` である。これを満たさない場合は `MalformedGlyfRecord`。
- `glyphRaw <= 0` または `glyphRaw >= maxp.numGlyphs` は `MissingGlyphOutline`。
- glyph offset pair は `start <= end <= glyf.length` を満たす必要がある。`start > end` または `end > glyf.length` は `MalformedGlyfRecord`。
- `start == end` は empty glyph outline なので `MissingGlyphOutline`。
- glyph header は 10 byte 必須であり、`end - start < 10` は `MalformedGlyfRecord`。
- header の `xMin <= xMax` と `yMin <= yMax` が成り立たない場合は `MalformedGlyfRecord`。

File 末尾に余分な byte があっても、declared `loca.length` や `glyf.length` を越えて成功にしてはならない。

### SFNT simple glyph topology

SFNT `glyf` simple glyph の topology は、後続の flags / coordinate decode と rasterization の入力である。ここでは point stream 自体を解析せず、glyph header 後の contour endpoint array、instruction length、point data range だけを typed value として返す。

```text
GuiSfntSimpleGlyphTopology:
    glyph GuiGlyphId
    bounds GuiSfntGlyphBounds
    contour_count i32
    point_count i32
    instruction_length i32
    point_data_offset i32
    point_data_length i32

gui_sfnt_lookup_simple_glyph_topology:
    bytes &ByteBuf
    face_index Option i32
    glyph GuiGlyphId
    -> Result GuiSfntSimpleGlyphTopology GuiSfntParseError
```

`point_data_offset` は file absolute offset ではなく、`glyf` table-relative offset である。後続 decoder は `glyf.offset + point_data_offset` を file offset として使う。`point_data_length` も declared glyph range 内の相対長であり、file 末尾の余分な byte を使って補完してはならない。

Validation rules:

- F4e の `loca` / `glyf` validation と glyph header bounds validation を先に満たす。
- `numberOfContours < 0` は composite glyph または未対応 outline format なので `UnsupportedGlyphOutlineFormat`。
- `numberOfContours == 0` は成功値として使える outline がないため `MissingGlyphOutline`。
- `numberOfContours > 0` の場合、`endPtsOfContours[numberOfContours]` 全体が glyph range 内になければ `MalformedGlyfRecord`。
- endpoint は strict increasing でなければならない。
- `point_count = last_endpoint + 1` とし、`point_count > 0` でなければならない。overflow は `MalformedGlyfRecord`。
- `instructionLength` は u16 として読む。`instruction_length_offset + 2 + instructionLength <= glyph_end` を満たさない場合は `MalformedGlyfRecord`。
- `point_data_offset = instruction_start + instructionLength`、`point_data_length = glyph_end - point_data_offset` とする。
- `numberOfContours > 0` かつ `point_count > 0` なのに `point_data_length == 0` なら `MalformedGlyfRecord`。

F4f は flags / coordinate stream が「十分な長さを持つか」までは判定しない。flag repeat、x/y coordinate delta、contour point decode は後続 phase の責務である。ただし point stream が空の glyph を success にしてはならない。

### SFNT simple glyph point stream

SFNT simple glyph point stream は、flags の repeat 展開と x/y coordinate byte range を検査する段階である。ここでは coordinate value を復元せず、後続 decoder が読むべき raw byte range だけを typed value として返す。

```text
GuiSfntSimpleGlyphPointStream:
    topology GuiSfntSimpleGlyphTopology
    flag_data_offset i32
    flag_data_length i32
    x_data_offset i32
    x_data_length i32
    y_data_offset i32
    y_data_length i32
    trailing_data_offset i32
    trailing_data_length i32

gui_sfnt_lookup_simple_glyph_point_stream:
    bytes &ByteBuf
    face_index Option i32
    glyph GuiGlyphId
    -> Result GuiSfntSimpleGlyphPointStream GuiSfntParseError
```

すべての offset は file absolute offset ではなく `glyf` table-relative offset である。`flag_data_offset = topology.point_data_offset` であり、`flag_data_length` は expanded logical flag count ではなく、repeat count byte を含む raw flag stream の consumed byte length である。

Repeat semantics:

- repeat flag bit が立っている flag byte 自身は 1 point 分の flag である。
- 次 byte の repeat count は「追加で同じ flag を繰り返す point 数」である。
- `repeat_count = 0` は current flag 1 個だけを意味する。
- `logical_count + 1 + repeat_count > point_count` は `MalformedGlyfRecord`。
- `point_count` に達する前に glyph range が尽きる、または repeat count byte が glyph range 外なら `MalformedGlyfRecord`。
- `point_count` に達した直後の byte は flags ではなく x coordinate data の先頭として扱う。

Coordinate byte length:

- xShort bit が 1 の場合、x coordinate delta は 1 byte である。xSame / positive bit は sign として扱い、F4g では byte length には影響しない。
- xShort bit が 0 かつ xSame bit が 1 の場合、x coordinate delta は 0 byte である。
- xShort bit が 0 かつ xSame bit が 0 の場合、x coordinate delta は signed 16-bit なので 2 byte である。
- yShort / ySame も同じ規則を y coordinate に適用する。

Offset derivation:

```text
x_data_offset = flag_data_offset + flag_data_length
y_data_offset = x_data_offset + x_data_length
trailing_data_offset = y_data_offset + y_data_length
trailing_data_length = glyph_end - trailing_data_offset
```

`trailing_data_length < 0` は coordinate byte overrun なので `MalformedGlyfRecord`。`trailing_data_length >= 0` は success とし、padding / unused bytes として明示値で返す。後続 phase はこの trailing bytes を zero padding として要求するか、font sanitizer policy として扱うかを別途決める。F4g は trailing bytes を暗黙に fallback 消費しない。

### SFNT simple glyph single point decode

F4h は checked point stream range から 1 点の coordinate と flag state を復元する段階である。全点 `Vec` や outline builder は allocation failure と owner recovery の contract を別に設計してから実装する。F4h は allocation なしで 1 点を decode し、renderer や platform API には依存しない。

```text
GuiSfntSimpleGlyphPoint:
    glyph GuiGlyphId
    point_index i32
    x i32
    y i32
    on_curve bool
    end_of_contour bool

gui_sfnt_lookup_simple_glyph_point:
    bytes &ByteBuf
    face_index Option i32
    glyph GuiGlyphId
    point_index i32
    -> Result GuiSfntSimpleGlyphPoint GuiSfntParseError
```

`point_index < 0` または `point_index >= topology.point_count` は、valid glyph に要求された point が存在しないことを表すため `MissingGlyphOutline` とする。font byte 構造の破損ではない。

一方、flag repeat byte 欠落、F4g で検証された `flag_data` / `x_data` / `y_data` range 外への read、endpoint array read failure、internal range inconsistency は `MalformedGlyfRecord` とする。

F4h は必ず F4g の point stream validation path を通り、そこから得た range 内だけを読む。public wrapper か内部共有 helper かは実装詳細だが、F4h が独自に unchecked flags / coordinate path を持ってはならない。

coordinate cursor は次のように定義する。

```text
flag_cursor = stream.flag_data_offset
x_cursor = stream.x_data_offset
y_cursor = stream.y_data_offset
current_x = 0
current_y = 0
```

logical point `0..point_index` を順番に処理し、それぞれの flag に応じて x/y cursor を進め、delta を `current_x` / `current_y` に累積する。repeat run の途中が target であっても、同じ run の target より前の repeated point の delta はすべて累積する。

delta decode:

```text
xShort == 1 and xPositive == 1: x_delta = u8
xShort == 1 and xPositive == 0: x_delta = -u8
xShort == 0 and xSame == 1: x_delta = 0
xShort == 0 and xSame == 0: x_delta = i16be

yShort == 1 and yPositive == 1: y_delta = u8
yShort == 1 and yPositive == 0: y_delta = -u8
yShort == 0 and ySame == 1: y_delta = 0
yShort == 0 and ySame == 0: y_delta = i16be
```

`on_curve` は flag bit 0 から得る。`end_of_contour` は topology の endpoint array と `point_index` の一致で判定する。F4h は trailing bytes を読まず、zero padding も要求しない。

### SFNT simple glyph contour span lookup

F4i は checked simple glyph topology から 1 つの contour が参照する logical point index range を返す段階である。full outline `Vec` や curve segment builder は allocation failure と owner recovery の contract を別に設計してから実装する。F4i は allocation なしで動作し、point stream decode や coordinate decode には依存しない。

```text
GuiSfntSimpleGlyphContourSpan:
    glyph GuiGlyphId
    contour_index i32
    start_point_index i32
    end_point_index i32
    point_count i32

gui_sfnt_lookup_simple_glyph_contour_span:
    bytes &ByteBuf
    face_index Option i32
    glyph GuiGlyphId
    contour_index i32
    -> Result GuiSfntSimpleGlyphContourSpan GuiSfntParseError
```

`end_point_index` は inclusive endpoint である。`point_count` は `end_point_index - start_point_index + 1` として定義する。

F4i は F4f の `gui_sfnt_glyf_simple_topology_with_tables` validation path にだけ依存する。F4g の point stream range や F4h の single point decode を呼ばない。contour 0 の `start_point_index` は 0 であり、contour n の start は contour n-1 の endpoint + 1 である。endpoint array read failure や topology validation で検出される endpoint 不整合は `MalformedGlyfRecord` とする。

`contour_index < 0` または `contour_index >= topology.contour_count` は、valid glyph に要求された contour が存在しないことを表すため `MissingGlyphOutline` とする。font byte 構造の破損ではない。

### SFNT simple glyph contour point lookup

F4j は checked contour span と checked point decode を合成し、contour-local point index から 1 点を復元する段階である。full point `Vec`、full contour `Vec`、curve segment builder、rasterizer は後続 phase の責務である。

```text
GuiSfntSimpleGlyphContourPoint:
    span GuiSfntSimpleGlyphContourSpan
    contour_point_index i32
    point GuiSfntSimpleGlyphPoint

gui_sfnt_lookup_simple_glyph_contour_point:
    bytes &ByteBuf
    face_index Option i32
    glyph GuiGlyphId
    contour_index i32
    contour_point_index i32
    -> Result GuiSfntSimpleGlyphContourPoint GuiSfntParseError
```

`contour_point_index` は contour-local index である。一方、nested `point.point_index` は glyph 全体での absolute logical point index である。absolute point index は次の式で定義する。

```text
absolute_point_index = span.start_point_index + contour_point_index
```

F4j は必ず次の順序で処理する。

```text
contour span lookup
    -> validate contour_point_index
    -> compute absolute_point_index
    -> point decode
```

`contour_point_index < 0` または `contour_point_index >= span.point_count` は `MissingGlyphOutline` とする。local index validation は point decode より先に行う。F4i / F4h 由来の byte 構造不整合は、それぞれの typed error をそのまま伝播する。

### SFNT simple glyph contour edge lookup

F4k は contour-local edge index から、contour 上で隣り合う 2 点を取得する段階である。この edge は topology 上の隣接 point pair であり、描画される直線 segment ではない。TrueType simple glyph では on-curve / off-curve の組み合わせにより quadratic curve や implied on-curve point が生じるため、curve segment classification、implied point 挿入、winding、rasterization は後続 phase の責務である。

```text
GuiSfntSimpleGlyphContourEdge:
    start GuiSfntSimpleGlyphContourPoint
    end GuiSfntSimpleGlyphContourPoint
    edge_index i32
    next_contour_point_index i32

gui_sfnt_lookup_simple_glyph_contour_edge:
    bytes &ByteBuf
    face_index Option i32
    glyph GuiGlyphId
    contour_index i32
    edge_index i32
    -> Result GuiSfntSimpleGlyphContourEdge GuiSfntParseError
```

`edge_index` は contour-local edge start index である。`start.contour_point_index == edge_index` であり、`end.contour_point_index == next_contour_point_index` である。nested `start.point.point_index` と `end.point.point_index` は glyph 全体での absolute logical point index のままである。

F4k は必ず次の順序で処理する。

```text
contour span lookup
    -> validate edge_index
    -> compute next_contour_point_index
    -> decode start contour point
    -> decode end contour point
```

`edge_index < 0` または `edge_index >= span.point_count` は `MissingGlyphOutline` とする。`next_contour_point_index` は次の式で定義する。

```text
next_contour_point_index =
    if edge_index + 1 == span.point_count then 0 else edge_index + 1
```

`span.point_count == 1` の contour は topology として有効な自己 wrap edge を返す。この場合、`edge_index == 0`、`next_contour_point_index == 0`、`start.point.point_index == end.point.point_index` である。ただし、これを描画可能な線分と見なしてはならない。後続の curve builder が renderability を判定する。

F4k は full edge `Vec`、full contour `Vec`、curve segment builder、rasterizer を作らない。F4i / F4j / F4h 由来の byte 構造不整合は、それぞれの typed error をそのまま伝播する。

### SFNT simple glyph curve segment classification

F4l は F4k の topology edge を、TrueType simple glyph の on-curve / off-curve 規則で 1 つの curve segment state に分類する段階である。この段階はまだ full outline `Vec`、streaming contour sink、winding、rasterization を作らない。分類結果は drawable な line / quadratic だけでなく、valid topology だが edge start からは drawable segment を出さない `NoSegment` も enum payload として返す。

```text
GuiSfntSimpleGlyphCurveNoSegmentReason:
    SinglePointContour
    OffCurveStart
    MissingLookahead

GuiSfntSimpleGlyphCurveNoSegment:
    edge GuiSfntSimpleGlyphContourEdge
    reason GuiSfntSimpleGlyphCurveNoSegmentReason

GuiSfntSimpleGlyphLineSegment:
    edge GuiSfntSimpleGlyphContourEdge
    start_x2 i32
    start_y2 i32
    end_x2 i32
    end_y2 i32

GuiSfntSimpleGlyphQuadraticSegment:
    edge GuiSfntSimpleGlyphContourEdge
    lookahead GuiSfntSimpleGlyphContourPoint
    start_x2 i32
    start_y2 i32
    control_x2 i32
    control_y2 i32
    end_x2 i32
    end_y2 i32
    end_is_implied bool

GuiSfntSimpleGlyphCurveSegment:
    NoSegment GuiSfntSimpleGlyphCurveNoSegment
    Line GuiSfntSimpleGlyphLineSegment
    Quadratic GuiSfntSimpleGlyphQuadraticSegment
```

`*_x2` / `*_y2` は font unit の 2 倍である。通常の decoded point は `x * 2` / `y * 2` として保持する。2 つの off-curve point の midpoint が implied on-curve endpoint になる場合、`end_x2 = control.x + lookahead.x`、`end_y2 = control.y + lookahead.y` とする。これにより odd midpoint も exact に表現し、整数除算による丸めや fallback を行わない。

Pure classifier:

```text
gui_sfnt_classify_simple_glyph_curve_segment:
    edge GuiSfntSimpleGlyphContourEdge
    lookahead Option GuiSfntSimpleGlyphContourPoint
    -> GuiSfntSimpleGlyphCurveSegment
```

Byte lookup:

```text
gui_sfnt_lookup_simple_glyph_curve_segment:
    bytes &ByteBuf
    face_index Option i32
    glyph GuiGlyphId
    contour_index i32
    edge_index i32
    -> Result GuiSfntSimpleGlyphCurveSegment GuiSfntParseError
```

分類規則は次である。

```text
span.point_count == 1
    -> NoSegment SinglePointContour

start.on_curve == false
    -> NoSegment OffCurveStart

start.on_curve == true and end.on_curve == true
    -> Line

start.on_curve == true and end.on_curve == false and lookahead is None
    -> NoSegment MissingLookahead

start.on_curve == true and end.on_curve == false and lookahead.on_curve == true
    -> Quadratic with explicit on-curve end

start.on_curve == true and end.on_curve == false and lookahead.on_curve == false
    -> Quadratic with implied midpoint end
```

`gui_sfnt_lookup_simple_glyph_curve_segment` は `edge.end` が off-curve で、かつ `edge.start` が on-curve の場合だけ lookahead point を読む。line、single point contour、off-curve start では不要な lookahead decode を行わない。これにより、関係しない後続 coordinate corruption を現在 edge の error として露出しない。

`NoSegment` は parse error ではない。`edge_index` や `contour_index` が範囲外の場合、または必要な byte range が壊れている場合だけ `Result::Err GuiSfntParseError` とする。

### SFNT simple glyph path command projection

F4m は F4l の `GuiSfntSimpleGlyphCurveSegment` を、後続の outline / path sink が読む typed command に写す段階である。この段階でも full outline `Vec`、streaming sink trait、winding、fill rule、rasterization、2D renderer command への変換は行わない。

```text
GuiSfntSimpleGlyphPathMoveTo:
    contour_index i32
    edge_index i32
    x2 i32
    y2 i32

GuiSfntSimpleGlyphPathLineTo:
    contour_index i32
    edge_index i32
    x2 i32
    y2 i32

GuiSfntSimpleGlyphPathQuadraticTo:
    contour_index i32
    edge_index i32
    control_x2 i32
    control_y2 i32
    end_x2 i32
    end_y2 i32
    end_is_implied bool

GuiSfntSimpleGlyphPathSkipNoSegment:
    contour_index i32
    edge_index i32
    reason GuiSfntSimpleGlyphCurveNoSegmentReason

GuiSfntSimpleGlyphPathCommand:
    MoveTo GuiSfntSimpleGlyphPathMoveTo
    LineTo GuiSfntSimpleGlyphPathLineTo
    QuadraticTo GuiSfntSimpleGlyphPathQuadraticTo
    SkipNoSegment GuiSfntSimpleGlyphPathSkipNoSegment
```

Projection API:

```text
gui_sfnt_simple_glyph_curve_segment_move_to_command:
    segment &GuiSfntSimpleGlyphCurveSegment
    -> GuiSfntSimpleGlyphPathCommand

gui_sfnt_simple_glyph_curve_segment_draw_command:
    segment &GuiSfntSimpleGlyphCurveSegment
    -> GuiSfntSimpleGlyphPathCommand
```

`gui_sfnt_simple_glyph_curve_segment_move_to_command` は `Line` / `Quadratic` を segment start の `MoveTo` に写す。`gui_sfnt_simple_glyph_curve_segment_draw_command` は `Line` を `LineTo`、`Quadratic` を `QuadraticTo` に写す。`NoSegment` はどちらの関数でも `SkipNoSegment` に写す。

この API は command index を受け取らず、`Option` や `Result` も返さない。invalid index という状態を API から消し、caller は move phase と draw phase を明示的に選ぶ。これにより「1 segment から暗黙の current point state を持つ command list が出る」ような設計を避ける。

`MoveTo` は current subpath の開始位置を明示する command であり、これ単体では線や mask を描画しない。`LineTo` と `QuadraticTo` は F4l で確定済みの doubled coordinate をそのまま使う。`SkipNoSegment` は fallback drawing ではなく、valid topology だが現在 edge から path command を発行しないことを後続 sink に伝える typed command である。

Path command payload は元の `GuiSfntSimpleGlyphContourEdge` / `GuiSfntSimpleGlyphLineSegment` / `GuiSfntSimpleGlyphQuadraticSegment` 全体を再保持しない。後続 sink に必要な source contour/edge index、doubled coordinate、no-segment reason だけを保持する。これは full topology value の再コピーを避け、projection 層を小さな値の列として扱えるようにするためである。

F4m は `Vec GuiSfntSimpleGlyphPathCommand` を作らない。caller は `move_to_command` と `draw_command` を明示的に呼び分け、必要な command を 1 つずつ取得する。これにより headless / bare / web / native のどの backend でも同じ pure projection を使える。

### SFNT simple glyph path command public lookup

F4n は SFNT byte input から contour-local edge の path command を 1 つ読む public lookup layer である。この段階でも full outline `Vec`、command list、sink trait、winding、fill rule、rasterization、2D renderer command への変換は行わない。

```text
gui_sfnt_lookup_simple_glyph_move_to_command:
    bytes &ByteBuf
    face_index Option i32
    glyph GuiGlyphId
    contour_index i32
    edge_index i32
    -> Result GuiSfntSimpleGlyphPathCommand GuiSfntParseError

gui_sfnt_lookup_simple_glyph_draw_command:
    bytes &ByteBuf
    face_index Option i32
    glyph GuiGlyphId
    contour_index i32
    edge_index i32
    -> Result GuiSfntSimpleGlyphPathCommand GuiSfntParseError
```

F4n は `gui_sfnt_lookup_simple_glyph_curve_segment` を呼び、成功した `GuiSfntSimpleGlyphCurveSegment` を F4m の `move_to_command` または `draw_command` に渡す。`gui_sfnt_parse_metadata`、`*_with_tables` helper、point / contour decode helper、curve classification logic を F4n で重複実装してはならない。

`gui_sfnt_lookup_simple_glyph_curve_segment` が `Result::Err` を返した場合、F4n は同じ `GuiSfntParseError` を伝播する。`NoSegment` は parse error ではないため、F4n でも `Result::Ok (SkipNoSegment ...)` として返す。`Option::None`、empty command、silent no-op、fallback drawing にはしない。

### SFNT simple glyph path command pair lookup

F4o は同じ contour-local edge について、move command と draw command を O(1) の pair value として取得する層である。これは contour stream、command sequence、full outline、sink trait ではない。command index、count、next pointer、current point state は導入しない。

```text
GuiSfntSimpleGlyphPathCommandPair:
    move_command GuiSfntSimpleGlyphPathCommand
    draw_command GuiSfntSimpleGlyphPathCommand
```

Pure projection API:

```text
gui_sfnt_simple_glyph_curve_segment_path_command_pair:
    segment &GuiSfntSimpleGlyphCurveSegment
    -> GuiSfntSimpleGlyphPathCommandPair
```

Byte-backed public lookup:

```text
gui_sfnt_lookup_simple_glyph_path_command_pair:
    bytes &ByteBuf
    face_index Option i32
    glyph GuiGlyphId
    contour_index i32
    edge_index i32
    -> Result GuiSfntSimpleGlyphPathCommandPair GuiSfntParseError
```

F4o の public lookup は `gui_sfnt_lookup_simple_glyph_curve_segment` を 1 回だけ呼び、成功した segment を `gui_sfnt_simple_glyph_curve_segment_path_command_pair` に渡す。F4n の move lookup と draw lookup を別々に呼ぶと同じ SFNT edge decode が 2 回走るため、pair lookup は後続 sink が single-edge boundary を効率よく読むための API である。

`NoSegment` は pair 内の `move_command` と `draw_command` の両方で `SkipNoSegment` になる。これは parse error、empty command、silent no-op ではない。

F4o は `Vec GuiSfntSimpleGlyphPathCommand` を作らない。`gui_sfnt_parse_metadata`、`*_with_tables` helper、lower public lookup、curve classifier、renderer、rasterizer、platform API を F4o の public helper に混ぜてはならない。

### SFNT simple glyph path sink event adapter

F4p は `GuiSfntSimpleGlyphPathCommandPair` を、後続の contour/path sink が読む event pair へ写す single-edge adapter である。これは F5 の contour stream ではなく、glyph outline 全体の command sequence でもない。F4p が定義する順序は 1 pair 内の `first_event` と `second_event` だけであり、contour closure、off-curve contour-start synthesis、winding、fill rule、rasterizer、render2d command、platform API は扱わない。

```text
GuiSfntSimpleGlyphPathSinkEvent:
    Command GuiSfntSimpleGlyphPathCommand

GuiSfntSimpleGlyphPathSinkEventPair:
    first_event GuiSfntSimpleGlyphPathSinkEvent
    second_event GuiSfntSimpleGlyphPathSinkEvent
```

`GuiSfntSimpleGlyphPathSinkEvent` は新しい path command 表現ではない。F4m/F4o の compact `GuiSfntSimpleGlyphPathCommand` を sink-facing event boundary として包むだけである。したがって `MoveTo`、`LineTo`、`QuadraticTo`、`SkipNoSegment` の payload を再定義しない。

```text
gui_sfnt_simple_glyph_path_command_sink_event command
    -> GuiSfntSimpleGlyphPathSinkEvent::Command command

gui_sfnt_simple_glyph_path_command_pair_sink_event_pair pair
    -> first = gui_sfnt_simple_glyph_path_command_sink_event pair.move_command
    -> second = gui_sfnt_simple_glyph_path_command_sink_event pair.draw_command
    -> GuiSfntSimpleGlyphPathSinkEventPair first second
```

pure projection は total であり、`Option` や `Result` を返さない。valid pair value に対して first / second event は必ず存在する。`SkipNoSegment` も `Command (SkipNoSegment ...)` として保持し、empty event や silent skip にはしない。

F4p は `Vec GuiSfntSimpleGlyphPathSinkEvent` を作らない。`command_index`、`count`、`next`、mutable current point state、`push`、`gui_sfnt_lookup_simple_glyph_path_command_pair`、`gui_sfnt_lookup_simple_glyph_curve_segment`、metadata parser、`*_with_tables` helper、lower point / contour helper、curve classifier、renderer、rasterizer、platform API を F4p の pure helper に混ぜてはならない。

### SFNT simple glyph path sink event kind classification

F4q は F4p の `GuiSfntSimpleGlyphPathSinkEvent` を、後続 sink の dispatch 用分類値へ写す段階である。これは path command payload の軽量版ではなく、描画座標、source contour / edge、rasterization state、current point state の authority ではない。実 payload は常に `GuiSfntSimpleGlyphPathSinkEvent` から `GuiSfntSimpleGlyphPathCommand` を読む側に残す。

```text
GuiSfntSimpleGlyphPathSinkEventKind:
    MoveTo
    LineTo
    QuadraticTo
    SkipNoSegment GuiSfntSimpleGlyphCurveNoSegmentReason

GuiSfntSimpleGlyphPathSinkEventKindPair:
    first_kind GuiSfntSimpleGlyphPathSinkEventKind
    second_kind GuiSfntSimpleGlyphPathSinkEventKind
```

`SkipNoSegment` kind は diagnostics、skip counting、branch selection のために reason だけを保持する。これは source contour / edge を復元する値ではない。`contour_index`、`edge_index`、`x2`、`y2`、`control_x2`、`end_x2` などが必要な caller は kind ではなく既存 command payload を読む。

```text
gui_sfnt_simple_glyph_path_sink_event_kind event
    -> match event.command:
        MoveTo -> GuiSfntSimpleGlyphPathSinkEventKind::MoveTo
        LineTo -> GuiSfntSimpleGlyphPathSinkEventKind::LineTo
        QuadraticTo -> GuiSfntSimpleGlyphPathSinkEventKind::QuadraticTo
        SkipNoSegment skip -> GuiSfntSimpleGlyphPathSinkEventKind::SkipNoSegment skip.reason

gui_sfnt_simple_glyph_path_sink_event_pair_kind_pair pair
    -> first_kind = gui_sfnt_simple_glyph_path_sink_event_kind pair.first_event
    -> second_kind = gui_sfnt_simple_glyph_path_sink_event_kind pair.second_event
    -> GuiSfntSimpleGlyphPathSinkEventKindPair first_kind second_kind
```

F4q の pure helper は total であり、`Option` や `Result` を返さない。valid event は必ず既存 command を包んでいるため kind も必ず決まる。F4q は `Vec GuiSfntSimpleGlyphPathSinkEventKind`、`push`、command index、count、next、current point state、contour closure、winding、fill rule、byte lookup、metadata parser、`*_with_tables` helper、curve classifier、renderer、rasterizer、platform API を導入しない。

### SFNT simple glyph path sink event indexed selection

F4r は F4p/F4q の two-slot pair から、後続 sink が `First` または `Second` を O(1) に選択する境界である。これは numeric index を受け取る iterator ではなく、contour stream、command count、next pointer、current point state、contour closure を定義しない。

```text
GuiSfntSimpleGlyphPathSinkEventSlot:
    First
    Second

gui_sfnt_simple_glyph_path_sink_event_pair_event_at:
    pair GuiSfntSimpleGlyphPathSinkEventPair
    slot GuiSfntSimpleGlyphPathSinkEventSlot
    -> GuiSfntSimpleGlyphPathSinkEvent

gui_sfnt_simple_glyph_path_sink_event_kind_pair_kind_at:
    pair GuiSfntSimpleGlyphPathSinkEventKindPair
    slot GuiSfntSimpleGlyphPathSinkEventSlot
    -> GuiSfntSimpleGlyphPathSinkEventKind

gui_sfnt_simple_glyph_path_sink_event_pair_kind_at:
    pair GuiSfntSimpleGlyphPathSinkEventPair
    slot GuiSfntSimpleGlyphPathSinkEventSlot
    -> GuiSfntSimpleGlyphPathSinkEventKind
```

slot は enum なので、存在しない third event や負の index は型として表現できない。したがって F4r の selection helper は `Option` / `Result` を返さない。`event_pair_event_at` は slot を明示的に `match` し、`First` なら first event accessor、`Second` なら second event accessor だけを使う。`kind_pair_kind_at` も kind pair の first / second accessor だけを使う。`event_pair_kind_at` は `event_pair_event_at` と `gui_sfnt_simple_glyph_path_sink_event_kind` の合成だけであり、kind pair を作らずに single slot だけ dispatch したい caller のための total helper である。

F4r は numeric `i32` index、`Option`、`Result`、`Vec`、`push`、command index、count、next、current point state、contour traversal、contour closure、off-curve contour-start synthesis、byte lookup、metadata parser、`*_with_tables` helper、curve classifier、renderer、rasterizer、render2d、platform API を導入しない。

### SFNT simple glyph path contour traversal step

F4s は F4r の typed slot selection の上に、1 contour 内の 1 sink event step だけを読む境界である。これは full outline builder ではなく、`Vec` による command list、mutable current point state、rasterizer、render2d、platform API へ進まない。cursor は glyph / contour / edge / slot を持ち、step は cursor、event、kind、next state を返す。

```text
GuiSfntSimpleGlyphPathContourCursor:
    glyph GuiGlyphId
    contour_index i32
    edge_index i32
    slot GuiSfntSimpleGlyphPathSinkEventSlot

GuiSfntSimpleGlyphPathContourNext:
    Continue GuiSfntSimpleGlyphPathContourCursor
    EndContour

GuiSfntSimpleGlyphPathContourStep:
    cursor GuiSfntSimpleGlyphPathContourCursor
    event GuiSfntSimpleGlyphPathSinkEvent
    kind GuiSfntSimpleGlyphPathSinkEventKind
    next GuiSfntSimpleGlyphPathContourNext

gui_sfnt_lookup_simple_glyph_path_contour_step:
    bytes &ByteBuf
    face_index Option i32
    cursor GuiSfntSimpleGlyphPathContourCursor
    -> Result GuiSfntSimpleGlyphPathContourStep GuiSfntParseError
```

public lookup は `gui_sfnt_lookup_simple_glyph_contour_span` で contour と point count を検証し、`gui_sfnt_lookup_simple_glyph_path_command_pair` で cursor の edge を 1 回だけ path command pair に変換する。成功した pair は `gui_sfnt_simple_glyph_path_command_pair_sink_event_pair` に渡し、F4r の `gui_sfnt_simple_glyph_path_sink_event_pair_event_at` と F4q の `gui_sfnt_simple_glyph_path_sink_event_kind` を使って event / kind を得る。

next state は domain enum であり、contour の終端を `Option::None` や error で表さない。`slot First -> same edge Second`、`slot Second -> edge + 1 First or EndContour` が契約である。range 不正、glyph 欠落、table 破損だけが `Result::Err GuiSfntParseError` になる。成功した final event は `Result::Ok step` であり、`step.next = EndContour` で終端を表す。

next 計算の pure helper は public contract ではなく、public lookup が `span_point_count > 0` と `0 <= edge_index < span_point_count` を検証した後だけ呼ぶ private helper である。検証されていない raw cursor に対して total public helper を見せてはならない。

F4s は off-curve contour-start synthesis、contour closure command insertion、real path sink ownership、full outline allocation、font fallback、renderer command generation を扱わない。off-curve start は既存の `SkipNoSegment OffCurveStart` として typed event に残り、後続 phase が synthesis policy を決める。

### SFNT simple glyph allocation-free path sink ownership boundary

F4t は F4s の `GuiSfntSimpleGlyphPathContourStep` を、実際の path sink が 1 step ずつ消費できる ownership boundary へ写す段階である。これは real sink trait、full outline builder、`Vec` command stream、rasterizer、renderer command ではない。F4t の責務は、F4s step を「primary action」と「tail action」に分け、off-curve contour start と contour close の policy を enum data として明示することである。

```text
GuiSfntSimpleGlyphPathOffCurveStartPolicy:
    KeepTypedSkip
    RejectUnsupported

GuiSfntSimpleGlyphPathClosurePolicy:
    KeepOpen
    EmitCloseAfterFinalEvent

GuiSfntSimpleGlyphPathSinkPolicy:
    off_curve_start_policy GuiSfntSimpleGlyphPathOffCurveStartPolicy
    closure_policy GuiSfntSimpleGlyphPathClosurePolicy

GuiSfntSimpleGlyphPathSinkRejectReason:
    UnsupportedOffCurveStart

GuiSfntSimpleGlyphPathSinkPrimaryAction:
    EmitEvent GuiSfntSimpleGlyphPathSinkEvent
    Reject GuiSfntSimpleGlyphPathSinkRejectReason

GuiSfntSimpleGlyphPathContourClose:
    glyph GuiGlyphId
    contour_index i32

GuiSfntSimpleGlyphPathSinkTailAction:
    NoTailAction
    CloseContour GuiSfntSimpleGlyphPathContourClose

GuiSfntSimpleGlyphPathSinkStep:
    source_step GuiSfntSimpleGlyphPathContourStep
    primary_action GuiSfntSimpleGlyphPathSinkPrimaryAction
    tail_action GuiSfntSimpleGlyphPathSinkTailAction
```

policy reject は `GuiSfntParseError` ではない。byte-backed helper の `Result::Err GuiSfntParseError` は F4s lookup 由来の parse / range error だけを表す。`RejectUnsupported` による拒否は `Result::Ok GuiSfntSimpleGlyphPathSinkStep` の `primary_action = Reject UnsupportedOffCurveStart` として返す。

`GuiSfntSimpleGlyphPathOffCurveStartPolicy` が作用するのは `GuiSfntSimpleGlyphPathSinkEventKind::SkipNoSegment OffCurveStart` だけである。`SinglePointContour` と `MissingLookahead` は F4l/F4s の typed success であり、`RejectUnsupported` でも `EmitEvent` のまま保持する。これにより unsupported off-curve contour-start synthesis を、他の no-segment reason に誤って広げない。

tail action の規則は次で固定する。

```text
primary = Reject _
    -> tail_action = NoTailAction

primary = EmitEvent _ and step.next = Continue _
    -> tail_action = NoTailAction

primary = EmitEvent _ and step.next = EndContour and closure_policy = KeepOpen
    -> tail_action = NoTailAction

primary = EmitEvent _ and step.next = EndContour and closure_policy = EmitCloseAfterFinalEvent
    -> tail_action = CloseContour glyph contour_index
```

つまり reject と close contour は同時に発生しない。`CloseContour` は final event 後だけの tail marker であり、途中の `Continue` step では絶対に発行しない。

public pure helper と byte-backed helper は次である。

```text
gui_sfnt_simple_glyph_path_sink_step_from_contour_step:
    policy &GuiSfntSimpleGlyphPathSinkPolicy
    step &GuiSfntSimpleGlyphPathContourStep
    -> GuiSfntSimpleGlyphPathSinkStep

gui_sfnt_lookup_simple_glyph_path_sink_step:
    bytes &ByteBuf
    face_index Option i32
    cursor GuiSfntSimpleGlyphPathContourCursor
    policy &GuiSfntSimpleGlyphPathSinkPolicy
    -> Result GuiSfntSimpleGlyphPathSinkStep GuiSfntParseError
```

byte-backed helper は `gui_sfnt_lookup_simple_glyph_path_contour_step` を呼び、成功した F4s step を pure helper に渡すだけである。metadata unwrap、table helper bypass、renderer、platform API、font fallback、rasterization、full outline allocation は行わない。

### SFNT simple glyph path sink action selection projection

F4u は F4t の `GuiSfntSimpleGlyphPathSinkStep` から、future sink が順に消費する action を typed value として選択する projection である。これは real sink mutation、callback、full outline allocation、`Vec` command stream、renderer command、rasterizer ではない。F4u の責務は、F4t で分離した primary / tail action を同一の `GuiSfntSimpleGlyphPathSinkAction` 型に写し、slot による選択を enum / match で固定することである。

```text
GuiSfntSimpleGlyphPathSinkActionSlot:
    Primary
    Tail

GuiSfntSimpleGlyphPathSinkAction:
    EmitEvent GuiSfntSimpleGlyphPathSinkEvent
    Reject GuiSfntSimpleGlyphPathSinkRejectReason
    CloseContour GuiSfntSimpleGlyphPathContourClose
    NoAction
```

`GuiSfntSimpleGlyphPathSinkActionSlot` は F4r/F4s の `GuiSfntSimpleGlyphPathSinkEventSlot` とは別の軸である。`GuiSfntSimpleGlyphPathSinkEventSlot::First` / `Second` は contour edge 内の command event を選ぶ。`GuiSfntSimpleGlyphPathSinkActionSlot::Primary` / `Tail` は F4t sink step 内の action を選ぶ。両者を同じ enum や数値 index に統合してはならない。

`NoAction` は `GuiSfntSimpleGlyphPathSinkTailAction::NoTailAction` の明示的な projection だけを表す。fallback、silent no-op、unsupported feature の握りつぶしではない。primary action projection は `NoAction` を返さず、必ず `EmitEvent` または `Reject` を返す。

public pure helper と byte-backed helper は次である。

```text
gui_sfnt_simple_glyph_path_sink_primary_action_as_action:
    action &GuiSfntSimpleGlyphPathSinkPrimaryAction
    -> GuiSfntSimpleGlyphPathSinkAction

gui_sfnt_simple_glyph_path_sink_tail_action_as_action:
    action &GuiSfntSimpleGlyphPathSinkTailAction
    -> GuiSfntSimpleGlyphPathSinkAction

gui_sfnt_simple_glyph_path_sink_step_action_at:
    step &GuiSfntSimpleGlyphPathSinkStep
    slot GuiSfntSimpleGlyphPathSinkActionSlot
    -> GuiSfntSimpleGlyphPathSinkAction

gui_sfnt_lookup_simple_glyph_path_sink_action:
    bytes &ByteBuf
    face_index Option i32
    cursor GuiSfntSimpleGlyphPathContourCursor
    policy &GuiSfntSimpleGlyphPathSinkPolicy
    slot GuiSfntSimpleGlyphPathSinkActionSlot
    -> Result GuiSfntSimpleGlyphPathSinkAction GuiSfntParseError
```

`gui_sfnt_simple_glyph_path_sink_step_action_at` は `Primary` / `Tail` の網羅的 `match` だけで分岐する。`Option`、`Result`、数値 `command_index`、default branch は使わない。

byte-backed helper は `gui_sfnt_lookup_simple_glyph_path_sink_step` を 1 回だけ呼び、成功した step に `gui_sfnt_simple_glyph_path_sink_step_action_at` を適用する。下位の contour / curve / table helper、metadata unwrap、`*_with_tables` bypass、font fallback、renderer、platform API、rasterization、full outline allocation は行わない。

### SFNT simple glyph path sink action traversal step

F4v は F4u の 1 action projection を、contour 内で順に読むための traversal step へ拡張する段階である。これは real sink mutation、callback、full outline allocation、`Vec` command stream、renderer command、rasterizer ではない。F4v の責務は、`Primary -> Tail -> F4s source next` の遷移を enum data として固定することである。

```text
GuiSfntSimpleGlyphPathSinkActionCursor:
    contour_cursor GuiSfntSimpleGlyphPathContourCursor
    action_slot GuiSfntSimpleGlyphPathSinkActionSlot

GuiSfntSimpleGlyphPathSinkActionNext:
    Continue GuiSfntSimpleGlyphPathSinkActionCursor
    EndContour

GuiSfntSimpleGlyphPathSinkActionStep:
    cursor GuiSfntSimpleGlyphPathSinkActionCursor
    sink_step GuiSfntSimpleGlyphPathSinkStep
    action GuiSfntSimpleGlyphPathSinkAction
    next GuiSfntSimpleGlyphPathSinkActionNext
```

`GuiSfntSimpleGlyphPathSinkActionCursor` は既存の checked `GuiSfntSimpleGlyphPathContourCursor` と F4u の action slot を合成した cursor である。新しい数値 action index、command index、loop counter、ad-hoc traversal counter は導入しない。既存 contour cursor が持つ `contour_index` / `edge_index` は、F4s で検証される contour event traversal の authority として保持する。

next の規則は action payload と独立している。

```text
action_slot = Primary
    -> Continue same contour_cursor Tail

action_slot = Tail and sink_step.source_step.next = Continue next_cursor
    -> Continue next_cursor Primary

action_slot = Tail and sink_step.source_step.next = EndContour
    -> EndContour
```

`Primary -> Tail` は primary action が `EmitEvent` でも `Reject` でも同じである。`Tail -> source_step.next` は tail action が `CloseContour` でも `NoAction` でも同じである。action value は future sink が何を消費するかを表し、next value はどこへ進むかだけを表す。

public pure helper と byte-backed helper は次である。

```text
gui_sfnt_simple_glyph_path_sink_action_next_from_step:
    sink_step &GuiSfntSimpleGlyphPathSinkStep
    action_slot GuiSfntSimpleGlyphPathSinkActionSlot
    -> GuiSfntSimpleGlyphPathSinkActionNext

gui_sfnt_simple_glyph_path_sink_action_step_from_sink_step:
    sink_step &GuiSfntSimpleGlyphPathSinkStep
    action_slot GuiSfntSimpleGlyphPathSinkActionSlot
    -> GuiSfntSimpleGlyphPathSinkActionStep

gui_sfnt_lookup_simple_glyph_path_sink_action_step:
    bytes &ByteBuf
    face_index Option i32
    cursor GuiSfntSimpleGlyphPathSinkActionCursor
    policy &GuiSfntSimpleGlyphPathSinkPolicy
    -> Result GuiSfntSimpleGlyphPathSinkActionStep GuiSfntParseError
```

`gui_sfnt_simple_glyph_path_sink_action_step_from_sink_step` は action selection を F4u の `gui_sfnt_simple_glyph_path_sink_step_action_at` に委譲し、primary / tail action の中身を再分類しない。

byte-backed helper は action cursor から contour cursor と action slot を読み、`gui_sfnt_lookup_simple_glyph_path_sink_step` を 1 回だけ呼び、成功した step に pure action step projection を適用する。下位の contour / curve / table helper、metadata unwrap、`*_with_tables` bypass、font fallback、renderer、platform API、rasterization、full outline allocation は行わない。

### SFNT simple glyph path sink action start cursor

F4w は F4v の action traversal に、contour-local action stream の開始 cursor を与える段階である。これは glyph outline の列挙、sink mutation、action payload lookup、policy evaluation、allocation、rasterization ではない。開始位置は必ず contour edge `0`、event slot `First`、action slot `Primary` である。

public helper は pure constructor と byte-backed validated entry point に分ける。

```text
gui_sfnt_simple_glyph_path_sink_action_start_cursor:
    glyph GuiGlyphId
    contour_index i32
    -> GuiSfntSimpleGlyphPathSinkActionCursor

gui_sfnt_lookup_simple_glyph_path_sink_action_start_cursor:
    bytes &ByteBuf
    face_index Option i32
    glyph GuiGlyphId
    contour_index i32
    -> Result GuiSfntSimpleGlyphPathSinkActionCursor GuiSfntParseError
```

`gui_sfnt_simple_glyph_path_sink_action_start_cursor` は unchecked value constructor である。`GuiSfntSimpleGlyphPathContourCursor` を `edge_index = 0` / `GuiSfntSimpleGlyphPathSinkEventSlot::First` で作り、それを `GuiSfntSimpleGlyphPathSinkActionSlot::Primary` と合成する。byte 妥当性、contour 存在、point 数、span 範囲は検査しない。

`gui_sfnt_lookup_simple_glyph_path_sink_action_start_cursor` は byte-backed entry point であり、`gui_sfnt_lookup_simple_glyph_contour_span` を 1 回だけ呼ぶ。成功した場合にだけ pure start cursor helper へ委譲する。最初の action payload は読まず、F4v action step lookup、F4t sink step lookup、F4s contour step lookup、point / curve / path command helper、sink policy、renderer、rasterizer、platform font API は呼ばない。

この分離により、開始位置の型構成は cheap test で確認でき、byte 妥当性は既存 contour span contract に集約される。pure constructor が contour の存在や byte 妥当性を証明するものとして document してはならない。

### SFNT simple glyph path sink action start step

F4x は F4w の start cursor と F4v の action step lookup を接続し、contour の first action step を読む convenience entry point を追加する段階である。これは contour stream、real sink、full outline allocation、command list、renderer、rasterizer ではない。

public helper は次である。

```text
gui_sfnt_lookup_simple_glyph_path_sink_action_start_step:
    bytes &ByteBuf
    face_index Option i32
    glyph GuiGlyphId
    contour_index i32
    policy &GuiSfntSimpleGlyphPathSinkPolicy
    -> Result GuiSfntSimpleGlyphPathSinkActionStep GuiSfntParseError
```

この helper は `gui_sfnt_simple_glyph_path_sink_action_start_cursor glyph contour_index` で unchecked start cursor を作り、`gui_sfnt_lookup_simple_glyph_path_sink_action_step bytes face_index start_cursor policy` を 1 回だけ呼ぶ。byte-backed start cursor helper は呼ばない。理由は、`gui_sfnt_lookup_simple_glyph_path_sink_action_step` が既に F4t/F4s 経由で contour span 検証、edge range 検証、path command lookup、policy decision を行うためである。ここで byte-backed start cursor helper を先に呼ぶと contour span 検証が二重になる。

`Result::Err` は下位 action step lookup の parse/range error をそのまま伝播する。policy reject は `Result::Err` ではなく `Result::Ok GuiSfntSimpleGlyphPathSinkActionStep` の `action = Reject` payload として残る。F4x は error taxonomy を変更してはならない。

F4x は `gui_sfnt_lookup_simple_glyph_path_sink_action_start_cursor`、`gui_sfnt_lookup_simple_glyph_contour_span`、`gui_sfnt_lookup_simple_glyph_path_sink_step`、F4s/F4t より下位の lookup helper を直接呼ばない。検証と payload construction の authority は F4v action step lookup に集約する。

### SFNT simple glyph path sink action step advance

F4y は F4v の `GuiSfntSimpleGlyphPathSinkActionStep.next` を、byte-backed lookup 済みの次 step または contour 終端へ 1 段だけ進める段階である。これは loop traversal、iterator、real sink、full outline allocation、renderer、rasterizer ではない。

terminal state は `Option::None` や `Result::Err` ではなく、専用 enum で表す。

```text
GuiSfntSimpleGlyphPathSinkActionStepAdvance:
    Continue GuiSfntSimpleGlyphPathSinkActionStep
    EndContour

gui_sfnt_lookup_simple_glyph_path_sink_action_step_advance:
    bytes &ByteBuf
    face_index Option i32
    step &GuiSfntSimpleGlyphPathSinkActionStep
    policy &GuiSfntSimpleGlyphPathSinkPolicy
    -> Result GuiSfntSimpleGlyphPathSinkActionStepAdvance GuiSfntParseError
```

helper は `gui_sfnt_simple_glyph_path_sink_action_step_next step` を読み、その enum だけを `match` する。

```text
next = Continue cursor
    -> gui_sfnt_lookup_simple_glyph_path_sink_action_step bytes face_index cursor policy
    -> Result::Ok GuiSfntSimpleGlyphPathSinkActionStepAdvance::Continue next_step

next = EndContour
    -> Result::Ok GuiSfntSimpleGlyphPathSinkActionStepAdvance::EndContour
```

`Result::Err` は `Continue cursor` の下位 action step lookup から来る parse/range/table error だけを伝播する。`EndContour` は successful terminal state であり、error ではない。policy reject は次 step の `action = Reject` payload として残り、F4y が `Reject` / `NoAction` / `CloseContour` を見て traversal を変えることは禁止する。

F4y は start cursor helper、start step helper、sink action lookup、sink step lookup、contour step lookup、下位 point / curve / path helper、metadata parser、`*_with_tables` helper、`Vec` / `push`、renderer、rasterizer、platform API を直接呼ばない。

### SFNT simple glyph path sink action step item

F4z は現在の `GuiSfntSimpleGlyphPathSinkActionStep` と、F4y で byte-backed lookup 済みになった `GuiSfntSimpleGlyphPathSinkActionStepAdvance` を 1 つの typed item に束ねる段階である。これは後続の real sink / contour stream が読む 1 action 分の安定した入力単位であり、loop traversal、real sink mutation、callback、`Vec` command list、full outline allocation、renderer、rasterizer ではない。

```text
GuiSfntSimpleGlyphPathSinkActionStepItem:
    step GuiSfntSimpleGlyphPathSinkActionStep
    advance GuiSfntSimpleGlyphPathSinkActionStepAdvance

gui_sfnt_lookup_simple_glyph_path_sink_action_step_item:
    bytes &ByteBuf
    face_index Option i32
    step &GuiSfntSimpleGlyphPathSinkActionStep
    policy &GuiSfntSimpleGlyphPathSinkPolicy
    -> Result GuiSfntSimpleGlyphPathSinkActionStepItem GuiSfntParseError
```

helper は `gui_sfnt_lookup_simple_glyph_path_sink_action_step_advance bytes face_index step policy` にだけ委譲する。`Result::Err` はそのまま伝播し、`Result::Ok advance` なら現在 step を明示コピーして `GuiSfntSimpleGlyphPathSinkActionStepItem` に格納する。

F4z helper は action payload を見ない。`Reject`、`NoAction`、`CloseContour` の処理、start step composition、contour-wide traversal、event emission、sink mutation、allocation failure recovery は後続 phase の責務である。F4z は start cursor/start step helper、F4v action step lookup、sink action lookup、sink step lookup、contour step lookup、下位 point / curve / path helper、metadata parser、`*_with_tables` helper、`Vec` / `push`、renderer、rasterizer、platform API を直接呼ばない。

### SFNT simple glyph path sink action start item

F4aa は F4x の first action step lookup と F4z の action step item lookup を接続し、contour の最初の action item を読む public helper を追加する段階である。これは contour-wide traversal、iterator、real sink、callback、command list、full outline allocation、renderer、rasterizer ではない。

```text
gui_sfnt_lookup_simple_glyph_path_sink_action_start_item:
    bytes &ByteBuf
    face_index Option i32
    glyph GuiGlyphId
    contour_index i32
    policy &GuiSfntSimpleGlyphPathSinkPolicy
    -> Result GuiSfntSimpleGlyphPathSinkActionStepItem GuiSfntParseError
```

helper は次の 2 段だけを行う。

```text
gui_sfnt_lookup_simple_glyph_path_sink_action_start_step bytes face_index glyph contour_index policy
    Err error -> Err error
    Ok start_step:
        gui_sfnt_lookup_simple_glyph_path_sink_action_step_item bytes face_index &start_step policy
            Err error -> Err error
            Ok item -> Ok item
```

`gui_sfnt_lookup_simple_glyph_path_sink_action_start_step` は 1 回だけ呼び、`gui_sfnt_lookup_simple_glyph_path_sink_action_step_item` も 1 回だけ呼ぶ。F4aa helper 自体は start cursor を作らず、action payload を読まず、`Reject` / `NoAction` / `CloseContour` で traversal を変えない。contour 終端は F4z item 内の `GuiSfntSimpleGlyphPathSinkActionStepAdvance::EndContour` に残り、`Option::None` や hidden no-op へ変換しない。

F4aa は action start cursor helper、F4v action step lookup、F4y advance helper、sink action lookup、sink step lookup、contour step lookup、下位 point / curve / path helper、metadata parser、`*_with_tables` helper、`Vec` / `push`、renderer、rasterizer、platform API を直接呼ばない。検証と action payload construction の authority は F4x/F4z の既存境界に残す。

### SFNT simple glyph path sink action item next

F4ab は F4z/F4aa で得た action item の checked advance を、次の action item または contour terminal state へ 1 段だけ解決する段階である。これは contour-wide loop、iterator owner、real sink mutation、callback、command list、full outline allocation、renderer、rasterizer ではない。

```text
GuiSfntSimpleGlyphPathSinkActionItemNext:
    Continue GuiSfntSimpleGlyphPathSinkActionStepItem
    EndContour
```

```text
gui_sfnt_lookup_simple_glyph_path_sink_action_item_next:
    bytes &ByteBuf
    face_index Option i32
    item &GuiSfntSimpleGlyphPathSinkActionStepItem
    policy &GuiSfntSimpleGlyphPathSinkPolicy
    -> Result GuiSfntSimpleGlyphPathSinkActionItemNext GuiSfntParseError
```

helper は `gui_sfnt_simple_glyph_path_sink_action_step_item_advance item` を 1 回だけ読み、`Continue next_step` の場合だけ `gui_sfnt_lookup_simple_glyph_path_sink_action_step_item bytes face_index &next_step policy` を 1 回だけ呼ぶ。`EndContour` は successful terminal state なので `Result::Ok GuiSfntSimpleGlyphPathSinkActionItemNext::EndContour` として返す。

F4ab は action payload を読まない。`Reject`、`NoAction`、`CloseContour` は future sink consumer が消費する payload であり、次 item の有無を決める authority ではない。`EndContour` を `Result::Err`、`Option::None`、silent no-op、fallback branch に変換してはならない。

F4ab は start cursor / start step / start item helper、F4v action step lookup、F4y advance helper、sink action lookup、sink step lookup、contour step lookup、下位 point / curve / path helper、metadata parser、`*_with_tables` helper、`Vec` / `push`、renderer、rasterizer、platform API を直接呼ばない。検証と next step construction の authority は F4z item が保持する checked advance と F4z step item lookup に残す。

### SFNT simple glyph path sink action consumer item

F4ac は F4z/F4aa の action item から、future sink consumer が 1 action 分として読む packet を作る段階である。F4ab が「どこへ進むか」だけを返すのに対し、F4ac は「今回何を消費するか」と「次にどこへ進むか」を同じ typed value に束ねる。

```text
GuiSfntSimpleGlyphPathSinkActionConsumerItem:
    action GuiSfntSimpleGlyphPathSinkAction
    next GuiSfntSimpleGlyphPathSinkActionItemNext
```

```text
gui_sfnt_lookup_simple_glyph_path_sink_action_consumer_item:
    bytes &ByteBuf
    face_index Option i32
    item &GuiSfntSimpleGlyphPathSinkActionStepItem
    policy &GuiSfntSimpleGlyphPathSinkPolicy
    -> Result GuiSfntSimpleGlyphPathSinkActionConsumerItem GuiSfntParseError
```

helper は `item.step` を current action の copy のためだけに読み、`gui_sfnt_simple_glyph_path_sink_action_step_action` で action を取得する。次状態は `gui_sfnt_lookup_simple_glyph_path_sink_action_item_next` を 1 回だけ呼んで得る。`Result::Err` はそのまま伝播し、`Result::Ok next` の場合だけ `GuiSfntSimpleGlyphPathSinkActionConsumerItem action next` を返す。

F4ac は real sink、iterator、contour-wide consumer、callback、mutable sink state、command list、full outline allocation、renderer、rasterizer ではない。`EmitEvent`、`Reject`、`NoAction`、`CloseContour` の payload は解釈せず、packet の `action` に保持する。unsupported や terminal を hidden fallback、silent no-op、`Option::None` に変換してはならない。

F4ac は F4z/F4y/F4v/start/lower lookup、metadata parser、`*_with_tables` helper、`Vec` / `push`、loop、renderer、rasterizer、platform API、host text measurement、font fallback を直接呼ばない。後続の real sink はこの packet を consume するが、この phase では consume policy、sink owner、allocation recovery、contour closure、winding / fill rule をまだ定義しない。

### SFNT simple glyph path sink action consumer item next

F4ad は F4ac の consumer item を 1 段だけ進め、次の consumer item または contour terminal state を返す段階である。これは contour-wide loop、iterator owner、real sink mutation、callback、command list、full outline allocation、renderer、rasterizer ではない。

```text
GuiSfntSimpleGlyphPathSinkActionConsumerItemNext:
    Continue GuiSfntSimpleGlyphPathSinkActionConsumerItem
    EndContour
```

```text
gui_sfnt_lookup_simple_glyph_path_sink_action_consumer_item_next:
    bytes &ByteBuf
    face_index Option i32
    item &GuiSfntSimpleGlyphPathSinkActionConsumerItem
    policy &GuiSfntSimpleGlyphPathSinkPolicy
    -> Result GuiSfntSimpleGlyphPathSinkActionConsumerItemNext GuiSfntParseError
```

helper は `gui_sfnt_simple_glyph_path_sink_action_consumer_item_next item` を 1 回だけ読む。`Continue next_item` の場合だけ `gui_sfnt_lookup_simple_glyph_path_sink_action_consumer_item bytes face_index &next_item policy` を 1 回だけ呼び、`Result::Ok next_consumer_item` を `Result::Ok GuiSfntSimpleGlyphPathSinkActionConsumerItemNext::Continue next_consumer_item` として返す。`EndContour` は successful terminal state なので `Result::Ok GuiSfntSimpleGlyphPathSinkActionConsumerItemNext::EndContour` として返す。

F4ad は current action を読まず、`EmitEvent`、`Reject`、`NoAction`、`CloseContour` payload を解釈しない。F4ad の authority は F4ac packet が保持する checked next state と、次 packet を構成する F4ac helper に限定する。terminal state を `Result::Err`、`Option::None`、silent no-op、fallback branch に変換してはならない。

F4ad は F4ab/F4z/F4y/F4v/start/lower lookup、metadata parser、`*_with_tables` helper、`Vec` / `push`、loop、current point state、renderer、rasterizer、platform API、host text measurement、font fallback を直接呼ばない。後続の contour-wide consumer は F4ad を繰り返し呼べるが、この phase では反復制御、sink owner、allocation recovery、winding / fill rule をまだ定義しない。

### SFNT simple glyph path sink action apply state

F4ae は F4ac/F4ad が運ぶ `GuiSfntSimpleGlyphPathSinkAction` を 1 個だけ消費し、domain status と diagnostic count を返す pure boundary である。これは real sink、contour-wide loop、outline builder、renderer、rasterizer、platform API ではない。

```text
GuiSfntSimpleGlyphPathSinkActionApplyStatus:
    EmittedEvent GuiSfntSimpleGlyphPathSinkEvent
    Rejected GuiSfntSimpleGlyphPathSinkRejectReason
    ClosedContour GuiSfntSimpleGlyphPathContourClose
    NoAction

GuiSfntSimpleGlyphPathSinkActionApplyState:
    emitted_event_count i32
    reject_count i32
    close_contour_count i32
    no_action_count i32

GuiSfntSimpleGlyphPathSinkActionApplyStep:
    state GuiSfntSimpleGlyphPathSinkActionApplyState
    status GuiSfntSimpleGlyphPathSinkActionApplyStatus
```

```text
gui_sfnt_simple_glyph_path_sink_action_apply_state_apply_action:
    state GuiSfntSimpleGlyphPathSinkActionApplyState
    action GuiSfntSimpleGlyphPathSinkAction
    -> GuiSfntSimpleGlyphPathSinkActionApplyStep
```

helper は action を `match` し、`EmitEvent` は `EmittedEvent event` と `emitted_event_count + 1`、`Reject` は `Rejected reason` と `reject_count + 1`、`CloseContour` は `ClosedContour close` と `close_contour_count + 1`、`NoAction` は `NoAction` と `no_action_count + 1` を返す。増える count は常に 1 種類だけである。

`Reject` は malformed font を表す parse error ではなく、policy が返した typed domain status なので `Result::Err` に変換しない。`NoAction` は silent no-op ではなく、「明示的に `NoAction` を消費した」status として保持する。

F4ae の count は test / diagnostic / contract 検査用の集計であり、cursor、next state、traversal authority ではない。走査位置と次 item の authority は F4ac/F4ad の consumer item next に残す。F4ae は `Vec` / `push`、loop、current point state、outline allocation、lower lookup、metadata parser、renderer、rasterizer、platform API、host text measurement、font fallback を直接使わない。

### SFNT simple glyph path sink action consumer apply step

F4af は F4ac の consumer item を 1 action 分だけ F4ae の apply state に適用し、apply result と保存済み checked continuation を同じ typed value に束ねる段階である。これは advance helper、byte-backed lookup、contour-wide loop、real sink、renderer、rasterizer ではない。

```text
GuiSfntSimpleGlyphPathSinkActionConsumerApplyStep:
    apply_step GuiSfntSimpleGlyphPathSinkActionApplyStep
    next GuiSfntSimpleGlyphPathSinkActionItemNext
```

```text
gui_sfnt_simple_glyph_path_sink_action_consumer_item_apply:
    state GuiSfntSimpleGlyphPathSinkActionApplyState
    item &GuiSfntSimpleGlyphPathSinkActionConsumerItem
    -> GuiSfntSimpleGlyphPathSinkActionConsumerApplyStep
```

helper は `item.action` と `item.next` をそれぞれ 1 回だけ読む。`item.action` は `gui_sfnt_simple_glyph_path_sink_action_apply_state_apply_action state action` へ 1 回だけ渡し、返った `apply_step` と `item.next` の copy を `GuiSfntSimpleGlyphPathSinkActionConsumerApplyStep` に束ねる。

F4af は `GuiSfntSimpleGlyphPathSinkActionConsumerItemNext` を作らず、`gui_sfnt_lookup_simple_glyph_path_sink_action_consumer_item_next` も呼ばない。次 consumer item を byte-backed に解決する authority は F4ad に残す。F4af の `next` は F4ac packet に保存されている `GuiSfntSimpleGlyphPathSinkActionItemNext` であり、新しい traversal decision ではない。

F4af は action payload を直接 `match` しない。`Reject`、`CloseContour`、`NoAction` の解釈は F4ae apply helper に委譲する。`Result`、`Option`、`Vec` / `push`、loop、current point state、outline allocation、lower lookup、metadata parser、renderer、rasterizer、platform API、host text measurement、font fallback を直接使わない。

### SFNT simple glyph path sink action consumer apply terminal

F4ag は F4af の `GuiSfntSimpleGlyphPathSinkActionConsumerApplyStep` を future consumer loop が扱いやすい terminal 判定へ分類する段階である。これは loop、next lookup、sink mutation、renderer、rasterizer ではない。

```text
GuiSfntSimpleGlyphPathSinkActionConsumerApplyTerminal:
    Continue GuiSfntSimpleGlyphPathSinkActionConsumerApplyStep
    Rejected GuiSfntSimpleGlyphPathSinkRejectReason
    EndContour GuiSfntSimpleGlyphPathSinkActionConsumerApplyStep
```

```text
gui_sfnt_simple_glyph_path_sink_action_consumer_apply_terminal_from_step:
    step &GuiSfntSimpleGlyphPathSinkActionConsumerApplyStep
    -> GuiSfntSimpleGlyphPathSinkActionConsumerApplyTerminal
```

判定順は固定である。まず `step.apply_step.status` が `Rejected reason` なら `Rejected reason` を返す。これは malformed SFNT bytes ではなく sink policy の domain terminal なので `Result::Err` に変換しない。reject でなければ、F4af が保存している `step.next` を読む。`Continue item` なら `Continue step`、`EndContour` なら `EndContour step` を返す。

`NoAction` は silent skip ではないが、それだけで terminal にはしない。`NoAction + Continue` は `Continue`、`NoAction + EndContour` は `EndContour` である。`ClosedContour` status も同様に保存済み `next` に従う。これにより、action payload の意味と traversal authority を混ぜない。

F4ag は `gui_sfnt_lookup_simple_glyph_path_sink_action_consumer_item_next` を呼ばず、`GuiSfntSimpleGlyphPathSinkActionConsumerItemNext` も作らない。保存済み `GuiSfntSimpleGlyphPathSinkActionItemNext` だけを読む。`Vec` / `push`、loop、current point state、outline allocation、lower lookup、metadata parser、renderer、rasterizer、platform API、host text measurement、font fallback を直接使わない。

### SFNT simple glyph path sink action consumer apply advance

F4ah は F4ag の terminal 判定を使い、apply 後の consumer stream を 1 step だけ進める byte-backed boundary である。これは contour-wide loop、iterator、real sink mutation、outline builder、renderer、rasterizer ではない。

```text
GuiSfntSimpleGlyphPathSinkActionConsumerApplyAdvance:
    Continue GuiSfntSimpleGlyphPathSinkActionConsumerItem
    Rejected GuiSfntSimpleGlyphPathSinkRejectReason
    EndContour
```

```text
gui_sfnt_lookup_simple_glyph_path_sink_action_consumer_apply_advance:
    bytes &ByteBuf
    face_index Option i32
    step &GuiSfntSimpleGlyphPathSinkActionConsumerApplyStep
    policy &GuiSfntSimpleGlyphPathSinkPolicy
    -> Result GuiSfntSimpleGlyphPathSinkActionConsumerApplyAdvance GuiSfntParseError
```

helper は `gui_sfnt_simple_glyph_path_sink_action_consumer_apply_terminal_from_step step` を 1 回だけ呼ぶ。`Rejected reason` は `Result::Ok Rejected reason`、`EndContour` は `Result::Ok EndContour` として返す。どちらも malformed SFNT bytes ではないので `Result::Err` にはしない。

`Continue continue_step` の場合だけ、`continue_step` に保存された `GuiSfntSimpleGlyphPathSinkActionItemNext` を読む。`Continue next_item` なら `gui_sfnt_lookup_simple_glyph_path_sink_action_consumer_item bytes face_index &next_item policy` を 1 回だけ呼び、成功時は `Continue next_consumer_item` として返す。`EndContour` が出た場合は `EndContour` を成功 terminal として返す。

F4ah は original `GuiSfntSimpleGlyphPathSinkActionConsumerItem` を要求しない。F4af が保存した checked next を authority として使う。したがって `gui_sfnt_lookup_simple_glyph_path_sink_action_consumer_item_next` は呼ばない。これは F4ad の direct wrapper ではなく、F4ag terminal と保存済み `ActionItemNext` から F4ac lookup へ接続する 1 step boundary である。

F4ah は action payload を直接 `match` せず、apply をやり直さない。`Vec` / `push`、loop、current point state、outline allocation、lower lookup、metadata parser、renderer、rasterizer、platform API、host text measurement、font fallback を直接使わない。

### SFNT simple glyph path sink action consumer consume once

F4ai は 1 consumer item を「apply してから advance する」境界である。ただし、単に `GuiSfntSimpleGlyphPathSinkActionConsumerApplyAdvance` だけを返してはいけない。F4af の apply step には更新後の apply state と status が含まれ、future loop や diagnostics がこれを読むためである。

```text
GuiSfntSimpleGlyphPathSinkActionConsumerConsumeStep:
    apply_step GuiSfntSimpleGlyphPathSinkActionConsumerApplyStep
    advance GuiSfntSimpleGlyphPathSinkActionConsumerApplyAdvance
```

```text
gui_sfnt_lookup_simple_glyph_path_sink_action_consumer_item_consume_once:
    bytes &ByteBuf
    face_index Option i32
    state GuiSfntSimpleGlyphPathSinkActionApplyState
    item &GuiSfntSimpleGlyphPathSinkActionConsumerItem
    policy &GuiSfntSimpleGlyphPathSinkPolicy
    -> Result GuiSfntSimpleGlyphPathSinkActionConsumerConsumeStep GuiSfntParseError
```

helper は `gui_sfnt_simple_glyph_path_sink_action_consumer_item_apply state item` を 1 回だけ呼び、得られた `apply_step` を `gui_sfnt_lookup_simple_glyph_path_sink_action_consumer_apply_advance bytes face_index &apply_step policy` へ 1 回だけ渡す。advance が `Result::Err` なら malformed SFNT parse/range failure としてそのまま返す。advance が `Result::Ok advance` なら、同じ `apply_step` と `advance` を `GuiSfntSimpleGlyphPathSinkActionConsumerConsumeStep` に束ねて返す。

F4ai は F4ag を直接呼ばない。terminal classification は F4ah の責務である。F4ai は `gui_sfnt_lookup_simple_glyph_path_sink_action_consumer_item_next`、F4ad/F4ab/F4z/F4y/F4v/start/lower lookup、metadata parser、`*_with_tables` を直接呼ばない。action payload を直接 `match` せず、`Vec` / `push`、loop、current point state、outline allocation、renderer、rasterizer、platform API、host text measurement、font fallback を直接使わない。

### SFNT simple glyph path sink action start consumer item

F4aj は contour start から future sink consumer の初期 packet を作る byte-backed boundary である。これは F4aa の start item と F4ac の consumer item を合成するだけで、consume、apply、post-apply advance、contour-wide loop、real sink mutation は行わない。

```text
gui_sfnt_lookup_simple_glyph_path_sink_action_start_consumer_item:
    bytes &ByteBuf
    face_index Option i32
    glyph GuiGlyphId
    contour_index i32
    policy &GuiSfntSimpleGlyphPathSinkPolicy
    -> Result GuiSfntSimpleGlyphPathSinkActionConsumerItem GuiSfntParseError
```

helper は `gui_sfnt_lookup_simple_glyph_path_sink_action_start_item bytes face_index glyph contour_index policy` を 1 回だけ呼ぶ。`Result::Err error` なら parse/range/table error としてそのまま返す。`Result::Ok item` なら `gui_sfnt_lookup_simple_glyph_path_sink_action_consumer_item bytes face_index &item policy` を 1 回だけ呼び、その結果をそのまま返す。

ここで「advance しない」とは、F4ad の consumer item next、F4af apply、F4ah post-apply advance、F4ai consume once を呼ばないという意味である。F4ac は consumer item を作る契約上、checked `GuiSfntSimpleGlyphPathSinkActionItemNext` を内部で解決する。それは F4ac の責務であり、F4aj が新しい traversal authority を持つことではない。

F4aj は `GuiSfntSimpleGlyphPathSinkActionConsumerItemNext` を作らず、`gui_sfnt_lookup_simple_glyph_path_sink_action_consumer_item_next`、`gui_sfnt_lookup_simple_glyph_path_sink_action_consumer_item_consume_once`、F4af/F4ah/F4ab/F4z/F4y/F4v/lower lookup、metadata parser、`*_with_tables` を直接呼ばない。action payload を直接 `match` せず、`Vec` / `push`、loop、current point state、outline allocation、renderer、rasterizer、platform API、host text measurement、font fallback を直接使わない。

### SFNT simple glyph path sink action start consume once

F4ak は contour start から first consumer item を作り、その 1 item だけを consume する byte-backed boundary である。これは F4aj と F4ai の薄い合成であり、contour-wide loop、iterator、real sink mutation、full outline builder、renderer、rasterizer ではない。

```text
gui_sfnt_lookup_simple_glyph_path_sink_action_start_consume_once:
    bytes &ByteBuf
    face_index Option i32
    state GuiSfntSimpleGlyphPathSinkActionApplyState
    glyph GuiGlyphId
    contour_index i32
    policy &GuiSfntSimpleGlyphPathSinkPolicy
    -> Result GuiSfntSimpleGlyphPathSinkActionConsumerConsumeStep GuiSfntParseError
```

helper は `gui_sfnt_lookup_simple_glyph_path_sink_action_start_consumer_item bytes face_index glyph contour_index policy` を 1 回だけ呼ぶ。`Result::Err error` なら parse/range/table error としてそのまま返す。`Result::Ok consumer_item` なら `gui_sfnt_lookup_simple_glyph_path_sink_action_consumer_item_consume_once bytes face_index state &consumer_item policy` を 1 回だけ呼び、その結果をそのまま返す。

F4ak の戻り値は F4ai と同じ `GuiSfntSimpleGlyphPathSinkActionConsumerConsumeStep` である。これにより、最初の action を consume した後の apply state / status と post-consume advance を両方保持する。`GuiSfntSimpleGlyphPathSinkActionConsumerApplyAdvance` だけへ縮約してはいけない。

F4ak は F4aa/F4ac/F4ad/F4af/F4ah/F4ab/F4z/F4y/F4v/lower lookup、metadata parser、`*_with_tables` を直接呼ばない。`GuiSfntSimpleGlyphPathSinkActionConsumerItemNext` を作らず、action payload を直接 `match` せず、`Vec` / `push`、loop、current point state、outline allocation、renderer、rasterizer、platform API、host text measurement、font fallback を直接使わない。

### SFNT simple glyph path sink action consumer consume step apply summary

F4al は `GuiSfntSimpleGlyphPathSinkActionConsumerConsumeStep` から、consume 後の apply state と消費済み action status を安定した public helper で読む段階である。これは future loop が内部の `consume_step -> consumer_apply_step -> inner_apply_step` layout へ直接依存しないようにするための pure projection であり、loop、iterator、real sink、byte lookup、renderer、rasterizer ではない。

```text
gui_sfnt_simple_glyph_path_sink_action_consumer_consume_step_apply_state:
    step &GuiSfntSimpleGlyphPathSinkActionConsumerConsumeStep
    -> GuiSfntSimpleGlyphPathSinkActionApplyState

gui_sfnt_simple_glyph_path_sink_action_consumer_consume_step_apply_status:
    step &GuiSfntSimpleGlyphPathSinkActionConsumerConsumeStep
    -> GuiSfntSimpleGlyphPathSinkActionApplyStatus
```

両 helper は `gui_sfnt_simple_glyph_path_sink_action_consumer_consume_step_apply_step step` を 1 回だけ呼び、得られた `GuiSfntSimpleGlyphPathSinkActionConsumerApplyStep` から `gui_sfnt_simple_glyph_path_sink_action_consumer_apply_step_apply_step &consumer_apply_step` を 1 回だけ呼ぶ。state helper は `gui_sfnt_simple_glyph_path_sink_action_apply_step_state &inner_apply_step` を 1 回だけ呼び、status helper は `gui_sfnt_simple_glyph_path_sink_action_apply_step_status &inner_apply_step` を 1 回だけ呼ぶ。

F4al は consume step の `advance` を読まない。`Result` / `Option`、byte-backed lookup、consumer item next、consume-once、start helper、action payload direct match、`Vec` / `push`、loop、current point state、outline allocation、renderer、rasterizer、platform API、host text measurement、font fallback を直接使わない。

### SFNT simple glyph path sink action consumer consume summary

F4am は `GuiSfntSimpleGlyphPathSinkActionConsumerConsumeStep` を、future loop が直接扱うための flat summary value へ変換する段階である。F4al が apply side だけを読む helper であるのに対し、F4am は F4al の state / status と既存 `advance` accessor を 1 value に束ねる。これは loop、iterator、real sink、byte lookup、renderer、rasterizer ではなく、すでに計算済みの state / status / advance を読むだけの pure projection である。

```text
GuiSfntSimpleGlyphPathSinkActionConsumerConsumeSummary:
    state GuiSfntSimpleGlyphPathSinkActionApplyState
    status GuiSfntSimpleGlyphPathSinkActionApplyStatus
    advance GuiSfntSimpleGlyphPathSinkActionConsumerApplyAdvance
```

```text
gui_sfnt_simple_glyph_path_sink_action_consumer_consume_summary_from_step:
    step &GuiSfntSimpleGlyphPathSinkActionConsumerConsumeStep
    -> GuiSfntSimpleGlyphPathSinkActionConsumerConsumeSummary
```

`summary_from_step` は次の 3 helper をそれぞれ 1 回だけ呼ぶ。

```text
gui_sfnt_simple_glyph_path_sink_action_consumer_consume_step_apply_state step
gui_sfnt_simple_glyph_path_sink_action_consumer_consume_step_apply_status step
gui_sfnt_simple_glyph_path_sink_action_consumer_consume_step_advance step
```

F4am は `advance` enum を新しく解釈しない。`Continue`、`Rejected`、`EndContour` の意味は F4ah の `GuiSfntSimpleGlyphPathSinkActionConsumerApplyAdvance` contract に従う。F4am は `Result` / `Option`、byte-backed lookup、consumer item next、consume-once、start helper、action payload direct match、`Vec` / `push`、loop、current point state、outline allocation、renderer、rasterizer、platform API、host text measurement、font fallback を直接使わない。

### SFNT simple glyph path sink action consumer consume summary terminal

F4an は `GuiSfntSimpleGlyphPathSinkActionConsumerConsumeSummary` に保持された `advance` を、future loop が読む traversal control state へ写す段階である。名前は `Terminal` だが `Continue` も含むため、contour 終端だけを表す型ではない。F4am が summary value を作るだけで `advance` を解釈しないのに対し、F4an は stored advance を 1 回だけ読み、loop 本体から `GuiSfntSimpleGlyphPathSinkActionConsumerApplyAdvance` の storage detail を隠す。

```text
GuiSfntSimpleGlyphPathSinkActionConsumerConsumeSummaryTerminal:
    Continue GuiSfntSimpleGlyphPathSinkActionConsumerItem
    Rejected GuiSfntSimpleGlyphPathSinkRejectReason
    EndContour
```

```text
gui_sfnt_simple_glyph_path_sink_action_consumer_consume_summary_terminal:
    summary &GuiSfntSimpleGlyphPathSinkActionConsumerConsumeSummary
    -> GuiSfntSimpleGlyphPathSinkActionConsumerConsumeSummaryTerminal
```

`summary_terminal` は `gui_sfnt_simple_glyph_path_sink_action_consumer_consume_summary_advance summary` を 1 回だけ呼び、次の同型写像だけを行う。

```text
ApplyAdvance Continue item -> SummaryTerminal Continue item
ApplyAdvance Rejected reason -> SummaryTerminal Rejected reason
ApplyAdvance EndContour -> SummaryTerminal EndContour
```

F4an は `Result` / `Option`、byte-backed lookup、consumer item next、consume-once、start helper、metadata parser、lower glyf lookup、`*_with_tables`、action payload direct match、`Vec` / `push`、loop、current point state、outline allocation、renderer、rasterizer、platform API、host text measurement、font fallback を直接使わない。match 対象は `GuiSfntSimpleGlyphPathSinkActionConsumerApplyAdvance` だけであり、action payload enum を覗かない。

### SFNT simple glyph path sink action start consume summary

F4ap は F4ak の start consume-once と F4am の consume summary projection を薄く合成し、future loop が最初に読む initial summary を返す段階である。F4ao は summary から次 summary へ進めるが、最初の summary を作る責務は持たない。F4ap がその初期境界を提供する。

```text
gui_sfnt_lookup_simple_glyph_path_sink_action_start_consume_summary:
    bytes &ByteBuf
    face_index Option i32
    state GuiSfntSimpleGlyphPathSinkActionApplyState
    glyph GuiGlyphId
    contour_index i32
    policy &GuiSfntSimpleGlyphPathSinkPolicy
    -> Result GuiSfntSimpleGlyphPathSinkActionConsumerConsumeSummary GuiSfntParseError
```

helper は `gui_sfnt_lookup_simple_glyph_path_sink_action_start_consume_once bytes face_index state glyph contour_index policy` を 1 回だけ呼ぶ。`Result::Err error` はそのまま伝播する。`Result::Ok consume_step` の場合だけ `gui_sfnt_simple_glyph_path_sink_action_consumer_consume_summary_from_step &consume_step` を 1 回だけ呼び、`Result::Ok summary` を返す。

F4ap が直接呼んでよい byte-backed lookup は `gui_sfnt_lookup_simple_glyph_path_sink_action_start_consume_once` だけである。start item、start consumer item、consumer item consume-once、summary advance-once、consumer item next lookup、lower glyf lookup、metadata parser、`*_with_tables`、action payload direct match、`Vec` / `push`、full loop、current point state、outline allocation、renderer、rasterizer、platform API、host text measurement、font fallback は直接使わない。

### SFNT simple glyph path sink action consumer consume summary advance once

F4ao は F4am/F4an で作った summary boundary を、byte-backed future loop の 1 step advance boundary へ接続する段階である。これは full loop、iterator owner、real sink mutation、outline allocation、renderer、rasterizer ではない。`Continue` のときだけ次 consumer item を 1 つ消費し、次の summary を返す。`Rejected` と `EndContour` は parse error ではなく、`Result::Ok` の domain terminal として返す。

```text
GuiSfntSimpleGlyphPathSinkActionConsumerConsumeSummaryAdvance:
    Continue GuiSfntSimpleGlyphPathSinkActionConsumerConsumeSummary
    Rejected GuiSfntSimpleGlyphPathSinkRejectReason
    EndContour
```

```text
gui_sfnt_lookup_simple_glyph_path_sink_action_consumer_consume_summary_advance_once:
    bytes &ByteBuf
    face_index Option i32
    summary &GuiSfntSimpleGlyphPathSinkActionConsumerConsumeSummary
    policy &GuiSfntSimpleGlyphPathSinkPolicy
    -> Result GuiSfntSimpleGlyphPathSinkActionConsumerConsumeSummaryAdvance GuiSfntParseError
```

helper は `gui_sfnt_simple_glyph_path_sink_action_consumer_consume_summary_state summary` と `gui_sfnt_simple_glyph_path_sink_action_consumer_consume_summary_terminal summary` をそれぞれ 1 回だけ読む。`Continue item` の場合だけ `gui_sfnt_lookup_simple_glyph_path_sink_action_consumer_item_consume_once bytes face_index state &item policy` を 1 回呼び、成功した `consume_step` を `gui_sfnt_simple_glyph_path_sink_action_consumer_consume_summary_from_step &consume_step` で次 summary へ変換する。

F4ao が直接呼んでよい byte-backed lookup は Continue branch の `gui_sfnt_lookup_simple_glyph_path_sink_action_consumer_item_consume_once` だけである。start helper、consumer item next lookup、lower glyf lookup、metadata parser、`*_with_tables`、action payload direct match、`Vec` / `push`、full loop、current point state、outline allocation、renderer、rasterizer、platform API、host text measurement、font fallback は直接使わない。

### SFNT simple glyph path sink action consumer consume summary drain budget

F4aq は F4ap の initial summary と F4ao の advance-once をつなぎ、contour action consumer を explicit budget 内で domain terminal まで進める boundary である。これは full outline builder ではなく、`Vec` command list、real sink mutation、renderer、rasterizer、platform API を持たない。

```text
GuiSfntSimpleGlyphPathSinkActionConsumerConsumeSummaryDrain:
    EndContour GuiSfntSimpleGlyphPathSinkActionConsumerConsumeSummary
    Rejected GuiSfntSimpleGlyphPathSinkRejectReason GuiSfntSimpleGlyphPathSinkActionConsumerConsumeSummary
    StepBudgetExhausted GuiSfntSimpleGlyphPathSinkActionConsumerConsumeSummary
```

```text
gui_sfnt_lookup_simple_glyph_path_sink_action_consumer_consume_summary_drain_budget:
    bytes &ByteBuf
    face_index Option i32
    summary &GuiSfntSimpleGlyphPathSinkActionConsumerConsumeSummary
    policy &GuiSfntSimpleGlyphPathSinkPolicy
    remaining_steps i32
    -> Result GuiSfntSimpleGlyphPathSinkActionConsumerConsumeSummaryDrain GuiSfntParseError
```

helper は最初に `gui_sfnt_simple_glyph_path_sink_action_consumer_consume_summary_terminal summary` を 1 回だけ読む。`Rejected reason` と `EndContour` は parse error ではなく、budget を消費せず `Result::Ok` の domain result として current summary と一緒に返す。`Continue` かつ `remaining_steps <= 0` の場合は `StepBudgetExhausted current_summary` を返す。これは hidden fallback ではなく、呼び出し側が次の work slice を要求するための typed terminal である。

`Continue` かつ `remaining_steps > 0` の場合だけ `gui_sfnt_lookup_simple_glyph_path_sink_action_consumer_consume_summary_advance_once` を 1 回呼ぶ。`Result::Err error` はそのまま伝播する。`Continue next_summary` の場合は `remaining_steps - 1` で同じ drain helper へ再帰する。F4ao が保守上 `Rejected` または `EndContour` を返した場合は、F4ao に渡した current summary を drain result に入れる。

```text
gui_sfnt_lookup_simple_glyph_path_sink_action_start_consume_summary_drain_budget:
    bytes &ByteBuf
    face_index Option i32
    state GuiSfntSimpleGlyphPathSinkActionApplyState
    glyph GuiGlyphId
    contour_index i32
    policy &GuiSfntSimpleGlyphPathSinkPolicy
    remaining_steps i32
    -> Result GuiSfntSimpleGlyphPathSinkActionConsumerConsumeSummaryDrain GuiSfntParseError
```

start helper は `gui_sfnt_lookup_simple_glyph_path_sink_action_start_consume_summary` を 1 回だけ呼び、成功時だけ drain budget helper へ 1 回渡す。start helper 自体は F4ao、consumer item next lookup、lower glyf lookup、metadata parser、`*_with_tables` を直接呼ばない。

F4aq は action payload direct match、`Vec` / `push`、full outline allocation、renderer、rasterizer、platform API、host text measurement、font fallback を直接使わない。`remaining_steps == 0` と `remaining_steps < 0` はどちらも `StepBudgetExhausted` であり、暗黙に描画や終端成功へ置換しない。

### SFNT simple glyph outline storage capacity

F5a は F4aq の bounded drain result から後続 outline storage の必要量を計算する境界である。ここでは contour / point / edge / path command の個数だけを扱い、point list、contour list、path command list、mask、renderer command、raster output、platform resource は作らない。

F5a の入力は `GuiSfntSimpleGlyphTopology` と caller が選んだ `GuiSfntSimpleGlyphOutlineStorageLimit` である。`GuiSfntSimpleGlyphTopology` の単位は glyph 内の logical contour / logical point count であり、pixel、font unit scale、layout px、device px ではない。F5a の出力は allocation-free な value enum であり、成功・容量不足・topology 不正・command count overflow を文字列や panic に変換しない。

```text
GuiSfntSimpleGlyphOutlineStorageCapacity:
    glyph GuiGlyphId
    contour_count i32
    point_count i32
    edge_count i32
    path_command_pair_count i32
    path_command_count i32
```

`edge_count` は simple glyph contour を閉じた contour edge stream として読むため `point_count` と同じである。`path_command_pair_count` は各 edge が move / draw の pair を持つので `point_count` と同じである。`path_command_count` は `point_count * 2` である。`point_count > 1073741823` は i32 command count に入らないので `CommandCountOverflow` とする。

```text
GuiSfntSimpleGlyphOutlineStorageLimit:
    max_contours i32
    max_points i32
    max_edges i32
    max_path_commands i32
```

limit の各値は 1 以上を許可容量として扱う。0 以下は unlimited ではなく capacity exceeded である。これは caller の設定ミスを silent no-op にしないためである。

```text
GuiSfntSimpleGlyphOutlineCapacityRejectReason:
    ContourCapacityExceeded
    PointCapacityExceeded
    EdgeCapacityExceeded
    CommandCapacityExceeded
```

```text
GuiSfntSimpleGlyphOutlineCapacityRejected:
    reason GuiSfntSimpleGlyphOutlineCapacityRejectReason
    capacity GuiSfntSimpleGlyphOutlineStorageCapacity
    limit GuiSfntSimpleGlyphOutlineStorageLimit
```

```text
GuiSfntSimpleGlyphOutlineCapacityCheck:
    Fits GuiSfntSimpleGlyphOutlineStorageCapacity
    InvalidTopology GuiSfntSimpleGlyphTopology
    CommandCountOverflow GuiSfntSimpleGlyphTopology
    Rejected GuiSfntSimpleGlyphOutlineCapacityRejected
```

`InvalidTopology` は `contour_count <= 0`、`point_count <= 0`、`contour_count > point_count` を表す。これは byte parse error ではなく、capacity planning が受け取った topology value の domain 不正である。byte-backed topology lookup から来る通常経路では既に検査済みであるが、test / virtual event / future headless harness が value を直接作るため、この境界でも enum として明示する。

`GuiSfntSimpleGlyphOutlineCapacityRejectReason` は capacity と limit を比較した後の limit exceed だけを表す。`InvalidTopology` と `CommandCountOverflow` は trusted capacity が作れない状態なので、`GuiSfntSimpleGlyphOutlineCapacityRejected` には入れず、`GuiSfntSimpleGlyphOutlineCapacityCheck` の独立 variant として返す。limit check は contour、point、edge、path command の順で最初の exceeded reason を返す。

F4aq の `StepBudgetExhausted` は capacity success ではない。caller は同じ summary owner を保持したまま次の time slice を要求し、`EndContour` まで進めた後に capacity planning を呼ぶ。`Rejected` は policy/domain terminal なので、outline storage へ進まない。

owner recovery contract:

- F5a は owner を受け取らない pure value layer であり、入力 topology と limit を破棄しない。
- 後続の owner-taking outline storage API は success / capacity exceeded / unsupported / invalid topology を enum で返し、失敗時には input owner と capacity check を返す。
- 失敗 branch で point buffer、contour buffer、sink owner、font face owner を黙って捨ててはいけない。
- 未対応 outline format、host font substitute、tofu glyph substitute、silent success への置換は禁止する。未対応 feature は typed unsupported として返す。

### SFNT simple glyph outline storage owner

F5b は F5a の trusted capacity から、後続 outline builder が使う empty scalar slot storage を確保する最初の owner boundary である。F5b は contour point を復元せず、Bezier command を発行せず、mask / bitmap / render2d command / platform resource を作らない。

F5b の storage は 1 つの `Vec i32` owner だけを持つ。複数 Vec owner の部分確保失敗をこの段階に持ち込まず、失敗時の owner recovery surface を単純に保つためである。

```text
GuiSfntSimpleGlyphOutlineStorage:
    capacity GuiSfntSimpleGlyphOutlineStorageCapacity
    scalar_slots Vec i32
    scalar_slot_count i32
```

`scalar_slot_count` は次の fixed formula である。

```text
scalar_slot_count =
    contour_count
    + point_count
    + point_count
    + edge_count
    + path_command_count
```

内訳は contour endpoint slots、x coordinate slots、y coordinate slots、edge slots、path command tag slots である。F5b の時点では slot の意味だけを予約し、slot へ値を push しない。`Vec` の `len` は 0、`cap` は `scalar_slot_count` でなければならない。

F5b は public constructor で作られた forged capacity も検出する。invalid capacity は capacity exceeded より先に返す。

```text
GuiSfntSimpleGlyphOutlineStorageAllocErrorKind:
    InvalidCapacity
    CapacityRejected
    ScalarSlotCountOverflow
    ScalarSlotStorageAllocFailed
```

```text
GuiSfntSimpleGlyphOutlineStorageAllocError:
    kind GuiSfntSimpleGlyphOutlineStorageAllocErrorKind
    capacity GuiSfntSimpleGlyphOutlineStorageCapacity
    limit GuiSfntSimpleGlyphOutlineStorageLimit
    capacity_check Option GuiSfntSimpleGlyphOutlineCapacityCheck
```

`capacity_check = None` は `InvalidCapacity` のみである。`CapacityRejected`、`ScalarSlotCountOverflow`、`ScalarSlotStorageAllocFailed` は `Some checked` を持つ。これにより、capacity shape が不正な場合に misleading な `CapacityRejected` payload を作らない。

F5b の allocation order:

```text
alloc capacity limit:
    if not shape_is_valid capacity:
        Err InvalidCapacity capacity limit None
    else:
        checked = check_limit capacity limit
        match checked:
            Rejected:
                Err CapacityRejected capacity limit Some checked
            Fits:
                match scalar_slot_count_check capacity:
                    Overflow:
                        Err ScalarSlotCountOverflow capacity limit Some checked
                    Fits scalar_slot_count:
                        vec::with_capacity scalar_slot_count
                            Ok slots:
                                Ok storage capacity slots scalar_slot_count
                            Err:
                                Err ScalarSlotStorageAllocFailed capacity limit Some checked
            other:
                Err InvalidCapacity capacity limit Some checked
```

shape validation checks `point_count <= 1073741823` before comparing `path_command_count == point_count * 2`。`scalar_slot_count` は i32 上限 `2147483647` から staged residual guard で contour、x、y、edge、path command の順に差し引いて検査する。overflow する場合は allocation を試みない。

### SFNT simple glyph outline scalar slot mutation

F5c は F5b の storage owner に scalar value を 1 件追加する mutation boundary である。F5c は storage の slot region をまだ解釈しない。つまり、contour endpoint slot、x slot、y slot、edge slot、path command tag slot のどれへ入る値かは後続 builder phase が決める。

F5c の責務は次だけである。

```text
GuiSfntSimpleGlyphOutlineStorage + i32
    -> Result GuiSfntSimpleGlyphOutlineStorage GuiSfntSimpleGlyphOutlineStoragePushError
```

push failure は storage owner と rejected scalar value を同時に返す。

```text
GuiSfntSimpleGlyphOutlineStoragePushError:
    storage GuiSfntSimpleGlyphOutlineStorage
    scalar_value i32
    error StdErrorKind
```

`scalar_value` は Copy な i32 であるが、error payload に明示的に残す。caller は cleanup、retry、diagnostic 変換のどれを選ぶ場合でも、storage owner と rejected scalar の両方を同じ `match` branch で扱える。

F5c の push helper は `Vec` の failure surface を隠さず次の順序を守る。

```text
push_scalar_slot storage value:
    capacity = storage.capacity
    scalar_slot_count = storage.scalar_slot_count
    scalar_slots = storage.scalar_slots
    match vec::push scalar_slots value:
        Ok next_slots:
            Ok Storage capacity next_slots scalar_slot_count
        Err e:
            error = error_kind &e
            returned_slots = into_owner e
            returned_storage = Storage capacity returned_slots scalar_slot_count
            Err PushError returned_storage value error
```

`error_kind` は `into_owner` が error owner を消費する前に読む。F5c は `vec::push` を 1 回だけ呼び、`vec::with_capacity`、`vec::free`、`vec::filled`、`vec::replace`、`vec::pop` は呼ばない。storage cleanup は F5b の `gui_sfnt_simple_glyph_outline_storage_free` を caller が明示的に呼ぶ。

### SFNT simple glyph outline scalar region cursor

F5d は F5b/F5c の 1 本の scalar slot storage に typed region cursor を重ねる。storage 自体は `Vec i32` owner のまま保ち、region は次の固定範囲だけを表す。

```text
GuiSfntSimpleGlyphOutlineScalarRegion:
    ContourEndpoint
    PointX
    PointY
    Edge
    PathCommandTag

GuiSfntSimpleGlyphOutlineScalarRegionCursor:
    region GuiSfntSimpleGlyphOutlineScalarRegion
    start i32
    end i32
    next_index i32
```

region boundary は、F5b の trusted capacity から次の順序で決まる。

```text
ContourEndpoint  0 .. contour_count
PointX           contour_count .. contour_count + point_count
PointY           contour_count + point_count .. contour_count + point_count + point_count
Edge             contour_count + point_count + point_count .. contour_count + point_count + point_count + edge_count
PathCommandTag   contour_count + point_count + point_count + edge_count .. scalar_slot_count
```

unchecked boundary constructor は public API にしない。公開 API は `gui_sfnt_simple_glyph_outline_scalar_region_cursor_try_from_capacity` であり、capacity shape と scalar slot count overflow を検査してから cursor を返す。検査に失敗した場合は `Result::Err StdErrorKind::InvalidOperation` または `Result::Err StdErrorKind::CapacityExceeded` を返し、境界加算へ進まない。

region push は storage owner、cursor、scalar value を受け取り、成功時は storage owner と進んだ cursor を返す。

```text
GuiSfntSimpleGlyphOutlineRegionPush:
    storage GuiSfntSimpleGlyphOutlineStorage
    cursor GuiSfntSimpleGlyphOutlineScalarRegionCursor

GuiSfntSimpleGlyphOutlineRegionPushErrorKind:
    StorageCapacityInvalid
    CursorInvalid
    CursorRegionMismatch
    StorageCursorMismatch
    RegionFull
    StoragePushFailed

GuiSfntSimpleGlyphOutlineRegionPushError:
    storage GuiSfntSimpleGlyphOutlineStorage
    cursor GuiSfntSimpleGlyphOutlineScalarRegionCursor
    scalar_value i32
    kind GuiSfntSimpleGlyphOutlineRegionPushErrorKind
    push_error_kind Option StdErrorKind
```

`GuiSfntSimpleGlyphOutlineRegionPush` と `GuiSfntSimpleGlyphOutlineRegionPushError` は storage owner を持つため `Clone` / `Copy` にしない。

`gui_sfnt_simple_glyph_outline_storage_push_region_scalar` は次の順序を守る。

```text
1. capacity、scalar_slot_count、scalar_slots_len、scalar_slots_cap を storage から読む
2. capacity shape を検査する
3. scalar_slot_count_check が Fits であることを検査する
4. storage.scalar_slot_count == expected_scalar_slot_count を検査する
5. scalar_slots_cap == scalar_slot_count を検査する
6. cursor が start <= next_index <= end を満たすか検査する
7. cursor の region/start/end が checked capacity 由来の region boundary と一致するか検査する
8. scalar_slots_len == cursor.next_index を検査する
9. cursor.next_index < cursor.end を検査する
10. F5c の gui_sfnt_simple_glyph_outline_storage_push_scalar_slot を 1 回だけ呼ぶ
```

`scalar_slots_len == cursor.next_index` は `RegionFull` より先に検査する。これにより、empty storage に full cursor を渡すような forged input は `RegionFull` ではなく `StorageCursorMismatch` として扱う。`scalar_slots_cap == scalar_slot_count` も F5c push より先に検査し、fixed-capacity region boundary の外で Vec growth が起きる実装にはしない。

F5d は contour endpoint や x/y coordinate の意味をまだ解釈しない。byte-backed lookup、point decode、path command generation、rasterizer、renderer、platform API、host text API へは進まない。

### SFNT simple glyph contour endpoint population

F5e は F5d の contour endpoint region cursor を使い、simple glyph の contour endpoint slot を owner-preserving に追加する。ここでは byte-backed `glyf` endpoint array をまだ読まない。caller が typed endpoint value を渡し、F5e は capacity、cursor、endpoint sequence の contract を検査する。

```text
GuiSfntSimpleGlyphContourEndpointSlot:
    contour_index i32
    end_point_index i32
```

success payload は storage owner、advanced cursor、次の endpoint validation に使う previous endpoint を返す。

```text
GuiSfntSimpleGlyphContourEndpointPush:
    storage GuiSfntSimpleGlyphOutlineStorage
    cursor GuiSfntSimpleGlyphOutlineScalarRegionCursor
    previous_endpoint i32
```

error payload も storage owner を返す。

```text
GuiSfntSimpleGlyphContourEndpointPushErrorKind:
    StorageCapacityInvalid
    CursorInvalid
    CursorRegionMismatch
    ContourIndexMismatch
    PreviousEndpointMismatch
    EndpointOutOfRange
    EndpointNotIncreasing
    FinalEndpointMismatch
    RegionPushFailed

GuiSfntSimpleGlyphContourEndpointPushError:
    storage GuiSfntSimpleGlyphOutlineStorage
    cursor GuiSfntSimpleGlyphOutlineScalarRegionCursor
    endpoint GuiSfntSimpleGlyphContourEndpointSlot
    previous_endpoint Option i32
    kind GuiSfntSimpleGlyphContourEndpointPushErrorKind
    region_error_kind Option GuiSfntSimpleGlyphOutlineRegionPushErrorKind
    push_error_kind Option StdErrorKind
```

`GuiSfntSimpleGlyphContourEndpointPush` と `GuiSfntSimpleGlyphContourEndpointPushError` は storage owner を持つため `Clone` / `Copy` にしない。

`gui_sfnt_simple_glyph_outline_storage_push_contour_endpoint` は次の順序を守る。

```text
1. storage から capacity を読む
2. capacity shape を検査する
3. scalar_slot_count_check が Fits であることを検査する
4. ここで初めて contour_count と point_count を読む
5. cursor が well-formed であることを検査する
6. cursor region が ContourEndpoint であることを検査する
7. endpoint.contour_index == cursor.next_index を検査する
8. 0 <= endpoint.contour_index < contour_count を検査する
9. 0 <= endpoint.end_point_index < point_count を検査する
10. previous_endpoint が None なら contour_index == 0 を検査する
11. previous_endpoint が Some なら contour_index > 0 を検査する
12. previous endpoint 自体が 0 <= previous < point_count - 1 を満たすか検査する
13. end_point_index > previous を検査する
14. final contour なら end_point_index == point_count - 1 を検査する
15. non-final contour なら end_point_index < point_count - 1 を検査する
16. F5d の gui_sfnt_simple_glyph_outline_storage_push_region_scalar を 1 回だけ呼ぶ
```

capacity validation は `contour_count` / `point_count` の使用や `+ 1` / `- 1` arithmetic より先に行う。cursor well-formed validation は `cursor.next_index` を contour semantic に使うより先に行う。previous endpoint range は `end_point_index > previous` より先に検査する。

F5e は endpoint array の意味だけを扱い、x/y coordinate、flag decode、edge generation、path command generation、rasterizer、renderer、platform API、host text API へは進まない。

### SFNT simple glyph contour endpoint byte reader bridge

F5f は既存の checked `glyf` endpoint array reader と F5e の contour endpoint storage boundary を接続する。ここで初めて byte-backed `endPtsOfContours` を読むが、x/y coordinate、flag decode、edge/path command generation、rasterizer、renderer、platform API、host text API へは進まない。

F5f の中心 contract は、byte lookup と storage mutation を同じ失敗状態に潰さないことである。

```text
GuiSfntSimpleGlyphContourEndpointReadPushErrorKind:
    ReadFailed
    PushFailed
```

success payload は storage owner、advanced cursor、次の endpoint validation に使う previous endpoint を返す。

```text
GuiSfntSimpleGlyphContourEndpointReadPush:
    storage GuiSfntSimpleGlyphOutlineStorage
    cursor GuiSfntSimpleGlyphOutlineScalarRegionCursor
    previous_endpoint i32
```

error payload も storage owner を返す。`ReadFailed` では parse error を保持し、endpoint は `None` である。`PushFailed` では読めた endpoint value と F5e/F5d/F5c の lower error metadata を保持し、parse error は `None` である。

```text
GuiSfntSimpleGlyphContourEndpointReadPushError:
    storage GuiSfntSimpleGlyphOutlineStorage
    cursor GuiSfntSimpleGlyphOutlineScalarRegionCursor
    contour_index i32
    previous_endpoint Option i32
    kind GuiSfntSimpleGlyphContourEndpointReadPushErrorKind
    parse_error Option GuiSfntParseError
    endpoint Option GuiSfntSimpleGlyphContourEndpointSlot
    push_error_kind Option GuiSfntSimpleGlyphContourEndpointPushErrorKind
    region_error_kind Option GuiSfntSimpleGlyphOutlineRegionPushErrorKind
    storage_push_error_kind Option StdErrorKind
```

`GuiSfntSimpleGlyphContourEndpointReadPush` と `GuiSfntSimpleGlyphContourEndpointReadPushError` は storage owner を持つため `Clone` / `Copy` にしない。

`gui_sfnt_glyf_read_push_contour_endpoint` は次の順序を守る。

```text
1. gui_sfnt_glyf_read_contour_endpoint を 1 回だけ呼ぶ
2. read failure なら F5e push を呼ばず ReadFailed を返す
3. read success なら GuiSfntSimpleGlyphContourEndpointSlot を作る
4. gui_sfnt_simple_glyph_outline_storage_push_contour_endpoint を 1 回だけ呼ぶ
5. push success なら storage / cursor / previous_endpoint を返す
6. push failure なら endpoint、F5e error kind、F5d error kind、F5c storage push error kind を読む
7. lower error data を読んだ後で storage owner を回収する
8. PushFailed を返す
```

read failure では storage mutation が起きていないため、元の storage owner をそのまま返す。push failure では F5e が owner recovery を担当するため、F5f は F5e error から回収した storage owner を返す。どちらも silent fallback や no-op 成功にしない。

### SFNT simple glyph point x coordinate population

F5g は F5d の `PointX` region cursor を使い、simple glyph の x coordinate scalar を owner-preserving に追加する。ここでは byte-backed flag stream や x delta decode をまだ読まない。caller が typed x coordinate value を渡し、F5g は capacity、cursor、logical point index の contract を検査する。

`PointX` region は contour endpoint region の後ろにあるため、cursor の `next_index` は scalar storage index であり、そのまま glyph logical point index ではない。

```text
logical_point_index = cursor.next_index - cursor.start
```

この変換は cursor が well-formed であり、cursor/capacity boundary が checked capacity と一致することを確認してからだけ行う。

```text
GuiSfntSimpleGlyphPointXSlot:
    point_index i32
    x i32
```

success payload は storage owner と advanced cursor を返す。

```text
GuiSfntSimpleGlyphPointXPush:
    storage GuiSfntSimpleGlyphOutlineStorage
    cursor GuiSfntSimpleGlyphOutlineScalarRegionCursor
```

error payload も storage owner を返す。

```text
GuiSfntSimpleGlyphPointXPushErrorKind:
    StorageCapacityInvalid
    CursorInvalid
    CursorRegionMismatch
    PointIndexMismatch
    PointIndexOutOfRange
    RegionPushFailed

GuiSfntSimpleGlyphPointXPushError:
    storage GuiSfntSimpleGlyphOutlineStorage
    cursor GuiSfntSimpleGlyphOutlineScalarRegionCursor
    point GuiSfntSimpleGlyphPointXSlot
    kind GuiSfntSimpleGlyphPointXPushErrorKind
    region_error_kind Option GuiSfntSimpleGlyphOutlineRegionPushErrorKind
    push_error_kind Option StdErrorKind
```

`GuiSfntSimpleGlyphPointXPush` と `GuiSfntSimpleGlyphPointXPushError` は storage owner を持つため `Clone` / `Copy` にしない。`GuiSfntSimpleGlyphPointXSlot` と error kind は value-only なので `Clone` / `Copy` でよい。

`gui_sfnt_simple_glyph_outline_storage_push_point_x` は次の順序を守る。

```text
1. storage から capacity を読む
2. capacity shape を検査する
3. scalar_slot_count_check が Fits であることを検査する
4. ここで初めて point_count を読む
5. cursor が well-formed であることを検査する
6. cursor region が PointX であることを検査する
7. cursor boundary が checked capacity と一致することを検査する
8. logical_point_index = cursor.next_index - cursor.start を計算する
9. point.point_index == logical_point_index を検査する
10. 0 <= point.point_index < point_count を検査する
11. F5d の gui_sfnt_simple_glyph_outline_storage_push_region_scalar を 1 回だけ呼ぶ
```

F5g は x coordinate region の storage contract だけを扱い、byte decode、y coordinate、edge generation、path command generation、rasterizer、renderer、platform API、host text API へは進まない。

### SFNT simple glyph point x byte reader bridge

F5h は checked `GuiSfntSimpleGlyphPointStream` から 1 logical point の x coordinate だけを読み、F5g の `PointX` storage helper へ接続する。ここでは y coordinate、endpoint array、contour span、edge/path、rasterizer、renderer、platform API、host text API へ進まない。

F5h は x-only boundary である。したがって forged stream の y range が壊れていても F5h は検査しない。y range validation は PointY / full point phase の責務である。同様に endpoint array failure は contour endpoint phase の責務であり、F5h の error domain へ混ぜない。

success payload は storage owner と advanced PointX cursor を返す。

```text
GuiSfntSimpleGlyphPointXReadPush:
    storage GuiSfntSimpleGlyphOutlineStorage
    cursor GuiSfntSimpleGlyphOutlineScalarRegionCursor
```

error payload も storage owner を返す。

```text
GuiSfntSimpleGlyphPointXReadPushErrorKind:
    ReadFailed
    PushFailed

GuiSfntSimpleGlyphPointXReadPushError:
    storage GuiSfntSimpleGlyphOutlineStorage
    cursor GuiSfntSimpleGlyphOutlineScalarRegionCursor
    point_index i32
    point Option GuiSfntSimpleGlyphPointXSlot
    kind GuiSfntSimpleGlyphPointXReadPushErrorKind
    parse_error Option GuiSfntParseError
    push_error_kind Option GuiSfntSimpleGlyphPointXPushErrorKind
    region_error_kind Option GuiSfntSimpleGlyphOutlineRegionPushErrorKind
    storage_push_error_kind Option StdErrorKind
```

`GuiSfntSimpleGlyphPointXReadPush` と `GuiSfntSimpleGlyphPointXReadPushError` は storage owner を持つため `Clone` / `Copy` にしない。error kind は value-only なので `Clone` / `Copy` でよい。

`gui_sfnt_glyf_read_push_point_x` は次の順序を守る。

```text
1. point_index が stream topology の point_count 内であることを検査する
2. flag stream と x delta stream だけを読み、target point までの累積 x を得る
3. read failure なら storage mutation を呼ばず ReadFailed を返す
4. read success なら GuiSfntSimpleGlyphPointXSlot を作る
5. F5g の gui_sfnt_simple_glyph_outline_storage_push_point_x を 1 回だけ呼ぶ
6. push failure なら point、F5g error kind、F5d error kind、F5c storage push error kind を読む
7. lower error data を読んだ後で storage owner を回収する
8. PushFailed を返す
```

F5h の x-only reader helper は bounded flag reads と `gui_sfnt_glyf_decode_x_delta` だけを使う。`gui_sfnt_glyf_decode_y_delta`、full point decode state、endpoint read、contour span read、path/raster/render/platform/host API は使わない。

### SFNT simple glyph point y coordinate population

F5i は F5d の `PointY` region cursor を使い、simple glyph の y coordinate scalar を owner-preserving に追加する。F5g と同じ storage contract を使うが、対象 region は `PointY` である。ここでは byte-backed flag stream や y delta decode をまだ読まない。

`PointY` region は `ContourEndpoint` と `PointX` region の後ろにある。2 contours / 4 points の場合、scalar region は次の順である。

```text
ContourEndpoint [0, 2)
PointX          [2, 6)
PointY          [6, 10)
```

したがって `PointY` に push する前に、endpoint とすべての `PointX` slot が既に追加済みでなければならない。`PointY` cursor の `next_index` は scalar storage index であり、そのまま glyph logical point index ではない。

```text
logical_point_index = cursor.next_index - cursor.start
```

この変換は cursor が well-formed であり、cursor/capacity boundary が checked capacity と一致することを確認してからだけ行う。

```text
GuiSfntSimpleGlyphPointYSlot:
    point_index i32
    y i32

GuiSfntSimpleGlyphPointYPush:
    storage GuiSfntSimpleGlyphOutlineStorage
    cursor GuiSfntSimpleGlyphOutlineScalarRegionCursor

GuiSfntSimpleGlyphPointYPushErrorKind:
    StorageCapacityInvalid
    CursorInvalid
    CursorRegionMismatch
    PointIndexMismatch
    PointIndexOutOfRange
    RegionPushFailed

GuiSfntSimpleGlyphPointYPushError:
    storage GuiSfntSimpleGlyphOutlineStorage
    cursor GuiSfntSimpleGlyphOutlineScalarRegionCursor
    point GuiSfntSimpleGlyphPointYSlot
    kind GuiSfntSimpleGlyphPointYPushErrorKind
    region_error_kind Option GuiSfntSimpleGlyphOutlineRegionPushErrorKind
    push_error_kind Option StdErrorKind
```

`GuiSfntSimpleGlyphPointYPush` と `GuiSfntSimpleGlyphPointYPushError` は storage owner を持つため `Clone` / `Copy` にしない。`GuiSfntSimpleGlyphPointYSlot` と error kind は value-only なので `Clone` / `Copy` でよい。

`gui_sfnt_simple_glyph_outline_storage_push_point_y` は F5g と同じ順序を守る。ただし cursor region は `PointY` でなければならず、最後に F5d の `gui_sfnt_simple_glyph_outline_storage_push_region_scalar` を 1 回だけ呼び、y scalar を追加する。

F5i は y coordinate region の storage contract だけを扱い、byte decode、x coordinate、edge generation、path command generation、rasterizer、renderer、platform API、host text API へは進まない。

### SFNT simple glyph point y byte reader bridge

F5j は checked `GuiSfntSimpleGlyphPointStream` から 1 logical point の y coordinate だけを読み、F5i の `PointY` storage helper へ接続する。ここでは x coordinate、endpoint array、contour span、edge/path、rasterizer、renderer、platform API、host text API へ進まない。

F5j は y-only boundary である。したがって forged stream の x range が壊れていても F5j は検査しない。x range validation は PointX / full point phase の責務である。同様に endpoint array failure は contour endpoint phase の責務であり、F5j の error domain へ混ぜない。

success payload は storage owner と advanced PointY cursor を返す。

```text
GuiSfntSimpleGlyphPointYReadPush:
    storage GuiSfntSimpleGlyphOutlineStorage
    cursor GuiSfntSimpleGlyphOutlineScalarRegionCursor
```

error payload も storage owner を返す。

```text
GuiSfntSimpleGlyphPointYReadPushErrorKind:
    ReadFailed
    PushFailed

GuiSfntSimpleGlyphPointYReadPushError:
    storage GuiSfntSimpleGlyphOutlineStorage
    cursor GuiSfntSimpleGlyphOutlineScalarRegionCursor
    point_index i32
    point Option GuiSfntSimpleGlyphPointYSlot
    kind GuiSfntSimpleGlyphPointYReadPushErrorKind
    parse_error Option GuiSfntParseError
    push_error_kind Option GuiSfntSimpleGlyphPointYPushErrorKind
    region_error_kind Option GuiSfntSimpleGlyphOutlineRegionPushErrorKind
    storage_push_error_kind Option StdErrorKind
```

`GuiSfntSimpleGlyphPointYReadPush` と `GuiSfntSimpleGlyphPointYReadPushError` は storage owner を持つため `Clone` / `Copy` にしない。error kind は value-only なので `Clone` / `Copy` でよい。

`gui_sfnt_glyf_read_push_point_y` は次の順序を守る。

```text
1. point_index が stream topology の point_count 内であることを検査する
2. flag stream と y delta stream だけを読み、target point までの累積 y を得る
3. read failure なら storage mutation を呼ばず ReadFailed を返す
4. read success なら GuiSfntSimpleGlyphPointYSlot を作る
5. F5i の gui_sfnt_simple_glyph_outline_storage_push_point_y を 1 回だけ呼ぶ
6. push failure なら point、F5i error kind、F5d error kind、F5c storage push error kind を読む
7. lower error data を読んだ後で storage owner を回収する
8. PushFailed を返す
```

F5j の y-only reader helper は bounded flag reads と `gui_sfnt_glyf_decode_y_delta` だけを使う。`gui_sfnt_glyf_decode_x_delta`、full point decode state、endpoint read、contour span read、path/raster/render/platform/host API は使わない。

### SFNT simple glyph outline point coordinate read

F5k は F5 storage に既に追加済みの `PointX` / `PointY` scalar slot から、1 logical point の coordinate pair だけを読み出す read-only boundary である。ここでは byte stream decode、flag decode、endpoint array、contour span、on-curve 判定、end-of-contour 判定、edge/path、rasterizer、renderer、platform API、host text API へ進まない。

F5k は `GuiSfntSimpleGlyphPoint` を返さない。`GuiSfntSimpleGlyphPoint` は `on_curve` と `end_of_contour` を含む full point value であり、F5 storage にはその情報がまだ保持されていないためである。F5k は次の value-only 型を返す。

```text
GuiSfntSimpleGlyphOutlinePointCoordinate:
    glyph GuiGlyphId
    point_index i32
    x i32
    y i32
```

read failure は typed enum と value-only context で返す。

```text
GuiSfntSimpleGlyphOutlinePointCoordinateReadErrorKind:
    StorageCapacityInvalid
    ScalarSlotCountMismatch
    ScalarStorageCapacityMismatch
    PointIndexOutOfRange
    CoordinateNotReady
    ScalarSlotMissing

GuiSfntSimpleGlyphOutlinePointCoordinateReadError:
    kind GuiSfntSimpleGlyphOutlinePointCoordinateReadErrorKind
    capacity GuiSfntSimpleGlyphOutlineStorageCapacity
    point_index i32
    scalar_slot_count i32
    scalar_slots_len i32
    scalar_slots_cap i32
```

slot order は F5d/F5i と同じ固定 layout を使う。

```text
ContourEndpoint [0, contour_count)
PointX          [contour_count, contour_count + point_count)
PointY          [contour_count + point_count, contour_count + point_count + point_count)
```

`gui_sfnt_simple_glyph_outline_storage_read_point_coordinate` は次の順序を守る。

```text
1. storage capacity shape を検査する
2. expected scalar slot count を計算する
3. storage.scalar_slot_count == expected を検査する
4. scalar_slots_cap == storage.scalar_slot_count を検査する
5. point_index が 0 <= point_index < point_count であることを検査する
6. y slot index が scalar_slots_len 内にあることを検査する
7. private scalar slot getter で x slot と y slot を読む
8. Some x / Some y なら coordinate value を返す
9. readiness 検査後に None が返った場合は ScalarSlotMissing を返す
```

F5k の raw scalar slot getter は private helper であり、unchecked public accessor として公開しない。`vec::get` を使う場所はこの private helper に閉じ込める。`CoordinateNotReady` は storage がまだ required y slot まで埋まっていない状態を表し、fallback 値や zero coordinate を返してはいけない。

### SFNT simple glyph outline point endpoint marker read

F5l は F5 storage に追加済みの `ContourEndpoint` scalar region から、1 logical point が属する contour と、その point が contour end であるかだけを読む read-only boundary である。ここでは flag byte、x/y coordinate、full point、edge/path、rasterizer、renderer、platform API、host text API へ進まない。

F5l は endpoint marker value を返す。

```text
GuiSfntSimpleGlyphOutlinePointEndpointMarker:
    glyph GuiGlyphId
    point_index i32
    contour_index i32
    end_of_contour bool
```

read failure は typed enum と value-only context で返す。

```text
GuiSfntSimpleGlyphOutlinePointEndpointMarkerReadErrorKind:
    StorageCapacityInvalid
    ScalarSlotCountMismatch
    ScalarStorageCapacityMismatch
    PointIndexOutOfRange
    EndpointNotReady
    EndpointSlotMissing
    EndpointTopologyInvalid

GuiSfntSimpleGlyphOutlinePointEndpointMarkerReadError:
    kind GuiSfntSimpleGlyphOutlinePointEndpointMarkerReadErrorKind
    capacity GuiSfntSimpleGlyphOutlineStorageCapacity
    point_index i32
    scalar_slot_count i32
    scalar_slots_len i32
    scalar_slots_cap i32
```

`gui_sfnt_simple_glyph_outline_storage_read_point_endpoint_marker` は次の順序を守る。

```text
1. storage capacity shape を検査する
2. expected scalar slot count を計算する
3. storage.scalar_slot_count == expected を検査する
4. scalar_slots_cap == storage.scalar_slot_count を検査する
5. point_index が 0 <= point_index < point_count であることを検査する
6. scalar_slots_len >= contour_count であることを検査する
7. private scalar slot getter で全 endpoint slot を final contour まで読む
8. 各 endpoint が 0 <= endpoint < point_count かつ strictly increasing であることを検査する
9. point_index <= endpoint になる最初の contour を marker candidate として記録する
10. final endpoint が point_count - 1 であることを検査する
11. endpoint topology 全体が valid で、candidate がある場合だけ marker を返す
```

F5l は最初に `point_index <= endpoint` となった contour を見つけても即時成功しない。全 endpoint slot を最後まで検査し、final endpoint が `point_count - 1` であることを確認してから成功する。これにより forged storage の `[1, 2]` のような endpoint array が point 0 に対して partial success を返すことを防ぐ。

### SFNT simple glyph point flag marker read

F5m は checked `GuiSfntSimpleGlyphPointStream` の flag range だけから、1 logical point の raw flag と on-curve marker を読む read-only boundary である。F5 storage scalar layout には `PointFlag` region を追加しない。既存の `ContourEndpoint`、`PointX`、`PointY`、`Edge`、`PathCommandTag` の境界をこの phase で動かすと、F5b から F5l の slot contract を崩すためである。

F5m は flag marker value を返す。

```text
GuiSfntSimpleGlyphPointFlagMarker:
    glyph GuiGlyphId
    point_index i32
    raw_flag i32
    on_curve bool
```

`gui_sfnt_glyf_read_point_flag_from_stream` は `Result GuiSfntSimpleGlyphPointFlagMarker GuiSfntParseError` を返す。これは byte-backed stream read であり、storage owner recovery boundary ではないため、既存の `GuiSfntParseError` を使う。

```text
point_index out of range  -> MissingGlyphOutline
flag stream corruption    -> MalformedGlyfRecord
```

F5m は次の順序を守る。

```text
1. stream topology から point_count と glyph を読む
2. point_index が 0 <= point_index < point_count であることを検査する
3. flag_cursor = stream.flag_data_offset、logical_index = 0 から scan を始める
4. flag byte を stream.flag_data range 内で読む
5. repeat bit 8 がある場合は repeat count byte を stream.flag_data range 内で読む
6. run_count = repeat_count + 1、repeat bit がない場合は run_count = 1 とする
7. logical_index + run_count <= point_count を検査する
8. run 全体が valid である場合だけ、point_index が run 内かを判定する
9. target が run 内なら raw_flag と flag bit 0 の on_curve marker を返す
10. target が run 外なら logical_index と flag_cursor を進めて scan を続ける
```

repeat run overrun は success より前に拒否する。たとえば point_count 2 の stream で repeat flag が `repeat_count = 4` を持つ場合、point 0 は run 内に見えても `MalformedGlyfRecord` を返す。forged flag stream を partial success にしてはいけない。

F5m は次を呼ばない。

```text
x/y coordinate decode
full point decode state
endpoint readers
coordinate storage readers
edge / path helpers
render / raster / platform / host APIs
```

### SFNT simple glyph outline point read

F5n は F5k の coordinate、F5l の endpoint marker、F5m の flag marker を合成し、既存の `GuiSfntSimpleGlyphPoint` を read-only に作る boundary である。ここでは edge/path storage、outline stream、rasterizer、renderer、platform API、host text API へ進まない。

F5n は storage と stream を混ぜて読むため、component read より前に shared precondition を検査する。

```text
1. storage capacity と stream topology を読む
2. storage capacity shape を検査する
3. storage glyph と stream glyph が一致することを検査する
4. storage contour_count と stream contour_count が一致することを検査する
5. storage point_count と stream point_count が一致することを検査する
6. point_index が shared point_count の範囲内であることを検査する
7. F5k coordinate read を 1 回だけ呼ぶ
8. F5l endpoint marker read を 1 回だけ呼ぶ
9. F5m flag marker read を 1 回だけ呼ぶ
10. component glyph / point_index が shared request と一致することを fail-closed に検査する
11. GuiSfntSimpleGlyphPoint を作る
```

shared precondition の失敗は component error に潰さない。たとえば `point_index == point_count` は `CoordinateReadFailed` ではなく、F5n の `PointIndexOutOfRange` として返す。

```text
GuiSfntSimpleGlyphOutlinePointReadErrorKind:
    StorageCapacityInvalid
    StorageStreamGlyphMismatch
    StorageStreamContourCountMismatch
    StorageStreamPointCountMismatch
    PointIndexOutOfRange
    CoordinateReadFailed
    EndpointMarkerReadFailed
    FlagReadFailed
    ComponentGlyphMismatch
    ComponentPointIndexMismatch
```

```text
GuiSfntSimpleGlyphOutlinePointReadError:
    kind GuiSfntSimpleGlyphOutlinePointReadErrorKind
    point_index i32
    capacity GuiSfntSimpleGlyphOutlineStorageCapacity
    topology GuiSfntSimpleGlyphTopology
    coordinate_error Option GuiSfntSimpleGlyphOutlinePointCoordinateReadError
    endpoint_error Option GuiSfntSimpleGlyphOutlinePointEndpointMarkerReadError
    flag_error Option GuiSfntParseError
```

F5n の成功値は次の既存型である。

```text
GuiSfntSimpleGlyphPoint:
    glyph GuiGlyphId
    point_index i32
    x i32
    y i32
    on_curve bool
    end_of_contour bool
```

F5n は次を直接呼ばない。

```text
vec::
raw scalar slot getter
x/y coordinate byte decode
endpoint scalar scan loop
flag scan loop
edge / path helpers
render / raster / platform / host APIs
```

### SFNT simple glyph outline point read step

F5o は F5n の full point read boundary を、allocation なしの cursor step として反復できるようにする段階である。ここでは `Vec GuiSfntSimpleGlyphPoint` を作らず、edge/path storage、outline stream、rasterizer、renderer、platform API、host text API へ進まない。

cursor は次に読む logical point index だけを持つ。

```text
GuiSfntSimpleGlyphOutlinePointReadCursor:
    next_point_index i32
```

step は point を返す場合と、正常終端を返す場合を enum status で分ける。

```text
GuiSfntSimpleGlyphOutlinePointReadStepStatus:
    Point
    End

GuiSfntSimpleGlyphOutlinePointReadStep:
    status GuiSfntSimpleGlyphOutlinePointReadStepStatus
    cursor GuiSfntSimpleGlyphOutlinePointReadCursor
    next_cursor GuiSfntSimpleGlyphOutlinePointReadCursor
    point Option GuiSfntSimpleGlyphPoint
```

`status = Point` のとき `point` は `Some` である。`status = End` のとき `point` は `None` であり、`cursor` と `next_cursor` はどちらも `point_count` を指す。終端は失敗ではない。ただし、終端成功を返す前に storage / stream の shared precondition は必ず検査する。これにより、forged storage / stream mismatch を `End` として隠さない。

```text
GuiSfntSimpleGlyphOutlinePointReadStepErrorKind:
    StorageCapacityInvalid
    StorageStreamGlyphMismatch
    StorageStreamContourCountMismatch
    StorageStreamPointCountMismatch
    CursorOutOfRange
    PointReadFailed

GuiSfntSimpleGlyphOutlinePointReadStepError:
    kind GuiSfntSimpleGlyphOutlinePointReadStepErrorKind
    cursor GuiSfntSimpleGlyphOutlinePointReadCursor
    capacity GuiSfntSimpleGlyphOutlineStorageCapacity
    topology GuiSfntSimpleGlyphTopology
    point_error Option GuiSfntSimpleGlyphOutlinePointReadError
```

`gui_sfnt_simple_glyph_outline_storage_read_point_step` は次の順序を守る。

```text
1. storage capacity と stream topology を読む
2. storage capacity shape を検査する
3. storage glyph と stream glyph が一致することを検査する
4. storage contour_count と stream contour_count が一致することを検査する
5. storage point_count と stream point_count が一致することを検査する
6. cursor.next_point_index を読む
7. next_point_index < 0 または next_point_index > point_count なら CursorOutOfRange
8. next_point_index == point_count なら End step を返す
9. next_point_index < point_count なら F5n を 1 回だけ呼ぶ
10. F5n の失敗は PointReadFailed として保持する
11. F5n の成功値を Some に入れ、next_cursor = next_point_index + 1 の Point step を返す
```

F5o は F5n だけに依存し、F5k / F5l / F5m やその下位 loop を直接呼ばない。

```text
gui_sfnt_simple_glyph_outline_storage_read_point_coordinate
gui_sfnt_simple_glyph_outline_storage_read_point_endpoint_marker
gui_sfnt_glyf_read_point_flag_from_stream
gui_sfnt_simple_glyph_outline_storage_read_point_endpoint_marker_loop
gui_sfnt_glyf_read_point_flag_from_stream_loop
gui_sfnt_glyf_read_point_flag_run
vec::
edge / path helpers
render / raster / platform / host APIs
```

### SFNT simple glyph outline point read drain budget

F5p は F5o の point step を、明示的な step budget 内で正常終端まで進める no-allocation drain boundary である。これは full point `Vec` や path/raster/render の実装ではない。後続の point collection、edge/path tag population、outline stream、raster mask、render2d command emission が再利用できる traversal contract を先に固定する。

drain summary は、drain が停止した cursor、今回の drain call で読んだ point 数、最後に読んだ point を保持する。

```text
GuiSfntSimpleGlyphOutlinePointReadDrainSummary:
    cursor GuiSfntSimpleGlyphOutlinePointReadCursor
    points_read i32
    last_point Option GuiSfntSimpleGlyphPoint
```

drain の成功値は、正常終端と budget exhaustion を enum で分ける。

```text
GuiSfntSimpleGlyphOutlinePointReadDrain:
    End GuiSfntSimpleGlyphOutlinePointReadDrainSummary
    StepBudgetExhausted GuiSfntSimpleGlyphOutlinePointReadDrainSummary
```

`StepBudgetExhausted` は失敗ではない。ただし silent success でもない。呼び出し側が次の work slice を要求できる typed terminal である。

F5p は F5o の error をそのまま public error にせず、drain 固有 error に包む。これは F5o の通常失敗と、F5p が検出した F5o 成功値の invariant violation を分けるためである。

```text
GuiSfntSimpleGlyphOutlinePointReadDrainErrorKind:
    StorageCapacityInvalid
    StorageStreamGlyphMismatch
    StorageStreamContourCountMismatch
    StorageStreamPointCountMismatch
    CursorOutOfRange
    StepReadFailed
    StepInvariantInvalid

GuiSfntSimpleGlyphOutlinePointReadDrainError:
    kind GuiSfntSimpleGlyphOutlinePointReadDrainErrorKind
    cursor GuiSfntSimpleGlyphOutlinePointReadCursor
    capacity GuiSfntSimpleGlyphOutlineStorageCapacity
    topology GuiSfntSimpleGlyphTopology
    step_error Option GuiSfntSimpleGlyphOutlinePointReadStepError
    step Option GuiSfntSimpleGlyphOutlinePointReadStep
```

`gui_sfnt_simple_glyph_outline_storage_read_point_drain_budget` は次の順序を守る。

```text
1. storage capacity と stream topology を読む
2. storage capacity shape を検査する
3. storage glyph と stream glyph が一致することを検査する
4. storage contour_count と stream contour_count が一致することを検査する
5. storage point_count と stream point_count が一致することを検査する
6. cursor.next_point_index を読む
7. next_point_index < 0 または next_point_index > point_count なら CursorOutOfRange
8. next_point_index == point_count なら End summary を返す
9. non-terminal かつ remaining_steps <= 0 なら StepBudgetExhausted summary を返す
10. non-terminal かつ remaining_steps > 0 の場合だけ F5o point step を 1 回呼ぶ
11. F5o Err は StepReadFailed として保持する
12. F5o Ok Point かつ point Some で、next cursor が現在 cursor から 1 点分だけ前進している場合だけ points_read を 1 増やして iteration を続ける
13. F5o Ok Point かつ point None、next cursor が `current + 1` ではない Point、または F5o Ok End は StepInvariantInvalid として返す
```

つまり、terminal check は budget check より前、budget check は F5o call より前である。budget が尽きている non-terminal cursor では point read work を進めない。一方で、terminal cursor は budget 0 でも `End` として返す。

F5p は次を直接呼ばない。

```text
gui_sfnt_simple_glyph_outline_storage_read_point
gui_sfnt_simple_glyph_outline_storage_read_point_coordinate
gui_sfnt_simple_glyph_outline_storage_read_point_endpoint_marker
gui_sfnt_glyf_read_point_flag_from_stream
gui_sfnt_simple_glyph_outline_storage_read_point_endpoint_marker_loop
gui_sfnt_glyf_read_point_flag_from_stream_loop
gui_sfnt_glyf_read_point_flag_run
vec::
edge / path helpers
render / raster / platform / host APIs
```

### SFNT simple glyph outline point stream item classification

F5q は F5p で読める full point を、後続 outline stream / contour / path phase が直接読むための no-allocation item boundary である。これは point collection、path command、raster mask、render command ではない。

point item kind は、on-curve/off-curve と contour endpoint を enum として表す。

```text
GuiSfntSimpleGlyphOutlinePointStreamItemKind:
    OnCurve
    OffCurve
    EndOnCurve
    EndOffCurve

GuiSfntSimpleGlyphOutlinePointStreamItem:
    point GuiSfntSimpleGlyphPoint
    kind GuiSfntSimpleGlyphOutlinePointStreamItemKind
```

`EndOnCurve` と `EndOffCurve` は contour 終端を typed value として運ぶための variant である。endpoint を後段が `bool` field から毎回推測する設計にしない。

classification helper は `GuiSfntSimpleGlyphPoint` だけを読む。

```text
gui_sfnt_simple_glyph_outline_point_stream_item_kind_from_point:
    GuiSfntSimpleGlyphPoint
    -> GuiSfntSimpleGlyphOutlinePointStreamItemKind

gui_sfnt_simple_glyph_outline_point_stream_item:
    GuiSfntSimpleGlyphPoint
    -> GuiSfntSimpleGlyphOutlinePointStreamItem
```

`gui_sfnt_simple_glyph_outline_point_stream_item` は外部から kind を受け取らない。kind は point payload から exactly once 導く。

classification order は固定する。

```text
1. on_curve を読む
2. end_of_contour を読む
3. end_of_contour が true なら EndOnCurve / EndOffCurve を返す
4. end_of_contour が false なら OnCurve / OffCurve を返す
```

F5q は次を直接呼ばない。

```text
ByteBuf
GuiSfntSimpleGlyphPointStream
GuiSfntSimpleGlyphOutlineStorage
gui_sfnt_simple_glyph_outline_storage_read_point_drain_budget
gui_sfnt_simple_glyph_outline_storage_read_point_step
gui_sfnt_simple_glyph_outline_storage_read_point
gui_sfnt_glyf_
gui_sfnt_lookup_
vec::
edge / path helpers
render / raster / platform / host APIs
```

### SFNT simple glyph outline point stream item step

F5r は F5o の `GuiSfntSimpleGlyphOutlinePointReadStep` を、F5q の `GuiSfntSimpleGlyphOutlinePointStreamItem` を持つ step に変換する pure boundary である。これは byte-backed reader ではなく、full point `Vec`、sink mutation、path command、raster mask、render command でもない。

F5r の成功 status は、item を 1 つ読めた状態と終端を分ける。

```text
GuiSfntSimpleGlyphOutlinePointStreamItemStepStatus:
    Item
    End

GuiSfntSimpleGlyphOutlinePointStreamItemStep:
    status GuiSfntSimpleGlyphOutlinePointStreamItemStepStatus
    cursor GuiSfntSimpleGlyphOutlinePointReadCursor
    next_cursor GuiSfntSimpleGlyphOutlinePointReadCursor
    item Option GuiSfntSimpleGlyphOutlinePointStreamItem
```

`status = Item` の場合、`item` は `Some` であり、`next_cursor.next_point_index == cursor.next_point_index + 1` である。`status = End` の場合、`item` は `None` であり、`next_cursor.next_point_index == cursor.next_point_index` である。

F5r の error は invariant failure だけを表す。

```text
GuiSfntSimpleGlyphOutlinePointStreamItemStepErrorKind:
    PointStepInvariantInvalid

GuiSfntSimpleGlyphOutlinePointStreamItemStepError:
    kind GuiSfntSimpleGlyphOutlinePointStreamItemStepErrorKind
    step GuiSfntSimpleGlyphOutlinePointReadStep
```

変換 helper は次である。

```text
gui_sfnt_simple_glyph_outline_point_stream_item_step_from_point_step:
    GuiSfntSimpleGlyphOutlinePointReadStep
    -> Result GuiSfntSimpleGlyphOutlinePointStreamItemStep GuiSfntSimpleGlyphOutlinePointStreamItemStepError
```

変換順序は固定する。

```text
1. F5o step の status、cursor、next_cursor、point を読む
2. status = Point かつ point = Some point の場合、next cursor が cursor + 1 であることを検査する
3. 検査に通った Point だけで F5q constructor を exactly once 呼び、Item step を返す
4. status = End かつ point = None の場合、next cursor が cursor と同じであることを検査する
5. 検査に通った End だけを End step として返す
6. それ以外は PointStepInvariantInvalid を返す
```

F5r は F5q の `gui_sfnt_simple_glyph_outline_point_stream_item` constructor だけを呼ぶ。`gui_sfnt_simple_glyph_outline_point_stream_item_kind_from_point` を直接呼んではならない。kind の導出は F5q constructor の契約であり、F5r が再実装しない。

F5r は次を直接呼ばない。

```text
ByteBuf
GuiSfntSimpleGlyphPointStream
GuiSfntSimpleGlyphOutlineStorage
gui_sfnt_simple_glyph_outline_storage_read_point_drain_budget
gui_sfnt_simple_glyph_outline_storage_read_point_step
gui_sfnt_simple_glyph_outline_storage_read_point
gui_sfnt_glyf_
gui_sfnt_lookup_
vec::
edge / path helpers
render / raster / platform / host APIs
```

### SFNT simple glyph outline point stream item drain

F5s は F5o の point step と F5r の item step conversion を、明示的な step budget 内で進める classified item drain boundary である。これは full point `Vec`、item list、path command、raster mask、render command ではない。後続の contour/path/sink phase が同じ cursor contract を再利用できるように、classified item の streaming traversal だけを固定する。

drain summary は、drain が停止した cursor、今回の drain call で読んだ item 数、最後に読んだ classified item を保持する。

```text
GuiSfntSimpleGlyphOutlinePointStreamItemDrainSummary:
    cursor GuiSfntSimpleGlyphOutlinePointReadCursor
    items_read i32
    last_item Option GuiSfntSimpleGlyphOutlinePointStreamItem
```

drain の成功値は、正常終端と budget exhaustion を enum で分ける。

```text
GuiSfntSimpleGlyphOutlinePointStreamItemDrain:
    End GuiSfntSimpleGlyphOutlinePointStreamItemDrainSummary
    StepBudgetExhausted GuiSfntSimpleGlyphOutlinePointStreamItemDrainSummary
```

`StepBudgetExhausted` は失敗ではない。non-terminal cursor で `remaining_steps <= 0` だったため、F5o/F5r を呼ばずに停止した typed terminal である。terminal cursor は budget 0 でも `End` になる。

F5s の error は、共有 cursor 検証、F5o read failure、F5r conversion failure、F5s 自身の defensive invariant failure を分ける。

```text
GuiSfntSimpleGlyphOutlinePointStreamItemDrainErrorKind:
    StorageCapacityInvalid
    StorageStreamGlyphMismatch
    StorageStreamContourCountMismatch
    StorageStreamPointCountMismatch
    CursorOutOfRange
    PointStepReadFailed
    ItemStepConvertFailed
    ItemStepInvariantInvalid

GuiSfntSimpleGlyphOutlinePointStreamItemDrainError:
    kind GuiSfntSimpleGlyphOutlinePointStreamItemDrainErrorKind
    cursor GuiSfntSimpleGlyphOutlinePointReadCursor
    capacity GuiSfntSimpleGlyphOutlineStorageCapacity
    topology GuiSfntSimpleGlyphTopology
    point_step_error Option GuiSfntSimpleGlyphOutlinePointReadStepError
    item_step_error Option GuiSfntSimpleGlyphOutlinePointStreamItemStepError
    point_step Option GuiSfntSimpleGlyphOutlinePointReadStep
    item_step Option GuiSfntSimpleGlyphOutlinePointStreamItemStep
```

`ItemStepConvertFailed` は F5r が F5o step shape を不正として拒否した場合である。`ItemStepInvariantInvalid` は F5r の成功値を F5s が再検査した時の defensive failure であり、future internal change や forged constructor value に対する fail-closed branch として保持する。

`gui_sfnt_simple_glyph_outline_storage_read_point_stream_item_drain_budget` は次の順序を守る。

```text
1. shared cursor validation helper で storage capacity と stream topology と cursor を検査する
2. next_point_index == point_count なら End summary を返す
3. non-terminal かつ remaining_steps <= 0 なら StepBudgetExhausted summary を返す
4. non-terminal かつ remaining_steps > 0 の場合だけ F5o point step を 1 回呼ぶ
5. F5o Err は PointStepReadFailed として保持する
6. F5o Ok step は F5r item step conversion に 1 回だけ渡す
7. F5r Err は ItemStepConvertFailed として保持する
8. F5r Ok Item かつ item Some で、input cursor と next cursor が期待値に一致する場合だけ items_read を 1 増やして iteration を続ける
9. F5r Ok Item かつ item None、cursor 不一致、next cursor 不一致、または non-terminal で F5r Ok End は ItemStepInvariantInvalid として返す
```

つまり、terminal check は budget check より前、budget check は F5o call より前である。F5s は F5p public drain を呼ばない。F5p/F5s は shared cursor validation helper を共有するが、それぞれ自分の error kind へ変換する。

F5s は次を直接呼ばない。

```text
gui_sfnt_simple_glyph_outline_storage_read_point_drain_budget
gui_sfnt_simple_glyph_outline_storage_read_point
gui_sfnt_simple_glyph_outline_storage_read_point_coordinate
gui_sfnt_simple_glyph_outline_storage_read_point_endpoint_marker
gui_sfnt_glyf_read_point_flag_from_stream
gui_sfnt_simple_glyph_outline_storage_read_point_endpoint_marker_loop
gui_sfnt_glyf_read_point_flag_from_stream_loop
gui_sfnt_glyf_read_point_flag_run
gui_sfnt_simple_glyph_outline_point_stream_item_kind_from_point
vec::
edge / path helpers
render / raster / platform / host APIs
```

### SFNT simple glyph outline point stream item collection

F5t は F5s の classified item stream を後続 phase が owner として保持できるようにする allocator-backed collection boundary である。これは F5s drain-to-collection loop ではない。F5t は empty collection allocation、single item push、single item read だけを固定し、stream traversal、path command、raster mask、render command、platform API には進まない。

F5t は F5b の `GuiSfntSimpleGlyphOutlineStorageLimit` を使わない。scalar slot storage の contour / edge / path command limit と、classified item collection の item limit は意味が違うためである。F5t は専用 limit を持つ。

```text
GuiSfntSimpleGlyphOutlinePointStreamItemCollectionLimit:
    max_items i32
```

allocation は次の順序を守る。

```text
1. capacity shape を検査する
2. max_items > 0 を検査する
3. capacity.point_count <= max_items を検査する
4. vec::with_capacity point_count で item storage を確保する
```

allocation error は string ではなく enum と typed payload で返す。

```text
GuiSfntSimpleGlyphOutlinePointStreamItemCollectionAllocErrorKind:
    InvalidCapacity
    InvalidLimit
    CapacityRejected
    ItemStorageAllocFailed
```

collection owner は次を保持する。owner なので `Clone` / `Copy` は実装しない。

```text
GuiSfntSimpleGlyphOutlinePointStreamItemCollection:
    capacity GuiSfntSimpleGlyphOutlineStorageCapacity
    items Vec GuiSfntSimpleGlyphOutlinePointStreamItem
    item_count i32
```

`gui_sfnt_simple_glyph_outline_point_stream_item_collection_free` は collection owner を消費し、内部 `items` に対して `vec::free` を 1 回だけ呼ぶ。free は stream traversal、path/raster/render、platform API を呼ばない。

push は次の順序を守る。

```text
1. capacity shape を検査する
2. items.len == item_count を検査する
3. items.cap == capacity.point_count を検査する
4. item_count < capacity.point_count を検査する
5. item.point.glyph == capacity.glyph を検査する
6. item.point.point_index == item_count を検査する
7. item.kind == kind_from_point item.point を検査する
8. vec::push を 1 回だけ呼ぶ
```

`ItemKindMismatch` は public constructor で forged item を作れることへの fail-closed branch である。item payload の kind を信頼せず、F5q の `kind_from_point` を authority とする。

```text
GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPushErrorKind:
    InvalidCapacity
    CollectionLengthMismatch
    CollectionCapacityMismatch
    CollectionFull
    ItemGlyphMismatch
    ItemIndexMismatch
    ItemKindMismatch
    ItemStoragePushFailed
```

push error は collection owner、rejected item、error kind、lower `StdErrorKind` option を保持する。validation failure では lower error は `None`、`vec::push` failure では `Some StdErrorKind` である。`error_kind` は `into_owner` で owner を回収する前に読む。

```text
GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPushError:
    collection GuiSfntSimpleGlyphOutlinePointStreamItemCollection
    item GuiSfntSimpleGlyphOutlinePointStreamItem
    kind GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPushErrorKind
    storage_error Option StdErrorKind
```

read は `Option` を public surface にしない。`Option::None` だけでは forged collection invariant、範囲外、missing slot が区別できないためである。

```text
GuiSfntSimpleGlyphOutlinePointStreamItemCollectionReadErrorKind:
    InvalidCapacity
    CollectionLengthMismatch
    CollectionCapacityMismatch
    ItemIndexOutOfRange
    ItemStorageMissing
```

`gui_sfnt_simple_glyph_outline_point_stream_item_collection_read_item` は `Result GuiSfntSimpleGlyphOutlinePointStreamItem GuiSfntSimpleGlyphOutlinePointStreamItemCollectionReadError` を返す。

F5t は次を直接呼ばない。

```text
gui_sfnt_simple_glyph_outline_storage_read_point_stream_item_drain_budget
gui_sfnt_simple_glyph_outline_point_stream_item_step_from_point_step
gui_sfnt_simple_glyph_outline_storage_read_point_step
gui_sfnt_simple_glyph_outline_storage_read_point_drain_budget
lower byte / point readers
edge / path helpers
render / raster / platform / host APIs
```

### SFNT simple glyph outline point stream item collection drain

F5u は F5s の classified item stream を F5t の collection owner へ commit する境界である。これは path command、raster mask、render command、platform API ではない。F5s は `last_item` だけを summary に持ち、読んだ item 列そのものは返さないため、F5u は F5s に caller の `remaining_steps` を直接渡さない。

F5u が F5s へ渡す step budget は 0 または 1 だけである。

```text
remaining_steps <= 0
    F5s budget 0

remaining_steps > 0
    F5s budget 1
```

budget 0 は terminal / non-terminal の分類だけを F5s に委譲するために使う。terminal cursor なら `End`、non-terminal なら `StepBudgetExhausted` になる。budget 1 は最大 1 item だけを読み、読めた item を F5t push へ渡すために使う。

F5u の success summary は collection owner を含む。owner なので `Clone` / `Copy` は実装しない。

```text
GuiSfntSimpleGlyphOutlinePointStreamItemCollectionDrainSummary:
    collection GuiSfntSimpleGlyphOutlinePointStreamItemCollection
    cursor GuiSfntSimpleGlyphOutlinePointReadCursor
    items_read i32
    last_item Option GuiSfntSimpleGlyphOutlinePointStreamItem

GuiSfntSimpleGlyphOutlinePointStreamItemCollectionDrain:
    End GuiSfntSimpleGlyphOutlinePointStreamItemCollectionDrainSummary
    StepBudgetExhausted GuiSfntSimpleGlyphOutlinePointStreamItemCollectionDrainSummary
```

`items_read` は F5u 呼び出し内で collection へ commit できた item 数である。F5s の 1 step summary count ではない。push failure が起きた場合、読み取れたが commit できなかった item は `rejected_item` と `item_drain_result` に保持し、F5u の `cursor` と `items_read` は commit 済み位置のままにする。

F5u の error は F5s failure、F5s success invariant failure、F5t push failure を分ける。

```text
GuiSfntSimpleGlyphOutlinePointStreamItemCollectionDrainErrorKind:
    CollectionCursorMismatch
    ItemDrainFailed
    ItemDrainInvariantInvalid
    CollectionPushFailed

GuiSfntSimpleGlyphOutlinePointStreamItemCollectionDrainError:
    collection GuiSfntSimpleGlyphOutlinePointStreamItemCollection
    cursor GuiSfntSimpleGlyphOutlinePointReadCursor
    items_read i32
    last_item Option GuiSfntSimpleGlyphOutlinePointStreamItem
    kind GuiSfntSimpleGlyphOutlinePointStreamItemCollectionDrainErrorKind
    item_drain_error Option GuiSfntSimpleGlyphOutlinePointStreamItemDrainError
    item_drain_result Option GuiSfntSimpleGlyphOutlinePointStreamItemDrain
    push_error_kind Option GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPushErrorKind
    push_storage_error Option StdErrorKind
    rejected_item Option GuiSfntSimpleGlyphOutlinePointStreamItem
```

`CollectionCursorMismatch` は collection の commit 済み item 数と cursor の `next_point_index` が一致しない場合である。この precondition がないと、terminal cursor と空 collection のような不整合を成功値として返せてしまう。`ItemDrainFailed` は lower F5s error を `item_drain_error` に保持する。`ItemDrainInvariantInvalid` は F5s が 0 / 1 item 以外を返した、budget 0 なのに item を返した、または `items_read == 1` なのに `last_item == None` だった場合であり、lower F5s success value を `item_drain_result` に保持する。`CollectionPushFailed` は F5t push failure を `push_error_kind`、`push_storage_error`、`rejected_item` に保持し、push error owner は collection owner として回収する。

push failure branch では次の順序を守る。

```text
1. push_error_kind を &push_error から読む
2. push_storage_error を &push_error から読む
3. rejected_item を &push_error から読む
4. push_error を消費して collection owner を回収する
```

`gui_sfnt_simple_glyph_outline_point_stream_item_collection_drain_budget` は次の順序を守る。

```text
1. collection.item_count == cursor.next_point_index を検査する
2. remaining_steps から step_budget 0 / 1 を作る
3. F5s drain を step_budget で 1 回呼ぶ
4. F5s Err は ItemDrainFailed として collection owner を保持して返す
5. F5s Ok の summary.items_read が 0 / 1 以外なら ItemDrainInvariantInvalid
6. summary.items_read == 0 なら collection owner を変更せず End / StepBudgetExhausted を返す
7. summary.items_read == 1 なら last_item Some を要求する
8. last_item を F5t collection push へ 1 回渡す
9. push Err は CollectionPushFailed として owner と rejected item を保持して返す
10. push Ok は collection owner、cursor、items_read、last_item、remaining_steps を更新する
11. F5s result が End なら End、budget exhausted なら StepBudgetExhausted、まだ budget があれば次 iteration へ進む
```

F5u は次を直接呼ばない。

```text
gui_sfnt_simple_glyph_outline_point_stream_item_step_from_point_step
gui_sfnt_simple_glyph_outline_storage_read_point_step
gui_sfnt_simple_glyph_outline_storage_read_point_drain_budget
gui_sfnt_simple_glyph_outline_storage_read_point
gui_sfnt_glyf_read_point_flag_from_stream
gui_sfnt_glyf_decode_
vec::
edge / path helpers
render / raster / platform / host APIs
```

### SFNT simple glyph outline point stream item collection contour span

F5v は F5u/F5t の classified item collection owner から contour span を導出する境界である。これは byte-backed F4 contour span lookup への fallback ではない。collection に格納済みの item を authority とし、partial collection、forged item、endpoint topology mismatch を typed error として返す。

```text
gui_sfnt_simple_glyph_outline_point_stream_item_collection_contour_span:
    collection &GuiSfntSimpleGlyphOutlinePointStreamItemCollection
    contour_index i32
    -> Result GuiSfntSimpleGlyphContourSpan GuiSfntSimpleGlyphOutlinePointStreamItemCollectionContourSpanError
```

success は既存 `GuiSfntSimpleGlyphContourSpan` を返す。

```text
GuiSfntSimpleGlyphContourSpan:
    glyph GuiGlyphId
    contour_index i32
    start_point_index i32
    end_point_index i32
    point_count i32
```

F5v は collection を借用して読むだけなので、collection owner を消費しない。error は owner recovery payload ではないが、診断に必要な typed context を保持する。

```text
GuiSfntSimpleGlyphOutlinePointStreamItemCollectionContourSpanErrorKind:
    InvalidCapacity
    CollectionLengthMismatch
    CollectionCapacityMismatch
    CollectionIncomplete
    ContourIndexOutOfRange
    ItemReadFailed
    ItemGlyphMismatch
    ItemIndexMismatch
    ItemKindMismatch
    MissingContourEnd
    ContourCountMismatch
    FinalContourEndMismatch
    ContourSpanInvariantInvalid

GuiSfntSimpleGlyphOutlinePointStreamItemCollectionContourSpanError:
    kind GuiSfntSimpleGlyphOutlinePointStreamItemCollectionContourSpanErrorKind
    capacity GuiSfntSimpleGlyphOutlineStorageCapacity
    contour_index i32
    item_index i32
    observed_contour_count i32
    last_endpoint_index i32
    item_count i32
    items_len i32
    items_cap i32
    read_error Option GuiSfntSimpleGlyphOutlinePointStreamItemCollectionReadError
    item Option GuiSfntSimpleGlyphOutlinePointStreamItem
```

F5v は次の順序を守る。

```text
1. capacity shape を検査する
2. items.len == item_count を検査する
3. items.cap == capacity.point_count を検査する
4. item_count == capacity.point_count を検査する
5. contour_index range を検査する
6. index 0 から point_count - 1 まで全 item を collection_read_item で読む
7. 各 item の glyph、point index、kind を再検査する
8. EndOnCurve / EndOffCurve だけを contour endpoint として数える
9. requested contour の start/end を記録しても scan は止めない
10. scan 後に requested contour が見つかったことを検査する
11. observed_contour_count == capacity.contour_count を検査する
12. last_endpoint_index == capacity.point_count - 1 を検査する
13. start/end から point_count を導出し、span invariant を検査してから success を返す
```

`observed_contour_count == capacity.contour_count` だけでは不十分である。例えば `contour_count = 2`、`point_count = 4`、endpoint が `[1, 2]` の forged collection は observed count が 2 でも point 3 がどの contour にも属さない。したがって F5v は最終 endpoint が必ず `point_count - 1` であることを `FinalContourEndMismatch` として検査する。

F5v は次を直接呼ばない。

```text
gui_sfnt_lookup_simple_glyph_contour_span
gui_sfnt_glyf_simple_contour_span_with_tables
gui_sfnt_glyf_read_contour_endpoint
gui_sfnt_simple_glyph_outline_point_stream_item_collection_drain_budget
gui_sfnt_simple_glyph_outline_storage_read_point_stream_item_drain_budget
gui_sfnt_simple_glyph_outline_storage_read_point_step
gui_sfnt_simple_glyph_outline_storage_read_point
gui_sfnt_glyf_read_point_flag_from_stream
gui_sfnt_glyf_decode_
vec::
edge / path helpers
render / raster / platform / host APIs
```

### SFNT simple glyph outline point stream item collection contour point

F5w は F5v の collection-backed contour span を authority として、contour-local point index から `GuiSfntSimpleGlyphContourPoint` を 1 点だけ取り出す境界である。F4 byte-backed contour point lookup へ戻らず、collection に格納済みの classified item を読む。

```text
gui_sfnt_simple_glyph_outline_point_stream_item_collection_contour_point:
    collection &GuiSfntSimpleGlyphOutlinePointStreamItemCollection
    contour_index i32
    contour_point_index i32
    -> Result GuiSfntSimpleGlyphContourPoint GuiSfntSimpleGlyphOutlinePointStreamItemCollectionContourPointError
```

success は既存 `GuiSfntSimpleGlyphContourPoint` を返す。

```text
GuiSfntSimpleGlyphContourPoint:
    span GuiSfntSimpleGlyphContourSpan
    contour_point_index i32
    point GuiSfntSimpleGlyphPoint
```

error は owner recovery payload ではない。collection は借用で読み、診断に必要な span failure、local index、absolute index、collection read failure、rejected item を保持する。

```text
GuiSfntSimpleGlyphOutlinePointStreamItemCollectionContourPointErrorKind:
    ContourSpanFailed
    ContourPointIndexOutOfRange
    ItemReadFailed
    ItemGlyphMismatch
    ItemIndexMismatch
    ItemKindMismatch
    ContourPointInvariantInvalid

GuiSfntSimpleGlyphOutlinePointStreamItemCollectionContourPointError:
    kind GuiSfntSimpleGlyphOutlinePointStreamItemCollectionContourPointErrorKind
    contour_index i32
    contour_point_index i32
    absolute_point_index i32
    capacity GuiSfntSimpleGlyphOutlineStorageCapacity
    span Option GuiSfntSimpleGlyphContourSpan
    span_error Option GuiSfntSimpleGlyphOutlinePointStreamItemCollectionContourSpanError
    read_error Option GuiSfntSimpleGlyphOutlinePointStreamItemCollectionReadError
    item Option GuiSfntSimpleGlyphOutlinePointStreamItem
    item_count i32
    items_len i32
    items_cap i32
```

F5w は次の順序を守る。

```text
1. collection から capacity / item_count / items_len / items_cap を読む
2. F5v contour span lookup を exactly once 呼ぶ
3. F5v error は ContourSpanFailed として span_error に保持する
4. F5v success span について glyph、contour_index、start/end/count、capacity range を再検査する
5. span invariant failure は ContourPointInvariantInvalid とし、item は読まない
6. contour_point_index range を collection read より前に検査する
7. local range failure は ContourPointIndexOutOfRange とし、absolute_point_index は -1 にする
8. absolute_point_index = span.start_point_index + contour_point_index を計算する
9. absolute index が span/capacity range を外れるなら ContourPointInvariantInvalid とし、item は読まない
10. collection_read_item を exactly once 呼び、absolute point の item を読む
11. item の glyph、point index、kind を再検査する
12. success は gui_sfnt_simple_glyph_contour_point span contour_point_index point を返す
```

span invariant の再検査は F5v の契約を疑うためではなく、後続境界が lower boundary bug を別の error に誤分類しないための visible invariant である。`span.point_count == span.end_point_index - span.start_point_index + 1`、`span.glyph == capacity.glyph`、`span.end_point_index < capacity.point_count` を F5w でも確認する。

F5w は次を直接呼ばない。

```text
gui_sfnt_lookup_simple_glyph_contour_point
gui_sfnt_lookup_simple_glyph_contour_span
gui_sfnt_glyf_simple_contour_point_with_tables
gui_sfnt_glyf_simple_contour_span_with_tables
gui_sfnt_simple_glyph_outline_point_stream_item_collection_drain_budget
gui_sfnt_simple_glyph_outline_storage_read_point_stream_item_drain_budget
gui_sfnt_simple_glyph_outline_storage_read_point_step
gui_sfnt_simple_glyph_outline_storage_read_point
gui_sfnt_glyf_read_point_flag_from_stream
gui_sfnt_glyf_decode_
vec::
edge / path helpers
render / raster / platform / host APIs
```

### SFNT simple glyph outline point stream item collection contour edge

F5x は F5v の collection-backed contour span と F5w の collection-backed contour point を authority として、contour-local edge index から `GuiSfntSimpleGlyphContourEdge` を 1 本だけ取り出す境界である。F4 byte-backed contour edge lookup へ戻らず、collection に格納済みの point pair だけで topology edge を構成する。

```text
gui_sfnt_simple_glyph_outline_point_stream_item_collection_contour_edge:
    collection &GuiSfntSimpleGlyphOutlinePointStreamItemCollection
    contour_index i32
    edge_index i32
    -> Result GuiSfntSimpleGlyphContourEdge GuiSfntSimpleGlyphOutlinePointStreamItemCollectionContourEdgeError
```

success は既存 `GuiSfntSimpleGlyphContourEdge` を返す。

```text
GuiSfntSimpleGlyphContourEdge:
    start GuiSfntSimpleGlyphContourPoint
    end GuiSfntSimpleGlyphContourPoint
    edge_index i32
    next_contour_point_index i32
```

error は owner recovery payload ではない。collection は借用で読み、診断に必要な span failure、start/end point failure、start/end point value、collection shape を保持する。

```text
GuiSfntSimpleGlyphOutlinePointStreamItemCollectionContourEdgeErrorKind:
    ContourSpanFailed
    EdgeIndexOutOfRange
    StartPointFailed
    EndPointFailed
    ContourEdgeInvariantInvalid

GuiSfntSimpleGlyphOutlinePointStreamItemCollectionContourEdgeError:
    kind GuiSfntSimpleGlyphOutlinePointStreamItemCollectionContourEdgeErrorKind
    contour_index i32
    edge_index i32
    next_contour_point_index i32
    capacity GuiSfntSimpleGlyphOutlineStorageCapacity
    span Option GuiSfntSimpleGlyphContourSpan
    span_error Option GuiSfntSimpleGlyphOutlinePointStreamItemCollectionContourSpanError
    start_error Option GuiSfntSimpleGlyphOutlinePointStreamItemCollectionContourPointError
    end_error Option GuiSfntSimpleGlyphOutlinePointStreamItemCollectionContourPointError
    start Option GuiSfntSimpleGlyphContourPoint
    end Option GuiSfntSimpleGlyphContourPoint
    item_count i32
    items_len i32
    items_cap i32
```

F5x は次の順序を守る。

```text
1. collection から capacity / item_count / items_len / items_cap を読む
2. F5v contour span lookup を exactly once 呼ぶ
3. F5v error は ContourSpanFailed として span_error に保持する
4. F5v success span について glyph、contour_index、start/end/count、capacity range を再検査する
5. span invariant failure は ContourEdgeInvariantInvalid とし、start/end point は読まない
6. edge_index range を F5w point lookup より前に検査する
7. edge range failure は EdgeIndexOutOfRange とし、next_contour_point_index は -1 にする
8. next_contour_point_index を edge_index + 1 から計算し、contour end では 0 に wrap する
9. F5w contour point lookup を start / end の順で exactly twice 呼ぶ
10. lower point error は StartPointFailed / EndPointFailed として start_error / end_error に保持する
11. start span と end span が F5v span と一致することを再検査する
12. start local index == edge_index、end local index == next_contour_point_index を再検査する
13. start absolute index == span.start_point_index + edge_index を再検査する
14. end absolute index == span.start_point_index + next_contour_point_index を再検査する
15. success は gui_sfnt_simple_glyph_contour_edge start end edge_index next_contour_point_index を返す
```

1 point contour は valid topology として扱う。`span.point_count == 1` かつ `edge_index == 0` の場合、`next_contour_point_index == 0` となり、start / end は同じ absolute point を参照する。この self-wrap は implicit close ではなく contour topology 上の edge として保持する。

F5x は次を直接呼ばない。

```text
gui_sfnt_lookup_simple_glyph_contour_edge
gui_sfnt_lookup_simple_glyph_contour_point
gui_sfnt_lookup_simple_glyph_contour_span
gui_sfnt_glyf_simple_contour_edge_with_tables
gui_sfnt_glyf_simple_contour_point_with_tables
gui_sfnt_glyf_simple_contour_span_with_tables
gui_sfnt_simple_glyph_outline_point_stream_item_collection_drain_budget
gui_sfnt_simple_glyph_outline_storage_read_point_stream_item_drain_budget
gui_sfnt_simple_glyph_outline_storage_read_point_step
gui_sfnt_simple_glyph_outline_storage_read_point
gui_sfnt_glyf_read_point_flag_from_stream
gui_sfnt_glyf_decode_
vec::
path helpers
render / raster / platform / host APIs
```

### SFNT simple glyph outline point stream item collection curve segment

F5y は F5x の collection-backed contour edge を authority として、1 本の edge から `GuiSfntSimpleGlyphCurveSegment` を分類する境界である。必要な lookahead point がある場合だけ F5w を呼び、F4 byte-backed curve segment helper や storage reader へ戻らない。

```text
gui_sfnt_simple_glyph_outline_point_stream_item_collection_curve_segment:
    collection &GuiSfntSimpleGlyphOutlinePointStreamItemCollection
    contour_index i32
    edge_index i32
    -> Result GuiSfntSimpleGlyphCurveSegment GuiSfntSimpleGlyphOutlinePointStreamItemCollectionCurveSegmentError
```

success は既存 `GuiSfntSimpleGlyphCurveSegment` を返す。`NoSegment` は valid topology state であり、parse error ではない。

```text
GuiSfntSimpleGlyphOutlinePointStreamItemCollectionCurveSegmentErrorKind:
    ContourEdgeFailed
    LookaheadPointFailed
    CurveSegmentInvariantInvalid

GuiSfntSimpleGlyphOutlinePointStreamItemCollectionCurveSegmentError:
    kind GuiSfntSimpleGlyphOutlinePointStreamItemCollectionCurveSegmentErrorKind
    contour_index i32
    edge_index i32
    next_contour_point_index i32
    lookahead_contour_point_index i32
    capacity GuiSfntSimpleGlyphOutlineStorageCapacity
    edge_error Option GuiSfntSimpleGlyphOutlinePointStreamItemCollectionContourEdgeError
    lookahead_error Option GuiSfntSimpleGlyphOutlinePointStreamItemCollectionContourPointError
    edge Option GuiSfntSimpleGlyphContourEdge
    lookahead Option GuiSfntSimpleGlyphContourPoint
    item_count i32
    items_len i32
    items_cap i32
```

F5y は次の順序を守る。

```text
1. collection から capacity / item_count / items_len / items_cap を読む
2. F5x contour edge lookup を exactly once 呼ぶ
3. F5x error は ContourEdgeFailed として edge_error に保持する
4. F5x success edge から start / end / span / next_contour_point_index を読む
5. edge span の glyph、contour_index、start/end/count、capacity range を再検査する
6. start / end span が edge span と一致することを再検査する
7. start local index == edge_index を再検査する
8. end local index == next_contour_point_index を再検査する
9. start absolute index == span.start_point_index + edge_index を再検査する
10. end absolute index == span.start_point_index + next_contour_point_index を再検査する
11. recomputed next index が edge metadata と一致することを再検査する
12. edge invariant failure は CurveSegmentInvariantInvalid とし、lookahead 判定へ進まない
13. start on-curve かつ end off-curve の場合だけ lookahead index を計算する
14. lookahead index は next_contour_point_index + 1 を使い、contour end では 0 に wrap する
15. needed lookahead は F5w contour point lookup を exactly once 呼んで読む
16. needed lookahead failure は LookaheadPointFailed として lookahead_error に保持する
17. lookahead span / local index / absolute index を再検査する
18. lookahead invariant failure は CurveSegmentInvariantInvalid とする
19. needed lookahead success は gui_sfnt_classify_simple_glyph_curve_segment edge Option::Some lookahead を返す
20. lookahead 不要 path は F5w を呼ばず、gui_sfnt_classify_simple_glyph_curve_segment edge Option::None を返す
```

F5y は required lookahead を読めない場合に `Option::None` を渡して `MissingLookahead` を作ってはならない。`MissingLookahead` は lower pure classifier の防御的 state であり、collection-backed boundary では needed lookahead の失敗を `LookaheadPointFailed` として返す。一方で、1 point contour と off-curve start は valid `NoSegment` success として保持する。

F5y は次を直接呼ばない。

```text
gui_sfnt_lookup_simple_glyph_curve_segment
gui_sfnt_lookup_simple_glyph_contour_edge
gui_sfnt_lookup_simple_glyph_contour_point
gui_sfnt_lookup_simple_glyph_contour_span
gui_sfnt_glyf_simple_curve_segment_with_tables
gui_sfnt_glyf_simple_contour_edge_with_tables
gui_sfnt_glyf_simple_contour_point_with_tables
gui_sfnt_glyf_simple_contour_span_with_tables
gui_sfnt_simple_glyph_outline_point_stream_item_collection_drain_budget
gui_sfnt_simple_glyph_outline_storage_read_point_stream_item_drain_budget
gui_sfnt_simple_glyph_outline_storage_read_point_step
gui_sfnt_simple_glyph_outline_storage_read_point
gui_sfnt_glyf_read_point_flag_from_stream
gui_sfnt_glyf_decode_
vec::
path helpers
render / raster / platform / host APIs
```

### SFNT simple glyph outline point stream item collection path command pair

F5z は F5y の collection-backed curve segment を、既存の pure path command pair projection へ渡す境界である。これは contour stream、path command list、sink trait、rasterizer、renderer ではない。1 edge について `MoveTo` 相当の command と draw command を O(1) pair value として返すだけである。

```text
gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_pair:
    collection &GuiSfntSimpleGlyphOutlinePointStreamItemCollection
    contour_index i32
    edge_index i32
    -> Result GuiSfntSimpleGlyphPathCommandPair GuiSfntSimpleGlyphOutlinePointStreamItemCollectionCurveSegmentError
```

F5z は新しい error enum を持たない。F5y が失敗した場合は `GuiSfntSimpleGlyphOutlinePointStreamItemCollectionCurveSegmentError` をそのまま返す。F5y が成功した場合、`gui_sfnt_simple_glyph_curve_segment_path_command_pair` で `GuiSfntSimpleGlyphPathCommandPair` へ写す。`NoSegment` は parse error ではなく、既存 F4o と同じく move / draw の両方で explicit `SkipNoSegment` command として保持される。

F5z は次の順序を守る。

```text
1. F5y collection curve segment lookup を exactly once 呼ぶ
2. F5y error は変更せず Result::Err として返す
3. F5y success segment は gui_sfnt_simple_glyph_curve_segment_path_command_pair へ exactly once 渡す
4. pair projection result を Result::Ok として返す
```

F5z は次を直接呼ばない。

```text
gui_sfnt_lookup_simple_glyph_path_command_pair
gui_sfnt_lookup_simple_glyph_curve_segment
gui_sfnt_lookup_simple_glyph_contour_edge
gui_sfnt_lookup_simple_glyph_contour_point
gui_sfnt_lookup_simple_glyph_contour_span
gui_sfnt_glyf_simple_curve_segment_with_tables
gui_sfnt_glyf_simple_contour_edge_with_tables
gui_sfnt_glyf_simple_contour_point_with_tables
gui_sfnt_glyf_simple_contour_span_with_tables
gui_sfnt_simple_glyph_outline_point_stream_item_collection_contour_edge
gui_sfnt_simple_glyph_outline_point_stream_item_collection_contour_point
gui_sfnt_simple_glyph_outline_point_stream_item_collection_contour_span
gui_sfnt_simple_glyph_outline_point_stream_item_collection_drain_budget
gui_sfnt_simple_glyph_outline_storage_read_point_stream_item_drain_budget
gui_sfnt_simple_glyph_outline_storage_read_point_step
gui_sfnt_simple_glyph_outline_storage_read_point
gui_sfnt_glyf_read_point_flag_from_stream
gui_sfnt_glyf_decode_
vec::
push
sink traversal / event consumer APIs
render / raster / platform / host APIs
```

### SFNT simple glyph outline point stream item collection path sink event pair

F5aa は F5z の collection-backed path command pair を、既存の pure path sink event pair projection へ渡す境界である。これは sink trait、event consumer、contour traversal、path command list、rasterizer、renderer ではない。1 edge について first event と second event を O(1) pair value として返すだけである。

```text
gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_event_pair:
    collection &GuiSfntSimpleGlyphOutlinePointStreamItemCollection
    contour_index i32
    edge_index i32
    -> Result GuiSfntSimpleGlyphPathSinkEventPair GuiSfntSimpleGlyphOutlinePointStreamItemCollectionCurveSegmentError
```

F5aa は新しい error enum を持たない。F5z が失敗した場合は `GuiSfntSimpleGlyphOutlinePointStreamItemCollectionCurveSegmentError` をそのまま返す。F5z が成功した場合、`gui_sfnt_simple_glyph_path_command_pair_sink_event_pair` で `GuiSfntSimpleGlyphPathSinkEventPair` へ写す。この projection は total なので、`Option::None` や silent no-op へ変換してはならない。

F5aa は次の順序を守る。

```text
1. F5z collection path command pair lookup を exactly once 呼ぶ
2. F5z error は変更せず Result::Err として返す
3. F5z success pair は gui_sfnt_simple_glyph_path_command_pair_sink_event_pair へ exactly once 渡す
4. event pair projection result を Result::Ok として返す
```

F5aa は次を直接呼ばない。

```text
gui_sfnt_lookup_simple_glyph_path_command_pair
gui_sfnt_lookup_simple_glyph_curve_segment
gui_sfnt_lookup_simple_glyph_contour_edge
gui_sfnt_lookup_simple_glyph_contour_point
gui_sfnt_lookup_simple_glyph_contour_span
gui_sfnt_glyf_simple_curve_segment_with_tables
gui_sfnt_glyf_simple_contour_edge_with_tables
gui_sfnt_glyf_simple_contour_point_with_tables
gui_sfnt_glyf_simple_contour_span_with_tables
gui_sfnt_simple_glyph_outline_point_stream_item_collection_curve_segment
gui_sfnt_simple_glyph_outline_point_stream_item_collection_contour_edge
gui_sfnt_simple_glyph_outline_point_stream_item_collection_contour_point
gui_sfnt_simple_glyph_outline_point_stream_item_collection_contour_span
gui_sfnt_simple_glyph_outline_point_stream_item_collection_drain_budget
gui_sfnt_simple_glyph_outline_storage_read_point_stream_item_drain_budget
gui_sfnt_simple_glyph_outline_storage_read_point_step
gui_sfnt_simple_glyph_outline_storage_read_point
gui_sfnt_glyf_read_point_flag_from_stream
gui_sfnt_glyf_decode_
vec::
push
sink traversal / event consumer APIs
render / raster / platform / host APIs
```

### SFNT simple glyph outline point stream item collection path sink event kind pair

F5ab は F5aa の collection-backed path sink event pair を、既存の pure path sink event kind pair projection へ渡す境界である。これは sink trait、event consumer、contour traversal、path command list、rasterizer、renderer ではない。1 edge について first kind と second kind を O(1) pair value として返すだけである。

```text
gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_event_kind_pair:
    collection &GuiSfntSimpleGlyphOutlinePointStreamItemCollection
    contour_index i32
    edge_index i32
    -> Result GuiSfntSimpleGlyphPathSinkEventKindPair GuiSfntSimpleGlyphOutlinePointStreamItemCollectionCurveSegmentError
```

F5ab は新しい error enum を持たない。F5aa が失敗した場合は `GuiSfntSimpleGlyphOutlinePointStreamItemCollectionCurveSegmentError` をそのまま返す。F5aa が成功した場合、`gui_sfnt_simple_glyph_path_sink_event_pair_kind_pair` で `GuiSfntSimpleGlyphPathSinkEventKindPair` へ写す。この projection は total なので、`Option::None` や silent no-op へ変換してはならない。

F5ab は次の順序を守る。

```text
1. F5aa collection path sink event pair lookup を exactly once 呼ぶ
2. F5aa error は変更せず Result::Err として返す
3. F5aa success event pair は gui_sfnt_simple_glyph_path_sink_event_pair_kind_pair へ exactly once 渡す
4. kind pair projection result を Result::Ok として返す
```

F5ab は次を直接呼ばない。

```text
gui_sfnt_lookup_simple_glyph_path_command_pair
gui_sfnt_lookup_simple_glyph_curve_segment
gui_sfnt_lookup_simple_glyph_contour_edge
gui_sfnt_lookup_simple_glyph_contour_point
gui_sfnt_lookup_simple_glyph_contour_span
gui_sfnt_glyf_simple_curve_segment_with_tables
gui_sfnt_glyf_simple_contour_edge_with_tables
gui_sfnt_glyf_simple_contour_point_with_tables
gui_sfnt_glyf_simple_contour_span_with_tables
gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_pair
gui_sfnt_simple_glyph_outline_point_stream_item_collection_curve_segment
gui_sfnt_simple_glyph_outline_point_stream_item_collection_contour_edge
gui_sfnt_simple_glyph_outline_point_stream_item_collection_contour_point
gui_sfnt_simple_glyph_outline_point_stream_item_collection_contour_span
gui_sfnt_simple_glyph_outline_point_stream_item_collection_drain_budget
gui_sfnt_simple_glyph_outline_storage_read_point_stream_item_drain_budget
gui_sfnt_simple_glyph_outline_storage_read_point_step
gui_sfnt_simple_glyph_outline_storage_read_point
gui_sfnt_glyf_read_point_flag_from_stream
gui_sfnt_glyf_decode_
vec::
push
sink traversal / event consumer APIs
render / raster / platform / host APIs
```

### SFNT simple glyph outline point stream item collection path sink event kind at

F5ac は F5ab の collection-backed path sink event kind pair を、既存の typed slot kind projection へ渡す境界である。これは sink trait、event consumer、contour traversal、path command list、rasterizer、renderer ではない。1 edge の first / second kind のうち、`GuiSfntSimpleGlyphPathSinkEventSlot` で指定された 1 kind だけを返す。

```text
gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_event_kind_at:
    collection &GuiSfntSimpleGlyphOutlinePointStreamItemCollection
    contour_index i32
    edge_index i32
    slot GuiSfntSimpleGlyphPathSinkEventSlot
    -> Result GuiSfntSimpleGlyphPathSinkEventKind GuiSfntSimpleGlyphOutlinePointStreamItemCollectionCurveSegmentError
```

F5ac は新しい error enum を持たない。F5ab が失敗した場合は `GuiSfntSimpleGlyphOutlinePointStreamItemCollectionCurveSegmentError` をそのまま返す。F5ab が成功した場合、`gui_sfnt_simple_glyph_path_sink_event_kind_pair_kind_at` で typed slot に対応する `GuiSfntSimpleGlyphPathSinkEventKind` へ写す。この slot projection は total なので、`Option::None`、silent no-op、fallback へ変換してはならない。

F5ac は次の順序を守る。

```text
1. F5ab collection path sink event kind pair lookup を exactly once 呼ぶ
2. F5ab error は変更せず Result::Err として返す
3. F5ab success kind pair は gui_sfnt_simple_glyph_path_sink_event_kind_pair_kind_at へ exactly once 渡す
4. typed slot projection result を Result::Ok として返す
```

F5ac は次を直接呼ばない。

```text
gui_sfnt_lookup_simple_glyph_path_command_pair
gui_sfnt_lookup_simple_glyph_curve_segment
gui_sfnt_lookup_simple_glyph_contour_edge
gui_sfnt_lookup_simple_glyph_contour_point
gui_sfnt_lookup_simple_glyph_contour_span
gui_sfnt_glyf_simple_curve_segment_with_tables
gui_sfnt_glyf_simple_contour_edge_with_tables
gui_sfnt_glyf_simple_contour_point_with_tables
gui_sfnt_glyf_simple_contour_span_with_tables
gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_event_pair
gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_pair
gui_sfnt_simple_glyph_outline_point_stream_item_collection_curve_segment
gui_sfnt_simple_glyph_outline_point_stream_item_collection_contour_edge
gui_sfnt_simple_glyph_outline_point_stream_item_collection_contour_point
gui_sfnt_simple_glyph_outline_point_stream_item_collection_contour_span
gui_sfnt_simple_glyph_outline_point_stream_item_collection_drain_budget
gui_sfnt_simple_glyph_outline_storage_read_point_stream_item_drain_budget
gui_sfnt_simple_glyph_outline_storage_read_point_step
gui_sfnt_simple_glyph_outline_storage_read_point
gui_sfnt_glyf_read_point_flag_from_stream
gui_sfnt_glyf_decode_
vec::
push
sink traversal / event consumer APIs
render / raster / platform / host APIs
```

### SFNT simple glyph outline point stream item collection path sink event at

F5ad は F5aa の collection-backed path sink event pair を、既存の typed slot event projection へ渡す境界である。これは sink trait、event consumer、contour traversal、path command list、rasterizer、renderer ではない。1 edge の first / second event のうち、`GuiSfntSimpleGlyphPathSinkEventSlot` で指定された 1 event だけを返す。

```text
gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_event_at:
    collection &GuiSfntSimpleGlyphOutlinePointStreamItemCollection
    contour_index i32
    edge_index i32
    slot GuiSfntSimpleGlyphPathSinkEventSlot
    -> Result GuiSfntSimpleGlyphPathSinkEvent GuiSfntSimpleGlyphOutlinePointStreamItemCollectionCurveSegmentError
```

F5ad は新しい error enum を持たない。F5aa が失敗した場合は `GuiSfntSimpleGlyphOutlinePointStreamItemCollectionCurveSegmentError` をそのまま返す。F5aa が成功した場合、`gui_sfnt_simple_glyph_path_sink_event_pair_event_at` で typed slot に対応する `GuiSfntSimpleGlyphPathSinkEvent` へ写す。この slot projection は total なので、`Option::None`、silent no-op、fallback へ変換してはならない。

F5ad は次の順序を守る。

```text
1. F5aa collection path sink event pair lookup を exactly once 呼ぶ
2. F5aa error は変更せず Result::Err として返す
3. F5aa success event pair は gui_sfnt_simple_glyph_path_sink_event_pair_event_at へ exactly once 渡す
4. typed slot projection result を Result::Ok として返す
```

F5ad は次を直接呼ばない。

```text
gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_event_kind_pair
gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_event_kind_at
gui_sfnt_simple_glyph_path_sink_event_pair_kind_at
gui_sfnt_simple_glyph_path_sink_event_kind_pair_kind_at
gui_sfnt_lookup_simple_glyph_path_command_pair
gui_sfnt_lookup_simple_glyph_curve_segment
gui_sfnt_lookup_simple_glyph_contour_edge
gui_sfnt_lookup_simple_glyph_contour_point
gui_sfnt_lookup_simple_glyph_contour_span
gui_sfnt_glyf_simple_curve_segment_with_tables
gui_sfnt_glyf_simple_contour_edge_with_tables
gui_sfnt_glyf_simple_contour_point_with_tables
gui_sfnt_glyf_simple_contour_span_with_tables
gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_pair
gui_sfnt_simple_glyph_outline_point_stream_item_collection_curve_segment
gui_sfnt_simple_glyph_outline_point_stream_item_collection_contour_edge
gui_sfnt_simple_glyph_outline_point_stream_item_collection_contour_point
gui_sfnt_simple_glyph_outline_point_stream_item_collection_contour_span
gui_sfnt_simple_glyph_outline_point_stream_item_collection_drain_budget
gui_sfnt_simple_glyph_outline_storage_read_point_stream_item_drain_budget
gui_sfnt_simple_glyph_outline_storage_read_point_step
gui_sfnt_simple_glyph_outline_storage_read_point
gui_sfnt_glyf_read_point_flag_from_stream
gui_sfnt_glyf_decode_
vec::
push
sink traversal / event consumer APIs
render / raster / platform / host APIs
```

### SFNT simple glyph outline point stream item collection path contour step

F5ae は F5ad の collection-backed path sink event at boundary を使い、`GuiSfntSimpleGlyphPathContourCursor` の現在位置を `GuiSfntSimpleGlyphPathContourStep` に写す境界である。これは contour-wide traversal、sink mutation、event consumer、path command list allocation、renderer、rasterizer ではない。

```text
GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathContourStepErrorKind:
    ContourSpanFailed
    CursorGlyphMismatch
    PathSinkEventFailed
```

```text
GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathContourStepError:
    kind GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathContourStepErrorKind
    capacity GuiSfntSimpleGlyphOutlineStorageCapacity
    cursor GuiSfntSimpleGlyphPathContourCursor
    contour_index i32
    edge_index i32
    slot GuiSfntSimpleGlyphPathSinkEventSlot
    span_error Option GuiSfntSimpleGlyphOutlinePointStreamItemCollectionContourSpanError
    event_error Option GuiSfntSimpleGlyphOutlinePointStreamItemCollectionCurveSegmentError
```

```text
gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_contour_step:
    collection &GuiSfntSimpleGlyphOutlinePointStreamItemCollection
    cursor GuiSfntSimpleGlyphPathContourCursor
    -> Result GuiSfntSimpleGlyphPathContourStep GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathContourStepError
```

F5ae はまず collection contour span lookup を exactly once 呼ぶ。失敗した場合は `ContourSpanFailed` として返し、`span_error = Some error` / `event_error = None` にする。span が成功した場合、F5ae は cursor glyph と collection capacity glyph を比較する。cursor glyph と collection capacity glyph が一致しない場合は `CursorGlyphMismatch` として返し、下位 event lookup へ進まない。

cursor glyph が一致した場合だけ、F5ae は F5ad `gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_event_at` を exactly once 呼ぶ。F5ad が失敗した場合は `PathSinkEventFailed` として返し、`span_error = None` / `event_error = Some error` にする。F5ad が成功した場合、F5ae は返された event から `gui_sfnt_simple_glyph_path_sink_event_kind` で kind を導く。F5ac は呼ばない。F5ac は kind だけを欲しい caller 用の sibling boundary であり、F5ae の authority ではない。

成功 path は次の順序を守る。

```text
1. collection contour span lookup を exactly once 呼ぶ
2. cursor glyph と collection capacity glyph を比較する
3. F5ad collection path sink event at lookup を exactly once 呼ぶ
4. returned event から kind を exactly once 導く
5. private cursor next helper で next state を作る
6. GuiSfntSimpleGlyphPathContourStep を作る
```

F5ae は次を直接呼ばない。

```text
gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_event_kind_at
gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_event_kind_pair
gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_event_pair
gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_pair
gui_sfnt_simple_glyph_outline_point_stream_item_collection_curve_segment
gui_sfnt_simple_glyph_outline_point_stream_item_collection_contour_edge
gui_sfnt_simple_glyph_outline_point_stream_item_collection_contour_point
gui_sfnt_lookup_simple_glyph_path_contour_step
gui_sfnt_lookup_simple_glyph_path_command_pair
gui_sfnt_lookup_simple_glyph_curve_segment
gui_sfnt_lookup_simple_glyph_contour_edge
gui_sfnt_lookup_simple_glyph_contour_point
gui_sfnt_lookup_simple_glyph_contour_span
gui_sfnt_glyf_simple_curve_segment_with_tables
gui_sfnt_glyf_simple_contour_edge_with_tables
gui_sfnt_glyf_simple_contour_point_with_tables
gui_sfnt_glyf_simple_contour_span_with_tables
vec::
push
sink traversal / event consumer APIs
render / raster / platform / host APIs
```

### SFNT simple glyph outline point stream item collection path sink step

F5af は F5ae の collection-backed path contour step を authority として、`GuiSfntSimpleGlyphPathSinkPolicy` による policy decision を合成し、`GuiSfntSimpleGlyphPathSinkStep` を返す境界である。これは contour-wide traversal、action step traversal、sink consumer、path command list allocation、renderer、rasterizer ではない。

```text
gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_step:
    collection &GuiSfntSimpleGlyphOutlinePointStreamItemCollection
    cursor GuiSfntSimpleGlyphPathContourCursor
    policy &GuiSfntSimpleGlyphPathSinkPolicy
    -> Result GuiSfntSimpleGlyphPathSinkStep GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathContourStepError
```

F5af は F5ae `gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_contour_step` を exactly once 呼ぶ。F5ae が `Result::Err` を返した場合、F5af は error を wrap せず同じ error value として返す。F5af 自身は新しい fallible authority を持たないため、専用 error enum を追加しない。

F5ae が `Result::Ok contour_step` を返した場合、F5af は pure helper `gui_sfnt_simple_glyph_path_sink_step_from_contour_step` を exactly once 呼び、policy decision と tail close handling を既存の sink step contract に委譲する。policy reject は `Result::Err` ではなく、`GuiSfntSimpleGlyphPathSinkStep.primary_action = Reject` として成功 payload に残る。

成功 path は次の順序を守る。

```text
1. F5ae collection-backed contour step lookup を exactly once 呼ぶ
2. error は wrap せず Result::Err error として返す
3. success contour_step を pure sink-step projection に渡す
4. Result::Ok sink_step を返す
```

F5af は次を直接呼ばない。

```text
gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_event_at
gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_event_kind_at
gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_event_pair
gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_pair
gui_sfnt_lookup_simple_glyph_path_sink_step
gui_sfnt_lookup_simple_glyph_path_contour_step
gui_sfnt_lookup_simple_glyph_path_command_pair
gui_sfnt_simple_glyph_path_sink_action
gui_sfnt_simple_glyph_path_sink_action_step
vec::
push
sink traversal / action APIs
render / raster / platform / host APIs
```

### SFNT simple glyph outline point stream item collection path sink action step

F5ag は F5af の collection-backed sink step を authority として、`GuiSfntSimpleGlyphPathSinkActionCursor` から `GuiSfntSimpleGlyphPathSinkActionStep` を 1 つ返す境界である。これは action stream 全体の traversal、checked advance、sink consumer、path command list allocation、renderer、rasterizer ではない。

```text
gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_step:
    collection &GuiSfntSimpleGlyphOutlinePointStreamItemCollection
    cursor GuiSfntSimpleGlyphPathSinkActionCursor
    policy &GuiSfntSimpleGlyphPathSinkPolicy
    -> Result GuiSfntSimpleGlyphPathSinkActionStep GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathContourStepError
```

F5ag は action cursor を `contour_cursor` と `action_slot` に分解する。`contour_cursor` は F5af `gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_step` に渡し、`action_slot` は pure `gui_sfnt_simple_glyph_path_sink_action_step_from_sink_step` に渡す。F5af が `Result::Err` を返した場合、F5ag は error を wrap せず同じ error value として返す。

F5af が `Result::Ok sink_step` を返した場合、F5ag は pure helper `gui_sfnt_simple_glyph_path_sink_action_step_from_sink_step` を exactly once 呼ぶ。この pure helper が action selection と action next を決める。`Primary` は同じ contour cursor の `Tail` へ進み、`Tail` は source step の next に従う。policy reject は `Result::Err` ではなく、action step の action payload に残る。

成功 path は次の順序を守る。

```text
1. action cursor から contour cursor を読む
2. action cursor から action slot を読む
3. F5af collection-backed sink step lookup を exactly once 呼ぶ
4. error は wrap せず Result::Err error として返す
5. success sink_step を pure action-step projection に渡す
6. Result::Ok action_step を返す
```

F5ag は次を直接呼ばない。

```text
gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_contour_step
gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_event_at
gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_event_kind_at
gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_event_pair
gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_pair
gui_sfnt_lookup_simple_glyph_path_sink_action_step
gui_sfnt_lookup_simple_glyph_path_sink_step
gui_sfnt_lookup_simple_glyph_path_contour_step
gui_sfnt_simple_glyph_path_sink_action_step_advance
gui_sfnt_simple_glyph_path_sink_action_step_item
vec::
push
sink traversal / consumer APIs
render / raster / platform / host APIs
```

### SFNT simple glyph outline point stream item collection path sink action step advance and item

F5ah は F5ag の collection-backed action step lookup を authority として、action stream を 1 action 分だけ checked advance 可能な typed item にする境界である。これは contour-wide traversal、consumer、real sink、renderer、rasterizer、platform API ではない。

```text
gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_step_advance:
    collection &GuiSfntSimpleGlyphOutlinePointStreamItemCollection
    step &GuiSfntSimpleGlyphPathSinkActionStep
    policy &GuiSfntSimpleGlyphPathSinkPolicy
    -> Result GuiSfntSimpleGlyphPathSinkActionStepAdvance GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathContourStepError

gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_step_item:
    collection &GuiSfntSimpleGlyphOutlinePointStreamItemCollection
    step &GuiSfntSimpleGlyphPathSinkActionStep
    policy &GuiSfntSimpleGlyphPathSinkPolicy
    -> Result GuiSfntSimpleGlyphPathSinkActionStepItem GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathContourStepError
```

advance helper は `gui_sfnt_simple_glyph_path_sink_action_step_next step` を exactly once 読み、その enum だけを `match` する。

```text
next = Continue cursor
    -> gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_step collection cursor policy
    -> Result::Ok GuiSfntSimpleGlyphPathSinkActionStepAdvance::Continue next_step

next = EndContour
    -> Result::Ok GuiSfntSimpleGlyphPathSinkActionStepAdvance::EndContour
```

`EndContour` は `Option::None` や `Result::Err` ではなく successful terminal state である。`Result::Err` は `Continue cursor` の下位 F5ag lookup から来た typed collection contour step error だけを伝播する。policy reject は action payload に残し、F5ah が `Reject` / `NoAction` / `CloseContour` を見て traversal を変えない。

item helper は advance helper に exactly once 委譲する。`Result::Err` は wrap せず、`Result::Ok advance` なら現在 step を `*step` で明示 copy して `GuiSfntSimpleGlyphPathSinkActionStepItem` に束ねる。

F5ah は次を直接呼ばない。

```text
gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_step
gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_contour_step
gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_event_at
gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_event_kind_at
gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_event_pair
gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_pair
gui_sfnt_lookup_simple_glyph_path_sink_action_step
gui_sfnt_lookup_simple_glyph_path_sink_action_step_advance
gui_sfnt_lookup_simple_glyph_path_sink_action_step_item
gui_sfnt_lookup_simple_glyph_path_sink_step
gui_sfnt_lookup_simple_glyph_path_contour_step
vec::
push
sink traversal / consumer APIs
render / raster / platform / host APIs
```

### SFNT simple glyph outline point stream item collection path sink action item next and consumer item

F5ai は F5ah の collection-backed action step item を authority として、checked advance を次 action item へ進め、同じ境界で current action payload と checked next state を future sink consumer 用 packet に束ねる段階である。これは byte-backed F4ab/F4ac を collection-backed item stream に写したものであり、byte buffer、font table metadata、sink traversal、real sink mutation、renderer、rasterizer、platform API へ戻らない。

```text
gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_item_next:
    collection &GuiSfntSimpleGlyphOutlinePointStreamItemCollection
    item &GuiSfntSimpleGlyphPathSinkActionStepItem
    policy &GuiSfntSimpleGlyphPathSinkPolicy
    -> Result GuiSfntSimpleGlyphPathSinkActionItemNext GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathContourStepError

gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_consumer_item:
    collection &GuiSfntSimpleGlyphOutlinePointStreamItemCollection
    item &GuiSfntSimpleGlyphPathSinkActionStepItem
    policy &GuiSfntSimpleGlyphPathSinkPolicy
    -> Result GuiSfntSimpleGlyphPathSinkActionConsumerItem GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathContourStepError
```

action item next helper は `gui_sfnt_simple_glyph_path_sink_action_step_item_advance item` を exactly once 読み、その enum だけを `match` する。

```text
advance = Continue next_step
    -> gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_step_item collection &next_step policy
    -> Result::Ok GuiSfntSimpleGlyphPathSinkActionItemNext::Continue next_item

advance = EndContour
    -> Result::Ok GuiSfntSimpleGlyphPathSinkActionItemNext::EndContour
```

`EndContour` は successful terminal state であり、`Option::None`、`Result::Err`、silent no-op、hidden fallback に変換しない。`Result::Err` は `Continue next_step` の下位 F5ah lookup から来た typed collection contour step error だけを伝播する。

consumer item helper は `gui_sfnt_simple_glyph_path_sink_action_step_item_step item` を exactly once 読み、`gui_sfnt_simple_glyph_path_sink_action_step_action &stored_step` で current action を exactly once value として copy する。next state は `gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_item_next collection item policy` を exactly once 呼んで得る。`Result::Err` は wrap せず、`Result::Ok next` の場合だけ `GuiSfntSimpleGlyphPathSinkActionConsumerItem action next` を返す。

F5ai は action payload を解釈しない。`EmitEvent`、`Reject`、`NoAction`、`CloseContour` は consumer item の `action` に保持され、後続の明示 consumer / apply phase が読む。F5ai は次を直接呼ばない。

```text
gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_step
gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_step
gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_contour_step
gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_event_at
gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_event_kind_at
gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_event_pair
gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_pair
gui_sfnt_lookup_simple_glyph_path_sink_action_item_next
gui_sfnt_lookup_simple_glyph_path_sink_action_consumer_item
gui_sfnt_lookup_simple_glyph_path_sink_action_step_item
gui_sfnt_lookup_simple_glyph_path_sink_action_step_advance
gui_sfnt_lookup_simple_glyph_path_sink_action_step
gui_sfnt_lookup_simple_glyph_path_sink_step
gui_sfnt_lookup_simple_glyph_path_contour_step
vec::
push
consumer apply / consume / traversal APIs
render / raster / platform / host APIs
```

### SFNT simple glyph outline point stream item collection path sink action consumer next and consume once

F5aj は F5ai の collection-backed action consumer item を authority として、consumer stream を 1 step 進める境界である。byte-backed F4ad/F4ah/F4ai と同じ責務分割を保つが、font bytes、table metadata、byte-backed lookup helper、lower collection helper、sink traversal、renderer、rasterizer、platform API へ戻らない。

```text
gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_consumer_item_next:
    collection &GuiSfntSimpleGlyphOutlinePointStreamItemCollection
    item &GuiSfntSimpleGlyphPathSinkActionConsumerItem
    policy &GuiSfntSimpleGlyphPathSinkPolicy
    -> Result GuiSfntSimpleGlyphPathSinkActionConsumerItemNext GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathContourStepError

gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_consumer_apply_advance:
    collection &GuiSfntSimpleGlyphOutlinePointStreamItemCollection
    step &GuiSfntSimpleGlyphPathSinkActionConsumerApplyStep
    policy &GuiSfntSimpleGlyphPathSinkPolicy
    -> Result GuiSfntSimpleGlyphPathSinkActionConsumerApplyAdvance GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathContourStepError

gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_consumer_item_consume_once:
    collection &GuiSfntSimpleGlyphOutlinePointStreamItemCollection
    state GuiSfntSimpleGlyphPathSinkActionApplyState
    item &GuiSfntSimpleGlyphPathSinkActionConsumerItem
    policy &GuiSfntSimpleGlyphPathSinkPolicy
    -> Result GuiSfntSimpleGlyphPathSinkActionConsumerConsumeStep GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathContourStepError
```

consumer item next helper は `gui_sfnt_simple_glyph_path_sink_action_consumer_item_next item` を exactly once 読み、その saved next だけを `match` する。

```text
next = Continue next_item
    -> gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_consumer_item collection &next_item policy
    -> Result::Ok GuiSfntSimpleGlyphPathSinkActionConsumerItemNext::Continue next_consumer_item

next = EndContour
    -> Result::Ok GuiSfntSimpleGlyphPathSinkActionConsumerItemNext::EndContour
```

consumer apply advance helper は `gui_sfnt_simple_glyph_path_sink_action_consumer_apply_terminal_from_step step` を exactly once 読む。`Continue continue_step` の場合だけ `gui_sfnt_simple_glyph_path_sink_action_consumer_apply_step_next &continue_step` を exactly once 読み、その saved next を authority とする。

```text
terminal = Continue continue_step
    saved_next = gui_sfnt_simple_glyph_path_sink_action_consumer_apply_step_next &continue_step
    saved_next = Continue next_item
        -> gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_consumer_item collection &next_item policy
        -> Result::Ok GuiSfntSimpleGlyphPathSinkActionConsumerApplyAdvance::Continue next_consumer_item
    saved_next = EndContour
        -> Result::Ok GuiSfntSimpleGlyphPathSinkActionConsumerApplyAdvance::EndContour

terminal = Rejected reason
    -> Result::Ok GuiSfntSimpleGlyphPathSinkActionConsumerApplyAdvance::Rejected reason

terminal = EndContour
    -> Result::Ok GuiSfntSimpleGlyphPathSinkActionConsumerApplyAdvance::EndContour
```

この branch は original consumer item を要求せず、action payload を再読込・再解釈しない。policy reject は typed `Rejected reason` terminal として保持し、silent no-op や fallback へ変換しない。`EndContour` は successful terminal state であり、`Option::None` や `Result::Err` にしない。

consume-once helper は `gui_sfnt_simple_glyph_path_sink_action_consumer_item_apply state item` を exactly once 呼び、collection apply advance helper を exactly once 呼ぶ。`Result::Ok advance` の場合だけ `gui_sfnt_simple_glyph_path_sink_action_consumer_consume_step apply_step advance` へ exactly once 渡し、apply step と advance を捨てず typed consume step に束ねる。

F5aj は次を直接呼ばない。

```text
gui_sfnt_lookup_simple_glyph_path_sink_action_consumer_item_next
gui_sfnt_lookup_simple_glyph_path_sink_action_consumer_apply_advance
gui_sfnt_lookup_simple_glyph_path_sink_action_consumer_item_consume_once
gui_sfnt_lookup_simple_glyph_path_sink_action_consumer_item
gui_sfnt_lookup_simple_glyph_path_sink_action_step_item
gui_sfnt_lookup_simple_glyph_path_sink_action_step
gui_sfnt_lookup_simple_glyph_path_sink_step
gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_step_item
gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_step
gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_step
gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_contour_step
gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_event_at
gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_event_kind_at
gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_event_kind_pair
gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_event_pair
gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_pair
gui_sfnt_simple_glyph_outline_point_stream_item_collection_curve_segment
vec::
push
payload direct match / original item reinterpretation
sink traversal / real sink mutation
render / raster / platform / host APIs
```

### SFNT simple glyph outline point stream item collection path sink action start consumer

F5ak は collection-backed action stream の contour start boundary である。F5aj が既存 consumer item から 1 step 進める境界であるのに対し、F5ak は collection が保持する glyph authority から first item、first consumer item、first consume step、first consume summary を作る。caller supplied glyph は受け取らない。collection-backed API で外部 glyph を受け取ると forged cursor を作れるため、glyph は必ず `collection_capacity -> capacity.glyph` から読む。authority sequence は `collection_capacity -> capacity.glyph -> start_cursor -> F5ag action step -> F5ah step item` である。

```text
gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_start_item:
    collection &GuiSfntSimpleGlyphOutlinePointStreamItemCollection
    contour_index i32
    policy &GuiSfntSimpleGlyphPathSinkPolicy
    -> Result GuiSfntSimpleGlyphPathSinkActionStepItem GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathContourStepError

gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_start_consumer_item:
    collection &GuiSfntSimpleGlyphOutlinePointStreamItemCollection
    contour_index i32
    policy &GuiSfntSimpleGlyphPathSinkPolicy
    -> Result GuiSfntSimpleGlyphPathSinkActionConsumerItem GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathContourStepError

gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_start_consume_once:
    collection &GuiSfntSimpleGlyphOutlinePointStreamItemCollection
    state GuiSfntSimpleGlyphPathSinkActionApplyState
    contour_index i32
    policy &GuiSfntSimpleGlyphPathSinkPolicy
    -> Result GuiSfntSimpleGlyphPathSinkActionConsumerConsumeStep GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathContourStepError

gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_start_consume_summary:
    collection &GuiSfntSimpleGlyphOutlinePointStreamItemCollection
    state GuiSfntSimpleGlyphPathSinkActionApplyState
    contour_index i32
    policy &GuiSfntSimpleGlyphPathSinkPolicy
    -> Result GuiSfntSimpleGlyphPathSinkActionConsumerConsumeSummary GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathContourStepError
```

start item helper は次の順序を守る。

```text
capacity = gui_sfnt_simple_glyph_outline_point_stream_item_collection_capacity collection
glyph = gui_sfnt_simple_glyph_outline_storage_capacity_glyph &capacity
start_cursor = gui_sfnt_simple_glyph_path_sink_action_start_cursor glyph contour_index
start_step = gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_step collection start_cursor policy
item = gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_step_item collection &start_step policy
```

この helper だけが F5ag action step と F5ah action step item を直接呼ぶ。F5ag は cursor glyph と collection capacity glyph の一致を F5ae で検査するため、F5ak の start cursor は collection capacity glyph から作る必要がある。

start consumer item helper は `gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_start_item collection contour_index policy` を exactly once 呼び、成功時だけ `gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_consumer_item collection &item policy` を exactly once 呼ぶ。

start consume-once helper は `gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_start_consumer_item collection contour_index policy` を exactly once 呼び、成功時だけ `gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_consumer_item_consume_once collection state &consumer_item policy` を exactly once 呼ぶ。

start consume summary helper は `gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_start_consume_once collection state contour_index policy` を exactly once 呼び、成功時だけ `gui_sfnt_simple_glyph_path_sink_action_consumer_consume_summary_from_step &consume_step` を exactly once 呼ぶ。summary projection は失敗しないため、新しい error domain は追加しない。

F5ak は次を直接呼ばない。

```text
gui_sfnt_lookup_simple_glyph_path_sink_action_start_item
gui_sfnt_lookup_simple_glyph_path_sink_action_start_consumer_item
gui_sfnt_lookup_simple_glyph_path_sink_action_start_consume_once
gui_sfnt_lookup_simple_glyph_path_sink_action_start_consume_summary
gui_sfnt_lookup_simple_glyph_path_sink_action_consumer_item_consume_once
gui_sfnt_lookup_simple_glyph_path_sink_action_consumer_item_next
gui_sfnt_lookup_simple_glyph_path_sink_action_consumer_consume_summary_advance_once
caller supplied glyph
lower F5 helper from higher F5ak helper
summary advance / summary drain
vec::
push
sink traversal / real sink mutation
render / raster / platform / host APIs
```

### SFNT simple glyph outline point stream item collection path sink action consume summary drain

F5al は F5ak の collection-backed start consume summary と F5aj の consume-once をつなぎ、collection-backed action consumer を explicit budget 内で domain terminal まで進める boundary である。F4aq の byte-backed drain と同じ terminal contract を使うが、byte-backed glyph lookup へ戻らない。これは outline allocation、sink mutation、renderer、rasterizer、platform API を持たない。

```text
gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_consumer_consume_summary_advance_once:
    collection &GuiSfntSimpleGlyphOutlinePointStreamItemCollection
    summary &GuiSfntSimpleGlyphPathSinkActionConsumerConsumeSummary
    policy &GuiSfntSimpleGlyphPathSinkPolicy
    -> Result GuiSfntSimpleGlyphPathSinkActionConsumerConsumeSummaryAdvance GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathContourStepError

gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_consumer_consume_summary_drain_budget:
    collection &GuiSfntSimpleGlyphOutlinePointStreamItemCollection
    summary &GuiSfntSimpleGlyphPathSinkActionConsumerConsumeSummary
    policy &GuiSfntSimpleGlyphPathSinkPolicy
    remaining_steps i32
    -> Result GuiSfntSimpleGlyphPathSinkActionConsumerConsumeSummaryDrain GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathContourStepError

gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_start_consume_summary_drain_budget:
    collection &GuiSfntSimpleGlyphOutlinePointStreamItemCollection
    state GuiSfntSimpleGlyphPathSinkActionApplyState
    contour_index i32
    policy &GuiSfntSimpleGlyphPathSinkPolicy
    remaining_steps i32
    -> Result GuiSfntSimpleGlyphPathSinkActionConsumerConsumeSummaryDrain GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathContourStepError
```

advance-once helper は `gui_sfnt_simple_glyph_path_sink_action_consumer_consume_summary_state summary` を 1 回だけ読み、続いて `gui_sfnt_simple_glyph_path_sink_action_consumer_consume_summary_terminal summary` を 1 回だけ読む。`Continue item` の場合だけ F5aj `gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_consumer_item_consume_once collection state &item policy` を 1 回だけ呼ぶ。成功時だけ `gui_sfnt_simple_glyph_path_sink_action_consumer_consume_summary_from_step &consume_step` を 1 回だけ呼び、新しい summary を `Continue` として返す。`Rejected` と `EndContour` は parse error ではなく `Result::Ok` の domain terminal として返す。

drain helper は terminal-before-budget の順序を守り、budget 判定より先に `summary_terminal` を 1 回だけ読む。`Rejected reason` と `EndContour` は budget を消費せず、current summary と一緒に `Result::Ok` で返す。`Continue` かつ `remaining_steps <= 0` は `StepBudgetExhausted current_summary` を返す。`Continue` かつ `remaining_steps > 0` の場合だけ F5al advance-once を 1 回だけ呼び、`Result::Err error` はそのまま伝播する。advance-once が `Continue next_summary` を返した場合は `remaining_steps - 1` で同じ drain helper へ再帰する。advance-once が保守上 `Rejected` または `EndContour` を返した場合は、advance-once に渡した current summary を drain result に入れる。

start drain helper は F5ak `gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_start_consume_summary collection state contour_index policy` を 1 回だけ呼び、成功時だけ F5al drain helper へ 1 回渡す。start drain helper は F5al advance-once、F5aj consume-once、F5ak の lower start helper、F4 byte-backed helper を直接呼ばない。

F5al は次を直接呼ばない。

```text
gui_sfnt_lookup_simple_glyph_path_sink_action*
gui_sfnt_glyf_*_with_tables
gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_event*
gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_contour_step
gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_step
gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_step
gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_step_item
F5ak lower start helpers from start drain helper
F5aj consume-once from start drain helper
F5al advance-once from start drain helper
action payload direct match
vec::
push
sink traversal / real sink mutation
render / raster / platform / host APIs
font fallback
```

### SFNT simple glyph outline point stream item collection path sink action drain outcome

F5am は F5al の collection-backed start drain result を、同じ collection の capacity と一緒に後続 outline / path owner 境界へ渡すための value-only boundary である。F5am は owner allocation、path command push、sink mutation、rasterizer、renderer、platform API、host text API、font fallback を持たない。

F5am の public API は start drain から outcome までを同じ呼び出しで行う helper だけである。drain result と collection capacity を任意に組み合わせる public projection API は提供しない。private projection は、public start outcome helper が F5al start drain に成功した直後の drain value だけを capacity 付き outcome に写すための内部 helper である。

```text
GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionDrainSummary:
    capacity GuiSfntSimpleGlyphOutlineStorageCapacity
    summary GuiSfntSimpleGlyphPathSinkActionConsumerConsumeSummary

GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionDrainRejected:
    capacity GuiSfntSimpleGlyphOutlineStorageCapacity
    rejected GuiSfntSimpleGlyphPathSinkActionConsumerConsumeSummaryRejected

GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionDrainOutcome:
    EndContour GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionDrainSummary
    Rejected GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionDrainRejected
    StepBudgetExhausted GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionDrainSummary

gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_start_consume_summary_drain_outcome_budget:
    collection &GuiSfntSimpleGlyphOutlinePointStreamItemCollection
    state GuiSfntSimpleGlyphPathSinkActionApplyState
    contour_index i32
    policy &GuiSfntSimpleGlyphPathSinkPolicy
    remaining_steps i32
    -> Result GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionDrainOutcome GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathContourStepError
```

public start outcome helper は F5al `gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_start_consume_summary_drain_budget collection state contour_index policy remaining_steps` を 1 回だけ呼ぶ。`Result::Err error` はそのまま返す。`Result::Ok drain` の場合だけ private projection を 1 回だけ呼び、private projection は `gui_sfnt_simple_glyph_outline_point_stream_item_collection_capacity collection` を 1 回だけ読んで、`EndContour`、`Rejected`、`StepBudgetExhausted` を capacity 付き outcome へ写す。

`Rejected` は string や fallback state に変換しない。既存の `GuiSfntSimpleGlyphPathSinkActionConsumerConsumeSummaryRejected` を capacity と一緒に保持し、後続 boundary が enum `match` で拒否理由と停止 summary を扱えるようにする。`StepBudgetExhausted` も成功ではなく追加 work slice が必要な typed terminal として扱う。

F5am は次を直接呼ばない。

```text
F5al advance-once
F5al drain helper from private projection
F5ak lower start helpers
F5aj consume-once
F4 byte-backed lookup helper
lower collection path event / contour / step helpers
byte-backed table helper
Vec / push
path command owner allocation
sink traversal / real sink mutation
render / raster / platform / host APIs
font fallback
public forged collection/drain pairing API
```

### SFNT simple glyph outline point stream item collection path sink action storage owner

F5an は F5am の capacity 付き drain outcome を authority として、`EndContour` の場合だけ F5b outline storage allocation へ進む owner-taking boundary である。F5an は collection、drain result、byte-backed table、path sink、renderer、platform API を直接受け取らない。caller が別 collection と別 drain result を組み合わせて owner allocation へ進める public API は提供しない。

```text
GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionStorageOwner:
    storage GuiSfntSimpleGlyphOutlineStorage
    summary GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionDrainSummary

GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionStorageAllocError:
    summary GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionDrainSummary
    alloc_error GuiSfntSimpleGlyphOutlineStorageAllocError

GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionStorageTerminal:
    Allocated GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionStorageOwner
    Rejected GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionDrainRejected
    StepBudgetExhausted GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionDrainSummary

gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_drain_outcome_alloc_storage_owner:
    outcome GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionDrainOutcome
    limit &GuiSfntSimpleGlyphOutlineStorageLimit
    -> Result GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionStorageTerminal GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionStorageAllocError
```

`EndContour drain_summary` では `gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_drain_summary_capacity &drain_summary` を 1 回だけ呼び、得た capacity で `gui_sfnt_simple_glyph_outline_storage_alloc &capacity limit` を 1 回だけ呼ぶ。allocation 成功時は `Allocated StorageOwner` を返し、allocation 失敗時だけ `StorageAllocError` を `Result::Err` で返す。

`Rejected drain_rejected` と `StepBudgetExhausted drain_summary` は typed terminal であり、storage allocation failure ではない。そのため `Result::Ok StorageTerminal::Rejected drain_rejected` または `Result::Ok StorageTerminal::StepBudgetExhausted drain_summary` として caller へ返す。これらの branch では storage owner を作らず、F5b allocation も呼ばない。

`StorageOwner` と `StorageTerminal` は owner を含むため `Clone` / `Copy` を実装しない。`StorageAllocError` は owner を含まず、F5am drain summary と F5b allocation error を caller が診断や回復に使える typed payload として保持する。

F5an は次を直接呼ばない。

```text
F5al start / advance / drain helper
F5ak lower start helpers
F5aj consume-once
F4 byte-backed lookup helper
lower collection path event / contour / step helpers
byte-backed table helper
Vec / push
slot population
path command owner fill
sink traversal / real sink mutation
render / raster / platform / host APIs
font fallback
```

### SFNT simple glyph outline point stream item collection path sink action contour endpoint start

F5ao は F5an の storage terminal を authority として、`Allocated StorageOwner` の場合だけ F5d contour endpoint region cursor start へ進む owner-recovery boundary である。F5ao は endpoint slot population、byte-backed endpoint read、path sink traversal、renderer、platform API を直接呼ばない。

F5an の `StorageOwner` は public constructor を持つため、F5ao は forged owner を fail-closed に扱う。cursor start より前に summary capacity と owner 内 storage の trusted capacity を非消費で比較し、一致しない場合は original owner を保持した `ContourEndpointStartError` を返す。

```text
gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_storage_owner_storage_capacity:
    owner &GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionStorageOwner
    -> GuiSfntSimpleGlyphOutlineStorageCapacity

GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionContourEndpointStartOwner:
    storage GuiSfntSimpleGlyphOutlineStorage
    summary GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionDrainSummary
    cursor GuiSfntSimpleGlyphOutlineScalarRegionCursor
    previous_endpoint Option i32

GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionContourEndpointStartErrorKind:
    StorageSummaryCapacityMismatch
    CursorStartFailed

GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionContourEndpointStartError:
    owner GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionStorageOwner
    kind GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionContourEndpointStartErrorKind
    cursor_error Option StdErrorKind

GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionContourEndpointStartTerminal:
    Started GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionContourEndpointStartOwner
    Rejected GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionDrainRejected
    StepBudgetExhausted GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionDrainSummary

gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_storage_terminal_start_contour_endpoint:
    terminal GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionStorageTerminal
    -> Result GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionContourEndpointStartTerminal GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionContourEndpointStartError
```

`storage_owner_storage_capacity` は owner を消費しない。implementation は `field::get_ref owner "storage"` で borrowed storage を得て、既存の `gui_sfnt_simple_glyph_outline_storage_capacity storage` を呼ぶ。`gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_storage_owner_storage owner` は consuming accessor なので、capacity mismatch や cursor start failure の前には呼ばない。

`Allocated owner` branch では、summary capacity と borrowed storage capacity の glyph、contour count、point count、edge count、path command pair count、path command count が一致することを先に検査する。不一致なら `StorageSummaryCapacityMismatch` を `Result::Err` で返し、error payload が original owner を保持する。

capacity が一致した後だけ、F5d `gui_sfnt_simple_glyph_outline_scalar_region_cursor_try_from_capacity &capacity GuiSfntSimpleGlyphOutlineScalarRegion::ContourEndpoint` を 1 回だけ呼ぶ。cursor start が失敗した場合は `CursorStartFailed` と cursor error を保持した `Result::Err` を返し、original owner を失わない。

cursor start が成功した場合だけ、F5an の consuming storage accessor を 1 回だけ呼び、`previous_endpoint = none` を持つ `Started ContourEndpointStartOwner` を返す。`Rejected` と `StepBudgetExhausted` は typed terminal として `Result::Ok` で通過し、capacity match、storage capacity read、cursor start、storage consume を行わない。

`ContourEndpointStartOwner`、`ContourEndpointStartError`、`ContourEndpointStartTerminal` は owner を含むため `Clone` / `Copy` を実装しない。`ContourEndpointStartErrorKind` は owner を含まないため `Clone` / `Copy` を実装してよい。

F5ao は次を直接呼ばない。

```text
F5al start / advance / drain helper
F5ak lower start helpers
F5aj consume-once
F4 byte-backed lookup helper
lower collection path event / contour / step helpers
byte-backed table helper
Vec / push
endpoint push
point / curve / path command population
sink traversal / real sink mutation
render / raster / platform / host APIs
font fallback
```

### SFNT simple glyph outline point stream item collection path sink action contour endpoint push

F5ap は F5ao の contour endpoint start terminal を authority として、`Started StartOwner` の場合だけ F5e typed contour endpoint push へ進む owner-recovery boundary である。F5ap は endpoint slot を 1 件だけ受け取り、iteration、byte-backed endpoint read、path sink traversal、renderer、platform API を直接呼ばない。

```text
GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionContourEndpointPushOwner:
    storage GuiSfntSimpleGlyphOutlineStorage
    summary GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionDrainSummary
    cursor GuiSfntSimpleGlyphOutlineScalarRegionCursor
    previous_endpoint Option i32

GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionContourEndpointPushError:
    owner GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionContourEndpointStartOwner
    endpoint GuiSfntSimpleGlyphContourEndpointSlot
    push_error_kind GuiSfntSimpleGlyphContourEndpointPushErrorKind
    region_error_kind Option GuiSfntSimpleGlyphOutlineRegionPushErrorKind
    storage_push_error_kind Option StdErrorKind

GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionContourEndpointPushTerminal:
    Pushed GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionContourEndpointPushOwner
    Rejected GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionDrainRejected
    StepBudgetExhausted GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionDrainSummary

gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_contour_endpoint_start_terminal_push_endpoint:
    terminal GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionContourEndpointStartTerminal
    endpoint GuiSfntSimpleGlyphContourEndpointSlot
    -> Result GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionContourEndpointPushTerminal GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionContourEndpointPushError
```

`Started owner` branch では、owner を消費する前に summary、cursor、previous endpoint を borrow-copy する。その後で `gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_contour_endpoint_start_owner_storage owner` を 1 回だけ呼び、F5e `gui_sfnt_simple_glyph_outline_storage_push_contour_endpoint storage cursor endpoint previous_endpoint` を 1 回だけ呼ぶ。

F5e push が成功した場合は、F5e の returned storage、returned cursor、returned previous endpoint を使う。previous endpoint は `some next_previous_endpoint_value` に包み、`Pushed ContourEndpointPushOwner` を返す。

F5e push が失敗した場合は、lower metadata を storage 回収より前に読む。

```text
gui_sfnt_simple_glyph_contour_endpoint_push_error_kind &push_error
gui_sfnt_simple_glyph_contour_endpoint_push_error_region_error_kind &push_error
gui_sfnt_simple_glyph_contour_endpoint_push_error_push_error_kind &push_error
gui_sfnt_simple_glyph_contour_endpoint_push_error_storage push_error
```

returned storage と保存済みの summary、cursor、previous endpoint から `ContourEndpointStartOwner` を復元し、endpoint と lower metadata を持つ `ContourEndpointPushError` を `Result::Err` で返す。

`Rejected drain_rejected` と `StepBudgetExhausted drain_summary` は typed terminal であり、endpoint push failure ではない。そのため `Result::Ok ContourEndpointPushTerminal::Rejected drain_rejected` または `Result::Ok ContourEndpointPushTerminal::StepBudgetExhausted drain_summary` として caller へ返す。これらの branch では endpoint を読まず、F5e push、storage consume、owner/error construction を行わない。

`ContourEndpointPushOwner`、`ContourEndpointPushError`、`ContourEndpointPushTerminal` は owner を含むため `Clone` / `Copy` を実装しない。

F5ap は次を直接呼ばない。

```text
F5al start / advance / drain helper
F5ak lower start helpers
F5aj consume-once
F4 byte-backed lookup helper
byte-backed endpoint read / read-push helper
lower collection path event / contour / step helpers
path sink traversal / real sink mutation
point / curve / path command population
render / raster / platform / host APIs
font fallback
```

### SFNT simple glyph outline point stream item collection path sink action contour endpoint drain

F5aq は F5ap の `ContourEndpointPushOwner` を authority として、collection-backed contour span から残りの contour endpoint slot を bounded drain し、全 contour endpoint 完了後だけ PointX region cursor start へ進む owner-recovery boundary である。F5aq は PointX value push、byte-backed endpoint read、path sink traversal、renderer、platform API を直接呼ばない。

`ContourEndpointPushOwner` は public constructor を持つため、F5aq は owner を消費する前に authority を固定順で検査する。

```text
authority check order:
    summary capacity == owner storage capacity
    cursor well formed
    cursor region == ContourEndpoint
    cursor matches summary capacity ContourEndpoint region
    collection capacity == summary capacity
```

この順序より前に span lookup、PointX cursor start、storage consume、F5e push を行ってはいけない。各 authority failure は current `ContourEndpointPushOwner` を保持した typed error として返す。

```text
GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPointXStartOwner:
    storage GuiSfntSimpleGlyphOutlineStorage
    summary GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionDrainSummary
    cursor GuiSfntSimpleGlyphOutlineScalarRegionCursor

GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionContourEndpointDrainErrorKind:
    StorageSummaryCapacityMismatch
    CursorInvalid
    CursorRegionMismatch
    CursorCapacityMismatch
    CollectionSummaryCapacityMismatch
    EndpointSourceFailed
    EndpointPushFailed
    PointXCursorStartFailed

GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionContourEndpointDrainError:
    owner GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionContourEndpointPushOwner
    kind GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionContourEndpointDrainErrorKind
    contour_index i32
    source_error Option GuiSfntSimpleGlyphOutlinePointStreamItemCollectionContourSpanError
    endpoint Option GuiSfntSimpleGlyphContourEndpointSlot
    push_error_kind Option GuiSfntSimpleGlyphContourEndpointPushErrorKind
    region_error_kind Option GuiSfntSimpleGlyphOutlineRegionPushErrorKind
    storage_push_error_kind Option StdErrorKind
    cursor_error_kind Option StdErrorKind

GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionContourEndpointDrainTerminal:
    PointXStarted GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPointXStartOwner
    StepBudgetExhausted GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionContourEndpointPushOwner

gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_contour_endpoint_push_owner_drain_to_point_x_start_budget:
    collection &GuiSfntSimpleGlyphOutlinePointStreamItemCollection
    owner GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionContourEndpointPushOwner
    remaining_steps i32
    -> Result GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionContourEndpointDrainTerminal GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionContourEndpointDrainError
```

authority check 後だけ cursor の `next_index`、`start`、`end` を読む。`next_index == end` の場合だけ `gui_sfnt_simple_glyph_outline_scalar_region_cursor_try_from_capacity &capacity GuiSfntSimpleGlyphOutlineScalarRegion::PointX` で PointX cursor を開始する。成功した場合は storage を消費して `PointXStarted PointXStartOwner` を返す。失敗した場合は `PointXCursorStartFailed` と lower `StdErrorKind` を持つ owner-preserving error を返す。

`next_index < end` かつ `remaining_steps <= 0` の場合は、span lookup も mutation も行わず `StepBudgetExhausted ContourEndpointPushOwner` を返す。

`next_index < end` かつ `remaining_steps > 0` の場合、contour index は `next_index - start` である。endpoint source は `gui_sfnt_simple_glyph_outline_point_stream_item_collection_contour_span collection contour_index` だけである。span failure は lower `GuiSfntSimpleGlyphOutlinePointStreamItemCollectionContourSpanError` と current owner を保持した `EndpointSourceFailed` とする。span success は span の `end_point_index` から `GuiSfntSimpleGlyphContourEndpointSlot` を作る。

F5e push は internal push helper だけが呼ぶ。helper は summary、cursor、previous endpoint を borrow-copy してから storage を消費し、`gui_sfnt_simple_glyph_outline_storage_push_contour_endpoint storage cursor endpoint previous_endpoint` を 1 回だけ呼ぶ。F5e failure では lower metadata を storage 回収より前に読み、returned storage と保存済み summary、cursor、previous endpoint から `ContourEndpointPushOwner` を復元し、`EndpointPushFailed` を返す。

push success は F5e returned storage、returned cursor、returned previous endpoint だけから次の PushOwner を作り、`remaining_steps - 1` で drain を継続する。

`PointXStartOwner`、`ContourEndpointDrainError`、`ContourEndpointDrainTerminal` は owner を含むため `Clone` / `Copy` を実装しない。

F5aq は次を直接呼ばない。

```text
F4 byte-backed lookup helper
byte-backed endpoint read / read-push helper
F5al / F5ak / F5aj traversal helper
lower collection path event / contour / step helpers
path sink traversal / real sink mutation
PointX value push
point / curve / path command population
render / raster / platform / host APIs
font fallback
```

### SFNT simple glyph outline point stream item collection path sink action PointX drain

F5ar は F5aq の `PointXStartOwner` を authority として、collection-backed point stream item source から PointX region の scalar slot を bounded drain し、全 PointX slot 完了後だけ PointY region cursor start へ進む owner-recovery boundary である。F5ar は PointY value push、byte-backed coordinate reader、path sink traversal、renderer、platform API を直接呼ばない。

`PointXStartOwner` は public constructor を持つため、F5ar は owner を消費する前に authority を固定順で検査する。

```text
authority check order:
    summary capacity == owner storage capacity
    cursor well formed
    cursor region == PointX
    cursor matches summary capacity PointX region
    collection capacity == summary capacity
```

この順序より前に collection item read、PointX push、PointY cursor start、storage consume を行ってはいけない。各 authority failure は current `PointXStartOwner` を保持した typed error として返す。

```text
GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPointYStartOwner:
    storage GuiSfntSimpleGlyphOutlineStorage
    summary GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionDrainSummary
    cursor GuiSfntSimpleGlyphOutlineScalarRegionCursor

GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPointXDrainErrorKind:
    StorageSummaryCapacityMismatch
    CursorInvalid
    CursorRegionMismatch
    CursorCapacityMismatch
    CollectionSummaryCapacityMismatch
    PointSourceReadFailed
    PointSourceGlyphMismatch
    PointSourceIndexMismatch
    PointSourceKindMismatch
    PointXPushFailed
    PointYCursorStartFailed

GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPointXDrainError:
    owner GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPointXStartOwner
    kind GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPointXDrainErrorKind
    point_index i32
    read_error Option GuiSfntSimpleGlyphOutlinePointStreamItemCollectionReadError
    item Option GuiSfntSimpleGlyphOutlinePointStreamItem
    point Option GuiSfntSimpleGlyphPointXSlot
    push_error_kind Option GuiSfntSimpleGlyphPointXPushErrorKind
    region_error_kind Option GuiSfntSimpleGlyphOutlineRegionPushErrorKind
    storage_push_error_kind Option StdErrorKind
    cursor_error_kind Option StdErrorKind

GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPointXDrainTerminal:
    PointYStarted GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPointYStartOwner
    StepBudgetExhausted GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPointXStartOwner

gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_x_start_owner_drain_to_point_y_start_budget:
    collection &GuiSfntSimpleGlyphOutlinePointStreamItemCollection
    owner GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPointXStartOwner
    remaining_steps i32
    -> Result GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPointXDrainTerminal GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPointXDrainError
```

authority check 後だけ cursor の `next_index`、`start`、`end` を読む。`next_index == end` の場合だけ `gui_sfnt_simple_glyph_outline_scalar_region_cursor_try_from_capacity &capacity GuiSfntSimpleGlyphOutlineScalarRegion::PointY` で PointY cursor を開始する。成功した場合は storage を消費して `PointYStarted PointYStartOwner` を返す。失敗した場合は `PointYCursorStartFailed` と lower `StdErrorKind` を持つ owner-preserving error を返す。

`next_index < end` かつ `remaining_steps <= 0` の場合は、collection read も mutation も行わず `StepBudgetExhausted PointXStartOwner` を返す。

`next_index < end` かつ `remaining_steps > 0` の場合、logical point index は `next_index - start` である。PointX source は `gui_sfnt_simple_glyph_outline_point_stream_item_collection_read_item collection point_index` だけである。read failure は lower `GuiSfntSimpleGlyphOutlinePointStreamItemCollectionReadError` と current owner を保持した `PointSourceReadFailed` とする。

read success 後は、item payload が forged でないことを caller 側で再検査する。item point の glyph raw id は summary capacity glyph raw id と一致しなければならない。item point index は `point_index` と一致しなければならない。`gui_sfnt_simple_glyph_outline_point_stream_item_kind_matches_point &item` は true でなければならない。失敗した場合は `PointSourceGlyphMismatch`、`PointSourceIndexMismatch`、`PointSourceKindMismatch` として item を保持した typed error を返し、PointX push へ進まない。

PointX push は internal push helper だけが呼ぶ。helper は summary と cursor を borrow-copy してから storage を消費し、`gui_sfnt_simple_glyph_outline_storage_push_point_x storage cursor point` を 1 回だけ呼ぶ。PointX push failure では lower metadata を storage 回収より前に読む。

```text
read gui_sfnt_simple_glyph_point_x_push_error_kind &push_error
read gui_sfnt_simple_glyph_point_x_push_error_point &push_error
read gui_sfnt_simple_glyph_point_x_push_error_region_error_kind &push_error
read gui_sfnt_simple_glyph_point_x_push_error_push_error_kind &push_error
consume gui_sfnt_simple_glyph_point_x_push_error_storage push_error
```

returned storage と保存済み summary / cursor から `PointXStartOwner` を復元し、`PointXPushFailed` を返す。push success は F5g returned storage、returned cursor だけから次の PointXStartOwner を作り、`remaining_steps - 1` で drain を継続する。

`PointYStartOwner`、`PointXDrainError`、`PointXDrainTerminal` は owner を含むため `Clone` / `Copy` を実装しない。`PointXDrainErrorKind` は value enum なので `Clone` / `Copy` を実装してよい。

F5ar は次を直接呼ばない。

```text
F4 byte-backed lookup helper
byte-backed PointX read / read-push helper
byte-backed PointY read / read-push helper
F5al / F5ak / F5aj traversal helper
lower collection path event / contour / step helpers
path sink traversal / real sink mutation
PointY value push
point / curve / path command population
render / raster / platform / host APIs
font fallback
```

### SFNT simple glyph outline point stream item collection path sink action PointY drain

F5as は F5ar の `PointYStartOwner` を authority として、collection-backed point stream item source から PointY region の scalar slot を bounded drain し、全 PointY slot 完了後だけ Edge region cursor start へ進む owner-recovery boundary である。F5as は edge value population、path command population、byte-backed coordinate reader、path sink traversal、renderer、platform API を直接呼ばない。

`PointYStartOwner` は public constructor を持つため、F5as は owner を消費する前に authority を固定順で検査する。

```text
authority check order:
    summary capacity == owner storage capacity
    cursor well formed
    cursor region == PointY
    cursor matches summary capacity PointY region
    collection capacity == summary capacity
```

この順序より前に collection item read、PointY push、Edge cursor start、storage consume を行ってはいけない。各 authority failure は current `PointYStartOwner` を保持した typed error として返す。

```text
GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionEdgeStartOwner:
    storage GuiSfntSimpleGlyphOutlineStorage
    summary GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionDrainSummary
    cursor GuiSfntSimpleGlyphOutlineScalarRegionCursor

GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPointYDrainErrorKind:
    StorageSummaryCapacityMismatch
    CursorInvalid
    CursorRegionMismatch
    CursorCapacityMismatch
    CollectionSummaryCapacityMismatch
    PointSourceReadFailed
    PointSourceGlyphMismatch
    PointSourceIndexMismatch
    PointSourceKindMismatch
    PointYPushFailed
    EdgeCursorStartFailed

GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPointYDrainError:
    owner GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPointYStartOwner
    kind GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPointYDrainErrorKind
    point_index i32
    read_error Option GuiSfntSimpleGlyphOutlinePointStreamItemCollectionReadError
    item Option GuiSfntSimpleGlyphOutlinePointStreamItem
    point Option GuiSfntSimpleGlyphPointYSlot
    push_error_kind Option GuiSfntSimpleGlyphPointYPushErrorKind
    region_error_kind Option GuiSfntSimpleGlyphOutlineRegionPushErrorKind
    storage_push_error_kind Option StdErrorKind
    cursor_error_kind Option StdErrorKind

GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPointYDrainTerminal:
    EdgeStarted GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionEdgeStartOwner
    StepBudgetExhausted GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPointYStartOwner

gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_y_start_owner_drain_to_edge_start_budget:
    collection &GuiSfntSimpleGlyphOutlinePointStreamItemCollection
    owner GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPointYStartOwner
    remaining_steps i32
    -> Result GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPointYDrainTerminal GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPointYDrainError
```

authority check 後だけ cursor の `next_index`、`start`、`end` を読む。`next_index == end` の場合だけ `gui_sfnt_simple_glyph_outline_scalar_region_cursor_try_from_capacity &capacity GuiSfntSimpleGlyphOutlineScalarRegion::Edge` で Edge cursor を開始する。成功した場合は storage を消費して `EdgeStarted EdgeStartOwner` を返す。失敗した場合は `EdgeCursorStartFailed` と lower `StdErrorKind` を持つ owner-preserving error を返す。

`next_index < end` かつ `remaining_steps <= 0` の場合は、collection read も mutation も行わず `StepBudgetExhausted PointYStartOwner` を返す。

`next_index < end` かつ `remaining_steps > 0` の場合、logical point index は `next_index - start` である。PointY source は `gui_sfnt_simple_glyph_outline_point_stream_item_collection_read_item collection point_index` だけである。read failure は lower `GuiSfntSimpleGlyphOutlinePointStreamItemCollectionReadError` と current owner を保持した `PointSourceReadFailed` とする。

read success 後は、item payload が forged でないことを caller 側で再検査する。item point の glyph raw id は summary capacity glyph raw id と一致しなければならない。item point index は `point_index` と一致しなければならない。`gui_sfnt_simple_glyph_outline_point_stream_item_kind_matches_point &item` は true でなければならない。失敗した場合は `PointSourceGlyphMismatch`、`PointSourceIndexMismatch`、`PointSourceKindMismatch` として item を保持した typed error を返し、PointY push へ進まない。

PointY push は internal push helper だけが呼ぶ。helper は summary と cursor を borrow-copy してから storage を消費し、`gui_sfnt_simple_glyph_outline_storage_push_point_y storage cursor point` を 1 回だけ呼ぶ。PointY push failure では lower metadata を storage 回収より前に読む。

```text
read gui_sfnt_simple_glyph_point_y_push_error_kind &push_error
read gui_sfnt_simple_glyph_point_y_push_error_point &push_error
read gui_sfnt_simple_glyph_point_y_push_error_region_error_kind &push_error
read gui_sfnt_simple_glyph_point_y_push_error_push_error_kind &push_error
consume gui_sfnt_simple_glyph_point_y_push_error_storage push_error
```

returned storage と保存済み summary / cursor から `PointYStartOwner` を復元し、`PointYPushFailed` を返す。push success は F5i returned storage、returned cursor だけから次の PointYStartOwner を作り、`remaining_steps - 1` で drain を継続する。

`EdgeStartOwner`、`PointYDrainError`、`PointYDrainTerminal` は owner を含むため `Clone` / `Copy` を実装しない。`PointYDrainErrorKind` は value enum なので `Clone` / `Copy` を実装してよい。

F5as は次を直接呼ばない。

```text
F4 byte-backed lookup helper
byte-backed PointX read / read-push helper
byte-backed PointY read / read-push helper
F5al / F5ak / F5aj traversal helper
lower collection path event / contour / step helpers
path sink traversal / real sink mutation
PointX value push
edge value population
path command population
render / raster / platform / host APIs
font fallback
```

### SFNT simple glyph outline point stream item collection path sink action Edge drain

F5at は F5as の `EdgeStartOwner` を authority として、owner storage の endpoint marker と collection-backed contour span / contour edge source から Edge region の scalar slot を bounded drain し、全 Edge slot 完了後だけ PathCommandTag region cursor start へ進む owner-recovery boundary である。F5at は curve segment classification、path command tag population、byte-backed lookup、path sink traversal、renderer、platform API を直接呼ばない。

Edge region の slot contract は次である。

```text
slot index:
    global_edge_index == absolute start point index

stored scalar value:
    contour_index

derived local edge index:
    global_edge_index - span.start_point_index
```

local edge index は scalar として保存しない。PathCommandTag phase は edge slot の `global_edge_index` と保存済み `contour_index` から collection-backed source を再び検査し、local edge index を導出する。これにより Edge region は contour ownership だけを保持し、curve segment / path command の分類 authority を次 phase に残す。

`EdgeStartOwner` は public constructor を持つため、F5at は owner を消費する前に authority を固定順で検査する。

```text
authority check order:
    summary capacity == owner storage capacity
    cursor well formed
    cursor region == Edge
    cursor matches summary capacity Edge region
    collection capacity == summary capacity
```

この順序より前に endpoint marker read、collection contour span / contour edge source、Edge push、PathCommandTag cursor start、storage consume を行ってはいけない。`cursor matches summary capacity Edge region` は cursor の region / start / end が capacity と一致することを意味し、`next_index` を Edge region start に固定しない。`StepBudgetExhausted EdgeStartOwner` からの partial drain 再開を拒否してはいけない。

```text
GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionEdgeSlot:
    edge_index i32
    contour_index i32
    contour_edge_index i32
    next_contour_point_index i32

GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPathCommandTagStartOwner:
    storage GuiSfntSimpleGlyphOutlineStorage
    summary GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionDrainSummary
    cursor GuiSfntSimpleGlyphOutlineScalarRegionCursor

GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionEdgeDrainErrorKind:
    StorageSummaryCapacityMismatch
    CursorInvalid
    CursorRegionMismatch
    CursorCapacityMismatch
    CollectionSummaryCapacityMismatch
    EndpointMarkerReadFailed
    EndpointMarkerGlyphMismatch
    EndpointMarkerIndexMismatch
    ContourSpanSourceFailed
    ContourSpanInvariantMismatch
    ContourEdgeSourceFailed
    EdgeSourceContourMismatch
    EdgeSourceIndexMismatch
    EdgeSourceNextIndexMismatch
    EdgePushFailed
    PathCommandTagCursorStartFailed

GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionEdgeDrainError:
    owner GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionEdgeStartOwner
    kind GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionEdgeDrainErrorKind
    edge_index i32
    endpoint_error Option GuiSfntSimpleGlyphOutlinePointEndpointMarkerReadError
    span_error Option GuiSfntSimpleGlyphOutlinePointStreamItemCollectionContourSpanError
    span Option GuiSfntSimpleGlyphContourSpan
    edge_error Option GuiSfntSimpleGlyphOutlinePointStreamItemCollectionContourEdgeError
    edge Option GuiSfntSimpleGlyphContourEdge
    edge_slot Option GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionEdgeSlot
    scalar_value Option i32
    region_error_kind Option GuiSfntSimpleGlyphOutlineRegionPushErrorKind
    storage_push_error_kind Option StdErrorKind
    cursor_error_kind Option StdErrorKind

GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionEdgeDrainTerminal:
    PathCommandTagStarted GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPathCommandTagStartOwner
    StepBudgetExhausted GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionEdgeStartOwner

gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_edge_start_owner_drain_to_path_command_tag_start_budget:
    collection &GuiSfntSimpleGlyphOutlinePointStreamItemCollection
    owner GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionEdgeStartOwner
    remaining_steps i32
    -> Result GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionEdgeDrainTerminal GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionEdgeDrainError
```

authority check 後だけ cursor の `next_index`、`start`、`end` を読む。`next_index == end` の場合だけ `gui_sfnt_simple_glyph_outline_scalar_region_cursor_try_from_capacity &capacity GuiSfntSimpleGlyphOutlineScalarRegion::PathCommandTag` で PathCommandTag cursor を開始する。成功した場合は storage を消費して `PathCommandTagStarted PathCommandTagStartOwner` を返す。失敗した場合は `PathCommandTagCursorStartFailed` と lower `StdErrorKind` を持つ owner-preserving error を返す。

`next_index < end` かつ `remaining_steps <= 0` の場合は、endpoint marker read、collection source、mutation を行わず `StepBudgetExhausted EdgeStartOwner` を返す。

`next_index < end` かつ `remaining_steps > 0` の場合、global edge index は `next_index - start` である。F5at は private helper で `field::get_ref owner "storage"` から storage を borrow し、`gui_sfnt_simple_glyph_outline_storage_read_point_endpoint_marker storage edge_index` を呼ぶ。この helper は owner を消費しない。endpoint marker failure は lower `GuiSfntSimpleGlyphOutlinePointEndpointMarkerReadError` と current owner を保持した `EndpointMarkerReadFailed` とする。

endpoint marker success 後は marker payload が forged でないことを再検査する。marker glyph raw id は summary capacity glyph raw id と一致しなければならない。marker index は `edge_index` と一致しなければならない。失敗した場合は `EndpointMarkerGlyphMismatch`、`EndpointMarkerIndexMismatch` として typed error を返し、collection source へ進まない。

collection source は `gui_sfnt_simple_glyph_outline_point_stream_item_collection_contour_span collection contour_index` と `gui_sfnt_simple_glyph_outline_point_stream_item_collection_contour_edge collection contour_index contour_edge_index` だけである。curve segment source は F5at では呼ばない。

span success 後は次を検査する。

```text
span glyph == capacity glyph
span index == contour_index
0 <= span.start_point_index
span.start_point_index <= span.end_point_index
span.end_point_index < capacity.point_count
span.point_count == span.end_point_index - span.start_point_index + 1
span.start_point_index <= global_edge_index <= span.end_point_index
```

これらが成り立つ場合だけ `contour_edge_index = global_edge_index - span.start_point_index` を導出する。contour edge success 後は edge source の contour、local edge index、absolute start point index、wrap 後 next local index を再検査し、成功した場合だけ `EdgeSlot` を作る。

Edge push は internal push helper だけが呼ぶ。helper は summary と cursor を borrow-copy してから storage を消費し、`gui_sfnt_simple_glyph_outline_storage_push_region_scalar storage cursor scalar_value` を 1 回だけ呼ぶ。Edge push failure では lower metadata を storage 回収より前に読む。

```text
read gui_sfnt_simple_glyph_outline_region_push_error_kind &push_error
read gui_sfnt_simple_glyph_outline_region_push_error_scalar_value &push_error
read gui_sfnt_simple_glyph_outline_region_push_error_push_error_kind &push_error
consume gui_sfnt_simple_glyph_outline_region_push_error_storage push_error
```

returned storage と保存済み summary / cursor から `EdgeStartOwner` を復元し、`EdgePushFailed` を返す。push success は F5d returned storage、returned cursor だけから次の EdgeStartOwner を作り、`remaining_steps - 1` で drain を継続する。

`PathCommandTagStartOwner`、`EdgeDrainError`、`EdgeDrainTerminal` は owner を含むため `Clone` / `Copy` を実装しない。`EdgeSlot` と `EdgeDrainErrorKind` は value-only なので `Clone` / `Copy` を実装してよい。

F5at は次を直接呼ばない。

```text
F4 byte-backed lookup helper
byte-backed PointX read / read-push helper
byte-backed PointY read / read-push helper
F5al / F5ak / F5aj traversal helper
lower collection path event / contour step helpers
path sink traversal / real sink mutation
curve segment source
path command tag population
render / raster / platform / host APIs
font fallback
```

### SFNT simple glyph outline point stream item collection path sink action PathCommandTag drain

F5au は F5at の `PathCommandTagStartOwner` を authority として、owner storage の Edge owner scalar と collection-backed path sink event kind source から PathCommandTag region の scalar slot を bounded drain し、全 PathCommandTag slot 完了後だけ complete owner へ進む owner-recovery boundary である。F5au は byte-backed lookup、古い path sink traversal、renderer、platform API、font fallback へ戻らない。

PathCommandTag region の slot contract は次である。

```text
logical path command index:
    cursor.next_index - cursor.start

edge index:
    logical path command index / 2

event slot:
    logical path command index % 2
    0 => First
    1 => Second

stored scalar value:
    MoveTo        1
    LineTo        2
    QuadraticTo   3
    SkipNoSegment 4
```

`SkipNoSegment` の reason は scalar へ保存しない。後続の path command value / stream boundary は同じ collection-backed event kind source から reason を再導出する。これにより scalar region は描画 command の payload storage ではなく、command value construction の前段階で使う stable tag storage に留まる。

`PathCommandTagStartOwner` は public constructor を持つため、F5au は owner を消費する前に authority を固定順で検査する。

```text
authority check order:
    summary capacity == owner storage capacity
    cursor well formed
    cursor region == PathCommandTag
    cursor matches summary capacity PathCommandTag region
    collection capacity == summary capacity
```

この順序より前に Edge owner scalar read、collection contour span / event kind source、PathCommandTag push、complete owner transition、storage consume を行ってはいけない。`cursor matches summary capacity PathCommandTag region` は cursor の region / start / end が capacity と一致することを意味し、`next_index` を PathCommandTag region start に固定しない。`StepBudgetExhausted PathCommandTagStartOwner` からの partial drain 再開を拒否してはいけない。

```text
GuiSfntSimpleGlyphPathCommandTag:
    MoveTo
    LineTo
    QuadraticTo
    SkipNoSegment

GuiSfntSimpleGlyphOutlineEdgeOwnerMarker:
    glyph GuiGlyphId
    edge_index i32
    contour_index i32

GuiSfntSimpleGlyphOutlineEdgeOwnerReadErrorKind:
    StorageCapacityInvalid
    ScalarSlotCountMismatch
    ScalarStorageCapacityMismatch
    EdgeIndexOutOfRange
    EdgeOwnerNotReady
    EdgeOwnerSlotMissing
    EdgeOwnerContourOutOfRange

GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPathCommandTagSlot:
    path_command_index i32
    edge_index i32
    contour_index i32
    contour_edge_index i32
    event_slot GuiSfntSimpleGlyphPathSinkEventSlot
    tag GuiSfntSimpleGlyphPathCommandTag

GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPathCommandTagCompleteOwner:
    storage GuiSfntSimpleGlyphOutlineStorage
    summary GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionDrainSummary

GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPathCommandTagDrainErrorKind:
    StorageSummaryCapacityMismatch
    CursorInvalid
    CursorRegionMismatch
    CursorCapacityMismatch
    CollectionSummaryCapacityMismatch
    PathCommandIndexInvalid
    EventSlotOrdinalInvalid
    EdgeOwnerReadFailed
    EdgeOwnerGlyphMismatch
    EdgeOwnerIndexMismatch
    ContourSpanSourceFailed
    ContourSpanInvariantMismatch
    EventKindSourceFailed
    TagPushFailed

GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPathCommandTagDrainTerminal:
    PathCommandTagCompleted GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPathCommandTagCompleteOwner
    StepBudgetExhausted GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPathCommandTagStartOwner

gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_start_owner_drain_to_complete_budget:
    collection &GuiSfntSimpleGlyphOutlinePointStreamItemCollection
    owner GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPathCommandTagStartOwner
    remaining_steps i32
    -> Result GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPathCommandTagDrainTerminal GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPathCommandTagDrainError
```

authority check 後だけ cursor の `next_index`、`start`、`end` を読む。`next_index == end` の場合だけ storage を消費して `PathCommandTagCompleted PathCommandTagCompleteOwner` を返す。`next_index < end` かつ `remaining_steps <= 0` の場合は、Edge owner scalar read、collection source、mutation を行わず `StepBudgetExhausted PathCommandTagStartOwner` を返す。

`next_index < end` かつ `remaining_steps > 0` の場合、logical path command index は `next_index - start` である。F5au は absolute cursor `next_index` を command index として使わない。logical index から `edge_index = div_s path_command_index 2` と `event_slot_ordinal = rem_s path_command_index 2` を導出し、ordinal は `0 => First`、`1 => Second` だけを許す。

F5au は private helper で `field::get_ref owner "storage"` から storage を borrow し、`gui_sfnt_simple_glyph_outline_storage_read_edge_owner storage edge_index` を呼ぶ。この helper は owner を消費しない。read helper は storage capacity、scalar slot count、scalar storage capacity、edge index range、Edge slot presence、stored contour index range を検査する。edge owner success 後も marker glyph raw id と edge index が summary capacity / requested edge と一致することを再検査する。

collection source は `gui_sfnt_simple_glyph_outline_point_stream_item_collection_contour_span collection contour_index` と `gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_event_kind_at collection contour_index contour_edge_index event_slot` だけである。old sink traversal や byte-backed lookup は呼ばない。

span success 後は次を検査する。

```text
span glyph == capacity glyph
span index == contour_index
0 <= span.start_point_index
span.start_point_index <= span.end_point_index
span.end_point_index < capacity.point_count
span.point_count == span.end_point_index - span.start_point_index + 1
span.start_point_index <= global edge_index <= span.end_point_index
```

これらが成り立つ場合だけ `contour_edge_index = edge_index - span.start_point_index` を導出し、event kind source へ進む。event kind success 後は `GuiSfntSimpleGlyphPathCommandTag` へ写し、`gui_sfnt_simple_glyph_path_command_tag_scalar_value` で stable scalar に変換する。

PathCommandTag push は internal push helper だけが呼ぶ。helper は summary と cursor を borrow-copy してから storage を消費し、`gui_sfnt_simple_glyph_outline_storage_push_region_scalar storage cursor scalar_value` を 1 回だけ呼ぶ。Tag push failure では lower metadata を storage 回収より前に読む。

```text
read gui_sfnt_simple_glyph_outline_region_push_error_kind &push_error
read gui_sfnt_simple_glyph_outline_region_push_error_scalar_value &push_error
read gui_sfnt_simple_glyph_outline_region_push_error_push_error_kind &push_error
consume gui_sfnt_simple_glyph_outline_region_push_error_storage push_error
```

returned storage と保存済み summary / cursor から `PathCommandTagStartOwner` を復元し、`TagPushFailed` を返す。push success は F5d returned storage、returned cursor だけから次の PathCommandTagStartOwner を作り、`remaining_steps - 1` で drain を継続する。

`PathCommandTagCompleteOwner`、`PathCommandTagDrainError`、`PathCommandTagDrainTerminal` は owner を含むため `Clone` / `Copy` を実装しない。`PathCommandTagSlot`、`PathCommandTagDrainErrorKind`、`GuiSfntSimpleGlyphPathCommandTag`、`GuiSfntSimpleGlyphOutlineEdgeOwnerMarker`、`GuiSfntSimpleGlyphOutlineEdgeOwnerReadError` は value-only なので `Clone` / `Copy` を実装してよい。

F5au は次を直接呼ばない。

```text
F4 byte-backed lookup helper
byte-backed PointX / PointY read helper
F5al / F5ak / F5aj traversal helper
old path sink action consumer / traversal helper
path command pair construction
path command stream construction
path sink mutation
render / raster / platform / host APIs
font fallback
```

### SFNT simple glyph outline point stream item collection path command value lookup

F5av は F5au の `PathCommandTagCompleteOwner` を authority として、PathCommandTag scalar と collection-backed path sink event source を照合し、1 logical path command index に対応する `GuiSfntSimpleGlyphPathCommand` payload を read-only に返す境界である。これは path command stream construction ではなく、raster / render / platform API へも進まない。

F5av の最小 contract は次である。

```text
input:
    collection &GuiSfntSimpleGlyphOutlinePointStreamItemCollection
    owner &GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPathCommandTagCompleteOwner
    path_command_index i32

output:
    Result PathCommandValue PathCommandValueError
```

`PathCommandTagCompleteOwner` は storage owner を含むが、F5av public lookup は owner を borrow するだけである。成功時も失敗時も storage は消費されない。storage mutation、`Vec` allocation、sink mutation、full stream construction は行わない。

authority check order は次である。

```text
authority check order:
    summary capacity from complete owner
    owner storage capacity without consuming complete owner
    summary capacity == owner storage capacity
    collection capacity == summary capacity
    0 <= path_command_index < capacity.path_command_count
```

authority check が終わる前に PathCommandTag scalar、Edge owner scalar、collection span、source event を読んではいけない。

logical mapping は F5au と同じである。

```text
edge_index = div_s path_command_index 2
event_slot_ordinal = rem_s path_command_index 2
0 => First
1 => Second
```

storage-level PathCommandTag read helper は次の typed error を返す。

```text
GuiSfntSimpleGlyphOutlinePathCommandTagReadErrorKind:
    StorageCapacityInvalid
    ScalarSlotCountMismatch
    ScalarStorageCapacityMismatch
    PathCommandIndexOutOfRange
    PathCommandTagNotReady
    PathCommandTagSlotMissing
    PathCommandTagScalarUnknown
```

unknown scalar は `MoveTo` などへ推測変換しない。`PathCommandTagScalarUnknown` と observed `Option i32` scalar を返す。

F5av の value / error は次である。

```text
GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPathCommandValue:
    path_command_index i32
    edge_index i32
    contour_index i32
    contour_edge_index i32
    event_slot GuiSfntSimpleGlyphPathSinkEventSlot
    stored_tag GuiSfntSimpleGlyphPathCommandTag
    source_tag GuiSfntSimpleGlyphPathCommandTag
    command GuiSfntSimpleGlyphPathCommand

GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPathCommandValueErrorKind:
    StorageSummaryCapacityMismatch
    CollectionSummaryCapacityMismatch
    PathCommandIndexInvalid
    EventSlotOrdinalInvalid
    PathCommandTagReadFailed
    EdgeOwnerReadFailed
    EdgeOwnerGlyphMismatch
    EdgeOwnerIndexMismatch
    ContourSpanSourceFailed
    ContourSpanInvariantMismatch
    EventSourceFailed
    TagMismatch
```

`PathCommandValueError` は owner を含まない value-only error でよい。これは public lookup が owner を消費しないためである。error は storage tag read error、stored tag、Edge owner read error、Edge owner marker、span error、span、event error、source event、source tag を `Option` で保持し、fallback や string parsing なしに失敗地点を `match` できる形にする。

payload 復元は次の順序で行う。

```text
read stored PathCommandTag scalar from complete owner storage
read Edge owner scalar from complete owner storage
validate edge owner glyph == capacity glyph
validate edge owner index == edge_index
read collection contour span for edge owner contour_index
validate span glyph/index/range/count and edge containment
contour_edge_index = edge_index - span.start_point_index
read collection path sink event at contour_index contour_edge_index event_slot exactly once
derive source tag from source event
require stored tag == source tag
return command payload from source event
```

`SkipNoSegment` reason は PathCommandTag scalar からは得られないため、必ず source event payload から再導出する。stored tag と source tag が一致しない場合は `TagMismatch` を返し、別の tag や no-op へ fallback してはいけない。

F5av は次を直接呼ばない。

```text
F4 byte-backed lookup helper
metadata parser
table helper
old path sink action consumer / traversal helper
path command stream construction
storage mutation
Vec allocation / push
render / raster / platform / host APIs
font fallback
```

### SFNT simple glyph outline point stream item collection path command stream cursor

F5aw は F5av の `PathCommandValue` lookup を順序付きに読むための bounded cursor / stream preparation 境界である。これは full stream object construction ではなく、`Vec` に command を蓄積しない。raster / render / platform API にも進まない。

F5aw の最小 contract は次である。

```text
cursor create input:
    collection &GuiSfntSimpleGlyphOutlinePointStreamItemCollection
    owner &PathCommandTagCompleteOwner
    start_index i32

cursor create output:
    Result PathCommandStreamCursor PathCommandStreamCursorError

step input:
    collection &GuiSfntSimpleGlyphOutlinePointStreamItemCollection
    owner &PathCommandTagCompleteOwner
    cursor PathCommandStreamCursor

step output:
    Result PathCommandStreamStep PathCommandStreamStepError

drain input:
    collection &GuiSfntSimpleGlyphOutlinePointStreamItemCollection
    owner &PathCommandTagCompleteOwner
    cursor PathCommandStreamCursor
    remaining_steps i32

drain output:
    Result PathCommandStreamDrainTerminal PathCommandStreamStepError
```

`PathCommandStreamCursor` は value-only であり、storage owner を含まない。

```text
PathCommandStreamCursor:
    next_index i32
    end_index i32
```

cursor create の authority check order は次である。

```text
summary capacity from complete owner
owner storage capacity without consuming complete owner
summary capacity == owner storage capacity
collection capacity == summary capacity
capacity shape is valid
0 <= start_index <= capacity.path_command_count
end_index = capacity.path_command_count
```

`start_index == path_command_count` は完了済み cursor として許可する。これは empty stream fallback ではなく、既に全 command を読んだ位置を表す。capacity shape 自体は既存 F5a contract に従い、`point_count <= 0` や `path_command_count != point_count * 2` は typed error にする。

step は explicit enum を返す。

```text
PathCommandStreamStep:
    Emitted PathCommandValue PathCommandStreamCursor
    Completed PathCommandStreamCursor
```

`Completed` は dummy `PathCommandValue` を持たない。step の順序は次である。

```text
validate collection / owner / cursor authority
if cursor.next_index >= cursor.end_index:
    return Completed cursor
else:
    call F5av PathCommandValue lookup exactly once with cursor.next_index
    return Emitted value advanced_cursor
```

bounded drain は explicit terminal を返す。

```text
PathCommandStreamDrainTerminal:
    Completed PathCommandStreamCursor emitted_count
    StepBudgetExhausted PathCommandStreamCursor emitted_count
```

drain は `remaining_steps <= 0` の場合、step helper も F5av lookup も呼ばず `StepBudgetExhausted cursor 0` を返す。budget がある場合は F5aw step helper だけを呼ぶ。drain から F5av lookup を直接呼んではいけない。

F5aw は次を直接呼ばない。

```text
F4 byte-backed lookup helper
metadata parser
table helper
old path sink action consumer / traversal helper
F5av lookup from drain function
storage mutation
Vec allocation / push
path object materialization
render / raster / platform / host APIs
font fallback
```

### SFNT simple glyph outline point stream item collection path command stream prepare

F5ax は F5aw の `PathCommandStreamStep` を authority として、path command stream を後続 command sink / raster mask / render2d command emission へ渡す前の prepare summary に畳む境界である。これは real sink ではなく、path object construction でもない。`Vec` に command を蓄積せず、raster / render / platform API にも進まない。

F5ax の最小 contract は次である。

```text
prepare summary:
    total_count i32
    move_to_count i32
    line_to_count i32
    quadratic_to_count i32
    skip_no_segment_count i32
    last_path_command_index i32

prepare step input:
    collection &GuiSfntSimpleGlyphOutlinePointStreamItemCollection
    owner &PathCommandTagCompleteOwner
    summary PathCommandStreamPrepareSummary
    cursor PathCommandStreamCursor

prepare step output:
    Result PathCommandStreamPrepareStep PathCommandStreamPrepareStepError

prepare drain input:
    collection &GuiSfntSimpleGlyphOutlinePointStreamItemCollection
    owner &PathCommandTagCompleteOwner
    summary PathCommandStreamPrepareSummary
    cursor PathCommandStreamCursor
    remaining_steps i32

prepare drain resume input:
    collection &GuiSfntSimpleGlyphOutlinePointStreamItemCollection
    owner &PathCommandTagCompleteOwner
    previous PathCommandStreamPrepareDrainTerminal
    remaining_steps i32

prepare drain output:
    Result PathCommandStreamPrepareDrainTerminal PathCommandStreamPrepareStepError
```

`PathCommandStreamPrepareSummary` は value-only であり、storage owner や collection reference を含まない。initial summary はすべての count を `0`、`last_path_command_index` を `-1` とする。

1 command を summary へ反映する action は explicit enum とする。

```text
PathCommandStreamPrepareAction:
    CountedMoveTo
    CountedLineTo
    CountedQuadraticTo
    CountedSkipNoSegment
```

summary update は `PathCommandValue` の command payload を 1 回だけ読み、`GuiSfntSimpleGlyphPathCommand` を `match` して、次のうち 1 つだけを increment する。

```text
MoveTo        -> move_to_count
LineTo        -> line_to_count
QuadraticTo   -> quadratic_to_count
SkipNoSegment -> skip_no_segment_count
```

同時に `total_count` を 1 増やし、`last_path_command_index` を `PathCommandValue.path_command_index` に更新する。`PathCommandValue` の field を直接読む範囲を広げず、public accessor を通す。

prepare step は explicit enum を返す。

```text
PathCommandStreamPrepareStep:
    Prepared PathCommandStreamPrepareAction PathCommandStreamPrepareSummary PathCommandStreamCursor
    Completed PathCommandStreamPrepareSummary PathCommandStreamCursor
```

`Completed` は dummy `PathCommandValue` や dummy action を持たない。step の順序は次である。

```text
call F5aw PathCommandStreamStep exactly once
if F5aw returns Err:
    return PrepareStepError with current summary and cursor
if F5aw returns Completed cursor:
    return Completed summary cursor
if F5aw returns Emitted value next_cursor:
    update summary from value
    return Prepared action updated_summary next_cursor
```

F5ax step は F5av lookup を直接呼ばない。command acquisition は必ず F5aw step helper だけを通す。

bounded prepare drain は explicit terminal を返す。

```text
PathCommandStreamPrepareDrainTerminal:
    Completed PathCommandStreamPrepareSummary PathCommandStreamCursor emitted_count
    StepBudgetExhausted PathCommandStreamPrepareSummary PathCommandStreamCursor emitted_count
```

`prepare_drain_budget` は点列と格納領域を借用する。`summary` と `cursor` を指定した場合は、今回の発行件数を 0 から数える。`remaining_steps` が 0 以下のときは `StepBudgetExhausted summary cursor 0` を返す。各反復で F5ax の準備処理だけを 1 回呼び出す。命令の準備が成功したときに限り、発行件数を 1 増やす。終端の確認には別に 1 回を要する。

再開時は同じ点列と格納領域を指定し、`summary` と `cursor` の位置に前回の `PathCommandStreamPrepareDrainTerminal` を渡す。`StepBudgetExhausted` は準備済みの集計、次の命令番号、累積発行件数を保持する。`remaining_steps` が 0 以下でもこの情報は維持する。`Completed` を渡すと、同じ完了結果を返す。呼出しの間に点列や格納領域を変更すると、集計と後続の命令が異なる入力に由来するため、先頭から集計し直す必要がある。

中断時の発行件数が負の場合、または次の命令番号を超える場合は `InvalidEmittedCount` を返す。`step_error` は空である。下位の読取りに失敗した場合は `StreamStepFailed` と下位のエラーを返す。F5ay は完了時の累積発行件数と集計の総数を照合する。開始時点の集計値から発行件数を推定しない。

F5ax は次を直接呼ばない。

```text
F4 byte-backed lookup helper
metadata parser
table helper
old path sink action consumer / traversal helper
F5av lookup
F5aw step helper from prepare drain
storage mutation
Vec allocation / push
path object materialization
render / raster / platform / host APIs
font fallback
```

### SFNT simple glyph outline point stream item collection path command stream sink plan

F5ay は F5ax の completed prepare drain terminal を authority として、後続の explicit command sink / raster mask writer が必要とする容量だけを value-only plan として固定する境界である。これは real sink、path object construction、rasterization、render2d command emission ではない。

F5ay の入力は `PathCommandStreamPrepareSummary` 単体ではない。`StepBudgetExhausted` の partial summary が completed summary と同じ count shape を持つことがあるため、summary 単体を受け取る API は final sink / raster capacity plan の authority にならない。F5ay は必ず F5ax の drain terminal を受け取る。

```text
path command stream sink plan input:
    PathCommandStreamPrepareDrainTerminal

success authority:
    PrepareDrainTerminal.Completed summary cursor emitted_count

rejected terminal:
    PrepareDrainTerminal.StepBudgetExhausted summary cursor emitted_count
```

`StepBudgetExhausted` は `PrepareNotCompleted` error になる。silent no-op や partial plan へ変換してはいけない。

F5ay の plan は次を保持する。

```text
PathCommandStreamSinkPlan:
    total_count i32
    emitted_count i32
    draw_count i32
    move_to_count i32
    line_to_count i32
    quadratic_to_count i32
    skip_no_segment_count i32
    path_segment_capacity i32
    raster_edge_capacity i32
    last_path_command_index i32
```

capacity derivation:

```text
draw_count = line_to_count + quadratic_to_count
path_segment_capacity = move_to_count + line_to_count + quadratic_to_count
raster_edge_capacity = line_to_count + quadratic_to_count
prepared_count = path_segment_capacity + skip_no_segment_count
```

`SkipNoSegment` は source command として count するが、actual path segment capacity と raster edge capacity には入れない。これは no segment command が後続 mask edge を生成しないためである。

検査順は次である。

```text
1. terminal が Completed であることを確認する
2. total_count / move_to_count / line_to_count / quadratic_to_count / skip_no_segment_count / emitted_count が非負であることを確認する
3. total_count > 0 であることを確認する
4. last_path_command_index >= 0 であることを確認する
5. 直線と二次曲線の合計、移動を加えたパスの容量、線分を生成しない命令を加えた総数の順に、加算の上限を確認して求める
6. prepared_count == total_count を確認する
7. emitted_count == total_count を確認する
8. 直線と二次曲線の合計を draw_count と raster_edge_capacity の両方に格納する
```

overflow guard は `2147483647 - left` を先に計算し、`right` が残余を超える場合は `CountOverflow` を返す。raw `i32` addition の wraparound に依存してはいけない。

F5ay error は enum と typed context で表す。

```text
PathCommandStreamSinkPlanErrorKind:
    PrepareNotCompleted
    NegativeTotalCount
    NegativeMoveToCount
    NegativeLineToCount
    NegativeQuadraticToCount
    NegativeSkipNoSegmentCount
    NegativeEmittedCount
    NoCommandsPrepared
    LastPathCommandIndexInvalid
    CountOverflow
    PreparedCountMismatch
    EmittedCountMismatch
    DrawCountMismatch
```

公開済みの `SinkPlanErrorKind::DrawCountMismatch` は互換性のために保持する。F5ay で生成する計画では、描画数と辺の容量を同じ値から決定する。外部で構築した計画は両者を独立に指定できるため、F5az が確保前に各命令数から再計算し、不一致の場合には `SinkOwnerAllocErrorKind::DrawCountMismatch` を返す。

F5ay は次を直接呼ばない。

```text
F5ax prepare drain
F5ax prepare step
F5aw step helper
F5av lookup
F4 byte-backed lookup helper
metadata parser
table helper
old path sink action consumer / traversal helper
storage mutation
Vec allocation / push
path object materialization
render / raster / platform / host APIs
font fallback
```

### SFNT simple glyph outline point stream item collection path command stream sink owner

F5az は F5ay の completed path command stream sink plan を authority として、後続 explicit command sink writer と raster mask writer が使う scalar storage owner を確保する境界である。これは writer 本体、raster mask writer、rasterization、render2d command emission、platform present ではない。

F5az の入力は `PathCommandStreamSinkPlan` である。ただし `SinkPlan` は public value なので、F5az はそれを trusted value としてそのまま使わない。全 count、capacity、derived invariant を再検査してから allocation へ進む。

```text
path command stream sink owner input:
    PathCommandStreamSinkPlan

success:
    SinkOwner plan capacity path_sink_scalars raster_mask_scalars

failure:
    SinkOwnerAllocError kind plan capacity storage_error
```

F5az の capacity は次を保持する。

```text
PathCommandStreamSinkOwnerCapacity:
    path_sink_scalar_capacity i32
    raster_mask_scalar_capacity i32
    path_segment_capacity i32
    raster_edge_capacity i32
```

scalar capacity derivation:

```text
path_sink_scalar_capacity =
    move_to_count * 3
    + line_to_count * 3
    + quadratic_to_count * 5

raster_mask_scalar_capacity =
    line_to_count * 5
    + quadratic_to_count * 7
```

`SkipNoSegment` は source command として `total_count` / `prepared_count` に入るが、path sink scalar capacity と raster mask scalar capacity には入らない。`SkipNoSegment` だけで構成された completed plan は、`path_sink_scalar_capacity = 0` かつ `raster_mask_scalar_capacity = 0` の valid owner allocation として扱う。これを silent no-op や `NoCommandsPrepared` に変換してはいけない。

検査順は次である。

```text
1. total_count / emitted_count / draw_count / move_to_count / line_to_count / quadratic_to_count / skip_no_segment_count / path_segment_capacity / raster_edge_capacity が非負であることを確認する
2. total_count > 0 であることを確認する
3. last_path_command_index >= 0 であることを確認する
4. move + line + quadratic を checked add で計算し、path_segment_capacity と一致することを確認する
5. path_segment_capacity + skip_no_segment_count を checked add で計算し、total_count と一致することを確認する
6. emitted_count == total_count を確認する
7. line + quadratic を checked add で計算し、raster_edge_capacity と一致することを確認する
8. draw_count == raster_edge_capacity を確認する
9. path sink scalar capacity と raster mask scalar capacity を checked multiply / checked add で計算する
10. path sink scalar Vec を確保する
11. raster mask scalar Vec を確保する
```

overflow guard は addition と multiplication の両方に必要である。

```text
checked add:
    remaining = 2147483647 - left
    if right > remaining:
        CountOverflow

checked multiply:
    max_factor_count = 2147483647 / factor
    if count > max_factor_count:
        CountOverflow
```

F5az error は enum と typed context で表す。coarse `InvalidPlan` は使わない。

```text
PathCommandStreamSinkOwnerAllocErrorKind:
    NegativeTotalCount
    NegativeEmittedCount
    NegativeMoveToCount
    NegativeLineToCount
    NegativeQuadraticToCount
    NegativeSkipNoSegmentCount
    NegativePathSegmentCapacity
    NegativeRasterEdgeCapacity
    NegativeDrawCount
    LastPathCommandIndexInvalid
    NoCommandsPrepared
    PathSegmentCapacityMismatch
    RasterEdgeCapacityMismatch
    PreparedCountMismatch
    EmittedCountMismatch
    DrawCountMismatch
    CountOverflow
    PathSinkScalarStorageAllocFailed
    RasterMaskScalarStorageAllocFailed
```

```text
PathCommandStreamSinkOwnerAllocError:
    kind PathCommandStreamSinkOwnerAllocErrorKind
    plan PathCommandStreamSinkPlan
    capacity Option PathCommandStreamSinkOwnerCapacity
    storage_error Option StdErrorKind
```

validation / overflow failure では `capacity = None`、`storage_error = None` とする。Vec allocation failure では `capacity = Some derived_capacity`、`storage_error = Some lower_std_error` とする。

raster mask scalar Vec の allocation に失敗した場合、すでに得た path sink scalar Vec owner を必ず 1 回だけ `vec::free` してから error を返す。path sink scalar Vec の allocation に失敗した場合は、まだ解放すべき owner が存在しないため `vec::free` を呼ばない。

F5az は次を直接呼ばない。

```text
F5ax prepare drain / step
F5aw path command stream step
F5av path command value lookup
F4 byte-backed lookup helper
metadata parser
table helper
old path sink action consumer / traversal helper
Vec push
path object materialization
rasterization
render / platform / host APIs
font fallback
```

### SFNT simple glyph outline point stream item collection path command stream sink writer

F5ba は F5az の `SinkOwner` を authority とし、F5aw の `PathCommandValue` を path sink scalar Vec へ書き込む real writer 境界である。これは raster mask writer、path object materialization、rasterization、render2d command emission、platform present ではない。

F5ba は `PathCommandValue` を入力にする。byte-backed lookup、F5av lookup、F5aw stream step、old path sink traversal へ戻って command を再取得しない。ただし `PathCommandValue` は public value なので、writer は push 前に内部整合を再検査する。

```text
writer start input:
    SinkOwner

writer start success:
    WriterOwner owner progress

writer push input:
    WriterOwner
    PathCommandValue

writer push success:
    WrittenMoveTo WriterOwner
    WrittenLineTo WriterOwner
    WrittenQuadraticTo WriterOwner
    SkippedNoSegment WriterOwner
```

`WriterOwner` は F5az owner と進行状況を保持する。

```text
PathCommandStreamSinkWriterOwner:
    owner SinkOwner
    written_count i32
    path_sink_scalar_count i32
    move_to_count i32
    line_to_count i32
    quadratic_to_count i32
    skip_no_segment_count i32
    last_path_command_index i32
```

`WriterOwner` と writer step / error は Vec owner を含むため `Clone` / `Copy` を実装しない。

writer start の検査順は次である。

```text
1. owner plan を読む
2. capacity_from_plan で plan を再検査し derived capacity を得る
3. stored capacity と derived capacity が一致することを確認する
4. path sink Vec cap が path_sink_scalar_capacity と一致することを確認する
5. raster mask Vec cap が raster_mask_scalar_capacity と一致することを確認する
6. path sink Vec len が 0 であることを確認する
7. raster mask Vec len が 0 であることを確認する
8. progress を all zero、last_path_command_index = -1 として開始する
```

writer push 前の再検査は次である。

```text
1. F5az plan / capacity を再検査する
2. stored capacity と derived capacity が一致することを確認する
3. path / raster Vec cap が capacity と一致することを確認する
4. path sink Vec len == path_sink_scalar_count を確認する
5. raster mask Vec len == 0 を確認する
6. progress count が非負で plan count 内にあることを確認する
7. move_to_count + line_to_count + quadratic_to_count + skip_no_segment_count == written_count を確認する
8. value.path_command_index == written_count を確認する
9. value.path_command_index < plan.total_count を確認する
10. value.stored_tag == value.source_tag を確認する
11. command payload から導いた tag が stored_tag / source_tag と一致することを確認する
12. command kind ごとの remaining count と path sink scalar remaining capacity を確認する
```

kind 別 progress count は、合計検査の前に個別に検査する。negative count や plan 上限超過は `MoveToProgressInvalid`、`LineToProgressInvalid`、`QuadraticToProgressInvalid`、`SkipNoSegmentProgressInvalid` の typed error として返す。

path sink scalar format は F5au の stable tag scalar を使う。

```text
MoveTo:
    tag = 1
    x2
    y2

LineTo:
    tag = 2
    x2
    y2

QuadraticTo:
    tag = 3
    control_x2
    control_y2
    end_x2
    end_y2

SkipNoSegment:
    no scalar
```

`SkipNoSegment` は explicit step として `written_count`、`skip_no_segment_count`、`last_path_command_index` だけを進める。tag scalar も座標 scalar も書かない。

`sink_writer_owner_push_value_continue` は 1 件の検査と記録を行い、更新後の所有者を返す。`sink_writer_owner_push_value` は同じ操作を 1 回呼び出し、成功時に検査済みの種別と所有者を `WriterStep` にまとめる。どちらの形式でも、失敗時は回収可能な所有者と失敗理由をそのまま返す。

push 成功時の progress 更新は固定である。

```text
written_count += 1
path_sink_scalar_count += scalar_width
matching_command_count += 1
last_path_command_index = value.path_command_index
```

multi scalar command の途中で `vec::push` が失敗した場合、F5ba は Vec rollback を行わない。error payload は部分 append 済み Vec を含む writer owner を返す。ただし progress は進めない。この owner は cleanup / diagnostic only であり、通常の push continuation は `path_sink_scalars_len == path_sink_scalar_count` 再検査で拒否される。

push failure では必ず lower error kind を先に読み、その後 Vec を回収する。

```text
vec::error_kind &error
vec::into_owner error
reconstruct SinkOwner
reconstruct WriterOwner
```

F5ba は次を直接呼ばない。

```text
F5av path command value lookup
F5aw stream step / drain
byte-backed lookup helper
old path sink action traversal
raster mask writer
path object materialization
rasterization
render / platform / host APIs
font fallback
```

### SFNT simple glyph outline point stream item collection raster mask writer

F5bb は F5ba の completed path command stream sink writer owner を authority とし、`LineTo` と `QuadraticTo` だけを raster mask scalar Vec へ書き込む内部 writer 境界である。これは glyph mask rasterization、path object materialization、render2d command emission、platform present ではない。

F5bb の writer owner は transition-only の内部型であり、public に forge できる owner として公開しない。current point は raster edge start point の authority になるため、public constructor、`Clone`、`Copy` を持たせない。owner は start、push transition、push failure recovery だけが生成する。

writer start の入力は F5ba writer owner である。F5bb は start 時に F5ba が完全に path sink scalar stream を書き終えていることを再検査する。

```text
start validation order:
    1. inner F5az owner plan を読む
    2. capacity_from_plan で plan を再検査する
    3. stored capacity と derived capacity の一致を確認する
    4. path sink Vec cap == path_sink_scalar_capacity
    5. raster mask Vec cap == raster_mask_scalar_capacity
    6. path sink Vec len == path_sink_scalar_capacity
    7. raster mask Vec len == 0
    8. F5ba written_count == plan.total_count
    9. F5ba path_sink_scalar_count == path_sink_scalar_capacity
    10. F5ba kind counts == plan kind counts
    11. F5ba last_path_command_index == plan.last_path_command_index
```

writer push の入力は F5bb owner と F5aw `PathCommandValue` である。`PathCommandValue` は public value なので、stored tag、source tag、command payload tag は push ごとに再検査する。

```text
raster mask scalar format:

LineTo:
    tag = 2
    start_x2
    start_y2
    end_x2
    end_y2

QuadraticTo:
    tag = 3
    start_x2
    start_y2
    control_x2
    control_y2
    end_x2
    end_y2

MoveTo:
    no scalar
    current point を更新する

SkipNoSegment:
    no scalar
    current point を変更しない
```

`tag = 2` と `tag = 3` は F5au の stable path command tag scalar であり、writer は `gui_sfnt_simple_glyph_path_command_tag_scalar_value` を通して書く。独自の magic number や backend-specific tag を使わない。

F5bb は progress count を kind ごとに保持し、合計検査の前に個別に非負 / plan 上限を検査する。

```text
RasterMaskWriterOwner:
    inner F5ba WriterOwner
    written_count
    raster_mask_scalar_count
    move_to_count
    line_to_count
    quadratic_to_count
    skip_no_segment_count
    last_path_command_index
    has_current_point
    current_x2
    current_y2
```

`MoveTo` と `SkipNoSegment` はどちらも scalar を出さないが、同じ no-mask count にまとめてはいけない。forged progress が `MoveTo` 超過を `SkipNoSegment` 分で隠せるため、必ず separate count として扱う。

`LineTo` と `QuadraticTo` は current point がない状態では `CurrentPointMissing` として失敗する。fallback の原点、直前 command 推測、silent skip は禁止する。

multi scalar command の途中で `vec::push` が失敗した場合、F5bb は Vec rollback を行わない。error payload は部分 append 済み Vec を含む writer owner を返すが、raster progress は進めない。この owner は cleanup / diagnostic only であり、次の push は `raster_mask_scalars_len == raster_mask_scalar_count` 再検査で拒否される。

F5bb は次を直接呼ばない。

```text
F5av path command value lookup
F5aw stream step / drain
byte-backed lookup helper
old path sink action traversal
path object materialization
rasterization
render / platform / host APIs
font fallback
```

### SFNT simple glyph outline point stream item collection raster edge owner

F5bc は F5bb の completed raster mask writer owner を authority として、raster mask scalar Vec を typed raster edge Vec へ変換する内部 owner 境界である。これは scan conversion、coverage mask construction、2D render command emission、platform present ではない。

F5bc は `GuiSfntSimpleGlyphRasterLineEdge`、`GuiSfntSimpleGlyphRasterQuadraticEdge`、`GuiSfntSimpleGlyphRasterEdge` を value-only edge representation とする。これらは scalar だけを持つので `Clone` / `Copy` を許す。ただし `RasterEdgeDrainOwner` と completed `RasterEdgeOwner` は Vec owner と F5bb writer owner を保持するため、module-private struct とし、public constructor、`Clone`、`Copy` を持たせない。

F5bc の start は次の順序で検査する。

```text
F5az capacity derivation
stored capacity equality
path sink scalar capacity equality
raster mask scalar capacity equality
path sink scalar len equality
raster mask scalar len equality
inner F5ba written_count equals plan.total_count
inner F5ba path_sink_scalar_count equals capacity.path_sink_scalar_capacity
inner F5ba kind counts equal plan kind counts
inner F5ba last index equals plan.last_path_command_index
outer F5bb written_count equals plan.total_count
outer F5bb raster_mask_scalar_count equals capacity.raster_mask_scalar_capacity
outer F5bb kind counts equal plan kind counts
outer F5bb last index equals plan.last_path_command_index
expected edge capacity equals line_to_count + quadratic_to_count
typed edge Vec allocation with capacity.raster_edge_capacity
```

start error は original F5bb writer を必ず保持し、caller は `raster_edge_start_error_writer` で writer を回収して F5bb free へ渡せる。allocation failure は lower storage error を `Option StdErrorKind` として保持する。silent no-op や default empty owner は使わない。

scalar read は F5bb writer を消費しない private helper とする。negative index、out of range、storage length mismatch、storage capacity mismatch、`vec::get` の `None` はすべて typed error で返す。`vec::get None` は `ScalarSlotMissing` であり、0 や前回値への fallback は禁止する。

raster edge scalar record は次で固定する。

```text
Line edge:
    tag = 2
    start_x2
    start_y2
    end_x2
    end_y2

Quadratic edge:
    tag = 3
    start_x2
    start_y2
    control_x2
    control_y2
    end_x2
    end_y2
```

tag 1 と tag 4 は raster edge record ではないため `UnexpectedNonRasterTag` とする。未知 tag は `MalformedRasterMaskTag` とする。line record が 5 scalar 未満、quadratic record が 7 scalar 未満なら、範囲外 read の前に `LineRecordTruncated` / `QuadraticRecordTruncated` を返す。

budgeted drain は complete terminal を先に検査する。scalar stream が未完了で `remaining_steps <= 0` の場合は `StepBudgetExhausted` として drain owner を返す。1 step 成功後は hard progress guard を必ず通す。

```text
Line edge success:
    scalar_index += 5
    edge_count += 1
    line_edge_count += 1

Quadratic edge success:
    scalar_index += 7
    edge_count += 1
    quadratic_edge_count += 1
```

`vec::push` failure では lower `error_kind &e` を先に読み、その後 `into_owner e` で Vec owner を回収する。error は unchanged drain owner を保持し、caller は `raster_edge_drain_error_owner` で回収できる。

F5bc は次を呼ばない。

```text
byte-backed lookup helper
old path sink action traversal
scan conversion
coverage mask rasterization
render / platform / host APIs
font fallback
```

### SFNT simple glyph raster coverage mask writer owner

F5bd は F5bc の completed raster edge owner を authority として、scan conversion が後続 phase で書き込む coverage cell buffer を確保する内部 owner 境界である。ここでは edge を走査して pixel coverage を計算しない。2D render command、platform present、font fallback にも進まない。

coverage mask の寸法は edge owner から推測しない。caller は `RasterCoverageConfig` を渡し、F5bd はその config を検査して `RasterCoverageShape` に固定する。topology bounds、font size、writing mode、subpixel policy から config を作る boundary は別 phase とする。これにより、F5bd は forged config を受け取った場合でも panic や fallback をせず、typed error と owner recovery で返せる。

```text
RasterCoverageConfig:
    origin_x2
    origin_y2
    width_px
    height_px
    sample_scale
    max_cell_count

RasterCoverageShape:
    origin_x2
    origin_y2
    width_px
    height_px
    sample_scale
    coverage_max
    cell_count
```

config validation は次の順序で行う。

```text
width_px > 0
height_px > 0
sample_scale > 0
max_cell_count > 0
sample_scale * sample_scale does not overflow i32
width_px * height_px does not overflow i32
cell_count <= max_cell_count
completed edge owner count still matches its nested sink plan and capacity
typed edge Vec len equals edge_count
typed edge Vec cap equals capacity.raster_edge_capacity
coverage cell Vec allocation with capacity = cell_count
```

`coverage_max` は `sample_scale * sample_scale` である。coverage cell は `0 <= coverage <= coverage_max` の整数値で、初期実装では scalar coverage として i32 Vec に保持する。anti-aliased mask の packed byte / bit representation は後続最適化であり、この phase では ABI に固定しない。

F5bd owner は completed edge owner と coverage cell Vec を保持する module-private owner である。public constructor、`Clone`、`Copy` は持たせない。start error と push error は必ず owner を保持し、caller は recovery helper で owner を回収して free できる。

F5bd は新しい allocation boundary なので、F5bc completion をそのまま信頼しない。completed edge owner の count と nested plan/capacity を照合した後、typed edge Vec の `len == edge_count` と `cap == capacity.raster_edge_capacity` も検査する。不一致は `EdgeStorageLenMismatch` / `EdgeStorageCapacityMismatch` として返し、coverage cell Vec allocation へ進まない。

push は scan conversion ではない。後続 phase の scan converter が計算した 1 cell coverage を writer owner へ渡すための owner-preserving mutation boundary である。push は次を検査する。

```text
coverage cell Vec len == written_cell_count
coverage cell Vec cap == shape.cell_count
written_cell_count < shape.cell_count
coverage value >= 0
coverage value <= shape.coverage_max
vec::push failure returns the unchanged owner and rejected coverage value
```

completed owner は `written_cell_count == shape.cell_count` の場合だけ生成する。未完了 owner から empty completed mask を作ること、足りない cell を 0 で埋めること、overflow 時に小さい mask へ縮退することは禁止する。

F5bd は次を呼ばない。

```text
byte-backed lookup helper
old path sink action traversal
edge scan conversion
coverage computation
packed mask conversion
render / platform / host APIs
font fallback
```

### SFNT simple glyph raster coverage scan converter

F5be は F5bd の coverage mask writer owner を authority として、typed raster edge を even-odd rule で走査し、1 pixel cell ごとの coverage value を F5bd の `push_cell` boundary へ渡す内部 scan conversion 境界である。ここで初めて line / quadratic edge から coverage を計算する。ただし、この phase は packed mask conversion、color blend、2D render command、platform present、font fallback へ進まない。

scan conversion は再開可能な owner として表す。

```text
RasterCoverageScanConfig:
    quadratic_segment_count

RasterCoverageScanOwner:
    writer_owner
    scan_config
    cell_index
```

`quadratic_segment_count` は quadratic edge を deterministic line segment sequence として評価するための明示的な品質 policy である。値が 0 以下なら `InvalidQuadraticSegmentCount` を返す。quadratic edge を line edge として黙って扱うこと、未対応として 0 coverage にすること、platform text stack へ逃がすことは禁止する。

F5be は F5bd の shape を再検査する。`RasterCoverageShape` は private writer に入っているが、scan conversion は `%`、`/`、sample loop、coverage range を使う新しい trust boundary なので、F5bd の検査結果をそのまま仮定しない。

```text
width_px > 0
height_px > 0
sample_scale > 0
coverage_max == sample_scale * sample_scale
cell_count == width_px * height_px
```

不一致は `ShapeInvalid` 系の typed error として writer owner を保持したまま返す。shape invariant が通る前に cell coordinate math、edge scan、`push_cell` へ進んではならない。

coverage は `shape.sample_scale * shape.sample_scale` 個の subpixel sample を数える。cell `cell_index` は `cell_x = cell_index % width_px`、`cell_y = cell_index / width_px` に分解する。sample coordinate は edge coordinate と同じ doubled-coordinate を `sample_scale` 倍した整数空間で扱う。

```text
sample_x = (origin_x2 + cell_x * 2) * sample_scale + (sample_x_index * 2 + 1)
sample_y = (origin_y2 + cell_y * 2) * sample_scale + (sample_y_index * 2 + 1)
edge_x = edge_x2 * sample_scale
edge_y = edge_y2 * sample_scale
```

line crossing は `y0 > sample_y` と `y1 > sample_y` が異なる場合だけ評価する。交点比較は i64 の cross product で行い、除算や float を使わない。`dy > 0` の場合は左辺 `<` 右辺、`dy < 0` の場合は左辺 `>` 右辺で crossing とする。quadratic edge は `quadratic_segment_count` による t 分割で line segment に変換し、各 segment を同じ crossing helper へ渡す。

```text
if inside by odd crossing count:
    coverage += 1
else:
    coverage unchanged
```

F5be は `cell_index == shape.cell_count` を complete 条件とする。complete 時は F5bd の writer completion を呼び、exactly full mask だけを `CoverageScanCompleted` として返す。`StepBudgetExhausted` は error ではなく「caller が今回与えた time slice を使い切った」typed terminal である。silent success、zero-fill completion、partial mask completion は禁止する。

drain / step は complete 判定より前に `0 <= cell_index <= shape.cell_count` を検査する。`cell_index < 0` と `cell_index > shape.cell_count` は owner-bearing typed error であり、`StepBudgetExhausted` や completed mask へ変換しない。

F5be は次を呼ばない。

```text
byte-backed lookup helper
old path sink action traversal
zero-fill fallback
packed mask conversion
render / platform / host APIs
font fallback
```

### SFNT simple glyph raster packed mask owner

F5bf は F5be の completed coverage mask owner を authority として、raw coverage cell を normalized alpha cell へ変換する内部 owner 境界である。この phase は coverage cell を alpha cell に正規化するだけで、render2d command、pixel buffer、platform present、font fallback には進まない。

packed mask config は value-only である。

```text
RasterPackedMaskConfig:
    alpha_max
```

`alpha_max <= 0` は `InvalidAlphaMax` として拒否する。coverage owner の shape は新しい trust boundary として再検査する。

```text
width_px > 0
height_px > 0
sample_scale > 0
coverage_max == sample_scale * sample_scale
cell_count == width_px * height_px
coverage_owner.cell_count == shape.cell_count
coverage_owner.cells.len == shape.cell_count
coverage_owner.cells.cap == shape.cell_count
coverage_max * alpha_max does not overflow i32
```

F5bf の transition owner は module-private で、completed coverage owner、alpha cell Vec、config、cell_index を保持する。completed packed mask owner は raw coverage cells を保持しない。completion 時に raw coverage cells を解放し、edge owner と shape と alpha cells だけを completed packed mask owner に移す。

```text
PackedMaskPackOwner:
    coverage_owner
    alpha_cells
    config
    cell_index

PackedMaskOwner:
    edge_owner
    shape
    alpha_cells
    cell_count
    alpha_max
```

drain / step / completion は、budget、raw cell read、alpha push、completion より前に pack owner invariant を検査する。

```text
cell_index >= 0
shape invariant is valid
cell_index <= shape.cell_count
alpha_cells.len == cell_index
alpha_cells.cap == shape.cell_count
coverage_owner.cell_count == shape.cell_count
coverage_owner.cells.len == shape.cell_count
coverage_owner.cells.cap == shape.cell_count
```

この検査により、`vec::push` 失敗時に Vec が部分的に進んだ場合でも、回収された owner をそのまま通常継続できるとは扱わない。回収 owner は cleanup / diagnostic のために返され、次に処理へ戻す場合も invariant を通過したときだけ進める。

1 step は raw coverage cell を 1 個読み、range を検査して alpha に変換する。

```text
0 <= coverage <= shape.coverage_max
coverage * alpha_max does not overflow i32
alpha = coverage * alpha_max / shape.coverage_max
push alpha
cell_index += 1
```

`StepBudgetExhausted` は successful terminal だが completed mask ではない。`PackedMaskCompleted` は `cell_index == shape.cell_count` かつ alpha cell Vec が exact length/capacity のときだけ返す。partial completion、zero-fill、best-effort completion は禁止する。

F5bf は次を呼ばない。

```text
byte-backed lookup helper
old path sink action traversal
zero-fill fallback
render2d command
DrawTarget / RenderTarget
platform / host APIs
font fallback
```

### SFNT simple glyph render fill alpha mask boundary

F5bg は F5bf の completed packed alpha mask owner を authority として、2D renderer に渡す直前の fill alpha mask owner へ所有権を移す境界である。この phase は `RenderCommand` を発行せず、pixel buffer を作らず、DrawTarget / RenderTarget / platform / host API に接続しない。目的は、normalized alpha cells を保持したまま、描画位置、fill paint、blend mode を 1 つの owner にまとめることである。

F5bg は full `GuiGlyphPaint` を受け取らない。F5bf の alpha mask は glyph fill coverage であり、stroke、shadow、full paint をこの境界で受けると、それらを無視する危険がある。そのため F5bg の config は fill paint と blend mode だけを持つ。

```text
RenderFillAlphaMaskConfig:
    origin
    fill_paint
    blend
```

config は value-only で `Clone` / `Copy` を許可する。owner は module-private で `Clone` / `Copy` を実装しない。

```text
RenderFillAlphaMaskOwner:
    edge_owner
    shape
    alpha_cells
    cell_count
    alpha_max
    origin
    fill_paint
    blend
```

start は packed owner を消費する前に必ず次を再検査する。

```text
shape.width_px > 0
shape.height_px > 0
shape.sample_scale > 0
shape.coverage_max == shape.sample_scale * shape.sample_scale
shape.cell_count == shape.width_px * shape.height_px
packed_owner.alpha_max > 0
packed_owner.cell_count == shape.cell_count
packed_owner.alpha_cells.len == shape.cell_count
packed_owner.alpha_cells.cap == shape.cell_count
```

検査に失敗した場合は start error が original packed owner と config を保持する。caller は packed owner を回収して free するか、diagnostic に使える。success の場合は packed owner の edge owner、shape、alpha cell Vec、cell count、alpha max をそのまま移し、config の origin、fill paint、blend をそのまま completed owner に保持する。これは buffer copy でも command emission でもない。

F5bg は次を呼ばない。

```text
byte-backed lookup helper
old path sink action traversal
zero-fill fallback
RenderCommand emission
DrawTarget / RenderTarget
platform / host APIs
font fallback
stroke / shadow binding
```

### SFNT simple glyph render glyph paint binding boundary

F5bh は F5bg の fill alpha mask owner start を authority とし、full `GuiGlyphPaint` を受ける最初の境界である。ただし、この phase は stroke rasterization、shadow rasterization、2D compositor、`RenderCommand` emission へは進まない。現在の alpha mask は fill coverage だけを表すため、受理できる paint は `fill = Some paint`、`stroke = None`、`shadows = NoShadow` のみである。

F5bh は unsupported paint を黙って fill-only として扱わない。validation precedence は次で固定する。

```text
1. stroke が Some なら UnsupportedStrokePaint
2. shadows が SingleShadow または ShadowRun なら UnsupportedShadowPaint
3. fill が None なら MissingFillPaint
4. fill Some / stroke None / NoShadow の場合だけ F5bg fill alpha mask start へ委譲
```

この順序により、stroke-only paint や shadow-only paint は `MissingFillPaint` ではなく、対応外の描画モードとして明示される。複数の unsupported mode が同時にある場合は、stroke が shadow より先に報告される。これは診断の一貫性を保つための contract である。

```text
RenderGlyphPaintConfig:
    origin
    paint
```

start は次を返す。

```text
Result RenderFillAlphaMaskOwner RenderGlyphPaintStartError
```

error は owner-bearing であり、失敗した場合でも `GuiSfntSimpleGlyphRasterPackedMaskOwner` を回収できる。F5bg への委譲後に lower error が発生した場合は、lower error kind を `Option::Some` として保持し、packed owner を回収して `FillAlphaMaskStartFailed` へ包む。lower error kind は lower error を消費して owner を取り出す前に読み取る。

F5bh は次を呼ばない。

```text
RenderCommand emission
DrawTarget / RenderTarget
platform / host APIs
font fallback
stroke rasterizer
shadow rasterizer
2D compositor
```

### SFNT simple glyph render stroke request boundary

F5kq は glyph stroke rasterization の最初の境界である。authority は completed path command stream writer owner であり、F5bg / F5bh の fill alpha mask owner ではない。fill alpha mask owner は fill coverage と fill paint / blend に束ねられた後段の owner なので、stroke width、contour order、stroke-only / fill+stroke ordering の authority にはしない。

この phase は stroke request owner だけを作る。stroke offset curve、join / cap / miter / dash expansion、stroke edge owner、coverage mask、packed mask、`RenderCommand` emission、pixel write、platform API へは進まない。

request config は full glyph paint を受ける。

```text
RenderStrokeRequestConfig:
    origin
    paint
```

start は次を検査する。

```text
1. stroke が None なら MissingStrokePaint
2. stroke.width <= 0 なら StrokeWidthInvalid
3. shadows が SingleShadow または ShadowRun なら UnsupportedShadowPaint
4. blend が SourceOver 以外なら UnsupportedBlendMode
5. completed path command stream writer owner の plan / capacity / len / progress invariant
```

success owner は completed path command stream writer owner、origin、optional fill metadata、validated stroke、SourceOver blend を保持する。fill metadata は後続 composition order のために保持するだけであり、この phase で fill mask を消費したり fill render success にしたりしない。

F5kq は次を呼ばない。

```text
fill alpha mask owner
raster edge owner
coverage / packed mask owner
RenderCommand emission
DrawTarget / RenderTarget
platform / host APIs
font fallback
stroke rasterizer
shadow rasterizer
2D compositor
```

### SFNT simple glyph render stroke segment plan boundary

F5kr は F5kq の stroke request owner を authority として、stroke segment expansion の入力になる count-only stroke segment plan owner を作る境界である。ここでは実際の stroke offset geometry、join / cap / dash / miter、stroke edge owner、coverage mask、packed mask、`RenderCommand` emission、pixel write、platform API へ進まない。

F5kr 実装時点の `GuiStroke` は color と width だけを持っていた。F5kv 以降の `GuiStroke` は cap / join / miter / dash policy も持つが、F5kr は引き続き stroke geometry policy を解釈せず、completed path command stream writer owner の plan count と validated stroke width を同じ owner に固定する。

success owner は次を保持する。

```text
request_owner
origin
fill
stroke
blend
path_command_count
move_to_count
line_to_count
quadratic_to_count
skip_no_segment_count
draw_segment_count
path_sink_scalar_count
stroke_width
```

start は request owner 内の completed path command stream writer invariant を再検査する。plan / capacity、path sink len、raster mask len 0、writer written count、path sink scalar count、kind counts、last path command index が plan と一致することを確認する。

その後、`stroke.width > 0` を再検査し、`line_to_count + quadratic_to_count` を checked add で `draw_segment_count` に固定する。`draw_segment_count` は plan の `draw_count` と derived raster edge capacity に一致しなければならない。

`line_to_count + quadratic_to_count == 0` は `NoDrawableStrokeSegments` として fail closed する。これは empty / skip-only glyph の parse/topology が不正という意味ではない。F5az の owner boundary では skip-only completed output は valid だが、F5kr の success owner は後続 stroke expansion の drawable segment plan なので、drawable segment が 0 件の request に success owner を発行しない。

### SFNT simple glyph render stroke source segment cursor boundary

F5ks は F5kr の stroke segment plan owner を authority として、completed path sink scalar stream から stroke expansion 前の source segment を順に読み出す cursor boundary である。この境界では stroke offset geometry、join / cap / dash / miter、stroke edge owner、coverage mask、packed mask、`RenderCommand` emission、pixel write、platform API へ進まない。

path sink scalar stream は writer contract により次の record だけを持つ。

```text
MoveTo: tag, x2, y2
LineTo: tag, x2, y2
QuadraticTo: tag, control_x2, control_y2, end_x2, end_y2
SkipNoSegment: no scalar record
```

F5ks は `path_command_count` を cursor step 数として使わず、`path_sink_scalar_count` までだけを進む。MoveTo は source segment として emit せず、cursor の current point だけを更新する。LineTo / QuadraticTo は現在の current point を start point とし、record 内の end / control point と F5kr で検査済みの `stroke_width` を持つ source segment value を返す。

F5ks は start / step の前に F5kr と同等の authority invariant を再検査する。さらに cursor progress として scalar index、MoveTo count、line segment count、quadratic segment count、emitted segment count を検査し、completion では読み出した MoveTo / LineTo / QuadraticTo count が plan と一致することを確認する。

`SkipNoSegment` は path command count / skip count には含まれるが、path sink scalar stream には record を持たない。したがって scalar stream に tag `4` が現れた場合は skip terminal ではなく `UnexpectedSkipNoSegmentTag` として stream corruption を返す。skip reason を scalar stream から復元しない。

### SFNT simple glyph render stroke source segment metric preparation boundary

F5kt は F5ks が返す source segment value を authority として、後続の stroke offset geometry が必要とする per-segment metric を value-only に準備する境界である。これは stroke offset geometry の完成ではなく、join / cap / dash / miter policy、stroke edge owner、coverage mask、packed mask、`RenderCommand` emission、pixel write、platform API へ進まない。

F5kt は F5ks cursor / terminal owner を消費しない。`GuiSfntSimpleGlyphRenderStrokeSourceSegmentLine` または `GuiSfntSimpleGlyphRenderStrokeSourceSegmentQuadratic` を借用し、成功時は copyable metric value を返す。失敗は owner recovery を必要としない typed error kind だけで返す。

Line metric は original doubled start/end coordinate、stroke width、`dx`、`dy`、`length_squared` を持つ。`dx` / `dy` は座標を i64 へ cast してから subtraction で求め、i32 delta を先に作らない。`dx * dx`、`dy * dy`、合計は checked arithmetic で検査し、0 length line は `LineDegenerate` として fail closed する。

Quadratic metric は original doubled start/control/end coordinate、stroke width、start to control tangent delta、control to end tangent delta、それぞれの squared length を持つ。両方の tangent length が 0 の fully degenerate quadratic は `QuadraticFullyDegenerate` として拒否する。片側 tangent だけが 0 の quadratic は zero tangent length を value に残し、ここでは flattening や normalization をしない。

F5kt は internal misuse に備えて source segment の `segment_index >= 0` と `stroke_width > 0` も再検査する。これは F5ks 正常 path では既に満たされるが、metric boundary の契約として fail closed にする。

### SFNT simple glyph render stroke source segment metric owner boundary

F5ku は F5ks の fresh cursor を消費し、F5kt の checked metric value を source segment sequence 順に exact-capacity Vec へ蓄積する owner boundary である。この境界は stroke offset geometry の完成ではなく、offset point、join / cap / dash / miter、stroke edge owner、coverage mask、packed mask、`RenderCommand` emission、pixel write、platform API へ進まない。

start は F5ks cursor invariant を再実行したうえで、fresh cursor だけを受け入れる。fresh cursor とは `scalar_index == 0`、emitted segment / MoveTo / Line / Quadratic count がすべて 0、`has_current_point == false`、current point が canonical zero state である cursor である。fresh でない cursor は start error として cursor を返す。

metric Vec は F5kr plan owner の `draw_segment_count` と同じ capacity で 1 回だけ確保する。start 直後の len は 0、cap は `draw_segment_count` と一致しなければならない。不一致の場合は Vec を解放し、cursor を返す。

step は F5ks cursor step を 1 回だけ進める。MoveTo terminal は metric を追加せず、updated cursor と同じ metric Vec/count を持つ drain owner を返す。Line / Quadratic terminal は F5kt prepare helper で checked metric を作り、成功時だけ metric Vec へ push し、metric count と kind count を 1 進める。

metric prepare failure は、進んだ cursor、metric Vec、pre-push count、rejected segment kind、segment index、F5kt error kind を error payload に保持する。push failure は、進んだ cursor、`vec::push` から返った metric Vec、拒否された metric value、pre-push count、segment kind、segment index、storage error を保持する。どちらも通常の resumable drain owner とは扱わない。

completion は F5ks `Completed` で返った F5kr plan owner と metric Vec を束ね、`GuiSfntSimpleGlyphRenderStrokeSourceSegmentMetricOwner` を返す。completion 前に `metric_count == draw_segment_count`、`line_metric_count == line_to_count`、`quadratic_metric_count == quadratic_to_count`、Vec len/cap が `draw_segment_count` と一致することを検査する。

### Core GUI stroke style contract boundary

F5kv は actual stroke offset geometry の前に、2D renderer と font renderer が共有する `GuiStroke` style contract を core no_alloc value として固定する境界である。これは geometry expansion ではなく、stroke request に必要な policy を暗黙 default ではなく型付き data として渡せるようにする phase である。

`GuiStroke` は次を保持する。

```text
GuiStroke:
    color Rgba8888
    width i32
    cap GuiStrokeCap
    join GuiStrokeJoin
    miter_limit f32
    dash GuiStrokeDash
```

`GuiStrokeCap` は `Butt` / `Square` / `Round`、`GuiStrokeJoin` は `Miter` / `Bevel` / `Round` を持つ。`GuiStrokeDash::Solid` は dash なしを caller が明示した policy であり、未対応 dash pattern を solid に近似する fallback ではない。

`gui_stroke_new` は color、width、cap、join、miter limit、dash をすべて受け取り、`width <= 0` または `miter_limit <= 0.0` を `GuiError::InvalidCommand` として拒否する。2 引数 `gui_stroke_new color width` のような API は geometry-capable stroke の正式入口にしない。

実装は module-private proof field により direct struct construction を外部から塞ぎ、`gui_stroke_new` を通った値だけを `GuiStroke` として作れるようにする。`miter_limit` は `gt miter_limit 0.0` の肯定条件で検査するため、NaN も success value へ入れない。

F5kv は core value / accessor / checked constructor / docs / source policy を固定するだけで、offset point、join resolution、cap geometry、dash expansion、miter clipping、stroke edge owner、coverage mask、packed mask、`RenderCommand` emission、pixel write、platform API へ進まない。

### SFNT simple glyph render stroke source contour authority boundary

F5kw は completed F5ku metric owner を消費し、F5av/F5aw の `GuiSfntSimpleGlyphOutlinePointStreamItemCollection` と `GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPathCommandTagCompleteOwner` を借用して、stroke geometry の source contour provenance owner を作る境界である。

F5ku metric owner は drawable segment の metric sequence を所有するが、path command index、source contour / edge、MoveTo、SkipNoSegment の provenance は所有しない。F5kw は F5ba/F5az の path sink scalar stream ではなく、ordered path command value stream を読む。scalar stream は contour/edge provenance と skipped command provenance を保持する authority ではないため、座標一致から contour adjacency を復元してはならない。

`GuiSfntSimpleGlyphRenderStrokeSourceMetricProvenance` は drawable LineTo / QuadraticTo 1 件ごとに、`metric_index`、`path_command_index`、`edge_index`、`contour_index`、`contour_edge_index`、`contour_start_edge_index`、`contour_end_edge_index`、`contour_edge_count`、`event_slot`、`command_tag` を保持する。contour start/end/count は `gui_sfnt_simple_glyph_outline_point_stream_item_collection_contour_span` で検査し、command payload と contour span が矛盾した場合は typed error とする。

LineTo / QuadraticTo は provenance 作成後、F5kw は collection-backed `GuiSfntSimpleGlyphCurveSegment` を読み直し、F5ku metric 座標と source segment 座標を照合する。LineTo は start/end、QuadraticTo は start/control/end が一致しなければならない。この照合は F5ku metric が同じ collection-backed source contour edge に由来することを fail-closed に確認するための guard であり、coordinate equality から contour boundary を推測する処理ではない。

start は metric owner invariant、path command stream cursor 作成、plan の path command count と cursor end の一致、provenance Vec の exact capacity を検査する。step は MoveTo / SkipNoSegment を count だけ進め、LineTo / QuadraticTo は F5ku metric kind/segment index、command tag、source segment coordinate guard を照合してから provenance Vec へ push する。completion は draw / line / quadratic / MoveTo / SkipNoSegment count、cursor end、Vec len/cap が plan と一致することを要求する。

F5kw は offset point、join / cap / dash / miter、stroke edge owner、coverage mask、packed mask、`RenderCommand` emission、pixel write、platform API、font fallback へ進まず、coordinate equality から contour boundary を推測しない。

### SFNT simple glyph render stroke offset geometry boundary

F5kx は completed F5kw source contour owner を消費し、stroke offset geometry owner を作る境界である。authority は F5kw completed owner だけであり、F5ku metric owner 単独、F5ba/F5az scalar stream、byte-backed glyph lookup、fill alpha mask owner、raster edge owner へ戻らない。

F5kx の completed owner は次を保持する。

```text
GuiSfntSimpleGlyphRenderStrokeOffsetGeometryOwner:
    source_owner GuiSfntSimpleGlyphRenderStrokeSourceContourOwner
    geometry Vec GuiSfntSimpleGlyphRenderStrokeOffsetSegmentGeometry
    geometry_count i32
    line_geometry_count i32
    quadratic_geometry_count i32
```

`GuiSfntSimpleGlyphRenderStrokeOffsetNormal` は F5kt の i64 tangent metric から作る。`length_squared` を f32 に cast して `sqrt` し、finite / positive guard を通した上で `unit_normal = (-dy / length, dx / length)`、`offset = unit_normal * stroke_width` を作る。glyph path coordinate は doubled-coordinate なので、1 px 幅 stroke の半幅は doubled-coordinate で 1 になり、`stroke_width` を offset 距離として使う。

Line geometry は source start/end、F5kw provenance、normal、left/right の offset endpoint を保持する。これは後続 stroke edge owner が line edge を生成するための actual offset endpoint であり、coverage や pixel をここで作らない。

Quadratic geometry は exact な offset curve を二次 curve として捏造しない。start-control tangent と control-end tangent から start/end endpoint normal を作り、片側 tangent が 0 の quadratic は、どちらの tangent normal を endpoint に採用したかを typed value に残す。両 tangent が 0 の fully degenerate quadratic は F5kt で拒否済みだが、F5kx でも fail closed の error kind を持つ。

F5kx は `GuiStroke` を plan owner から accessor で読み、`width > 0`、finite positive `miter_limit`、cap / join / dash policy を再検査する。現時点の `GuiStrokeDash::Solid` は explicit no-dash であり、未対応 dash pattern を solid に近似する fallback ではない。cap / join はこの boundary では解決せず、typed policy として source owner 側に残す。

start は F5kw completed source owner invariant と stroke style guard を通し、`draw_segment_count` と同じ capacity の geometry Vec を 1 回だけ確保する。step は metric/provenance index を同時に進め、provenance metric index、command tag、contour span shape、metric segment index、stroke width を照合してから line/quadratic geometry を Vec へ push する。push failure は returned Vec と pre-push count を recovery payload に保持する。

F5kx は F5ba/F5az scalar stream、byte-backed lookup、stroke edge、coverage、packed mask、render command、pixel write、platform API、font fallback へ進まない。

### SFNT simple glyph render stroke side edge owner boundary

F5ky は completed F5kx stroke offset geometry owner を消費し、左右の stroke side edge record owner を作る境界である。authority は F5kx completed owner だけであり、F5ba/F5az scalar stream、byte-backed glyph lookup、F5ku metric owner 単独、F5kw cursor/drain 再実行、fill raster edge owner へ戻らない。

F5ky の completed owner は次を保持する。

```text
GuiSfntSimpleGlyphRenderStrokeSideEdgeOwner:
    geometry_owner GuiSfntSimpleGlyphRenderStrokeOffsetGeometryOwner
    edges Vec GuiSfntSimpleGlyphRenderStrokeSideEdgeRecord
    geometry_count i32
    side_edge_count i32
    line_side_edge_count i32
    quadratic_side_edge_count i32
    left_side_edge_count i32
    right_side_edge_count i32
```

F5ky の completed owner は閉じた stroke outline ではない。これは F5kx geometry を coverage-ready な閉境界に見せかけないための side edge record authority であり、join / cap / miter closure は解決しない。coverage の前に stroke edge closure / join-cap owner を挟む。

Line side edge record は source/provenance、source start/end、F5kx normal、left/right side、boundary direction、directed side endpoint を保持する。left side は source direction と同じ向き、right side は source direction と逆向きで記録し、後続が right side を source 順のまま閉境界に接続しないようにする。

Quadratic side edge record は source start/control/end、start/end endpoint normal、left/right side、boundary direction、directed endpoint を保持する。F5ky は offset control point を捏造せず、exact offset curve を二次 curve として扱わない。

start は completed F5kx owner invariant と style guard を再検査し、`geometry_count * 2` の overflow guard を通して side edge Vec を exact capacity で 1 回だけ確保する。step は `geometry_index + side_phase(Left/Right)` を authority にして 1 step で 1 side edge record だけ push する。push failure は returned Vec と pre-push side phase / count を recovery payload に保持する。

completion は `line_side_edge_count == line_geometry_count * 2`、`quadratic_side_edge_count == quadratic_geometry_count * 2`、`left_side_edge_count == right_side_edge_count == geometry_count`、Vec len/cap が `geometry_count * 2` と一致することを要求する。

F5ky は stroke coverage mask、packed mask、render command、pixel write、platform API、font fallback、shadow、compositor へ進まない。

### SFNT simple glyph render stroke edge closure owner boundary

F5kz は completed F5ky stroke side edge owner を消費し、stroke edge closure / join-cap owner を作る境界である。F5kz の direct authority は F5ky completed owner だけであり、F5ba/F5az scalar stream、byte-backed glyph lookup、F5ku metric owner 単独、F5kw cursor/drain、F5kx geometry drain、F5ky side edge drain を再実行しない。

F5kz completed owner は次を保持する。

```text
GuiSfntSimpleGlyphRenderStrokeEdgeClosureOwner:
    side_edge_owner GuiSfntSimpleGlyphRenderStrokeSideEdgeOwner
    joins Vec GuiSfntSimpleGlyphRenderStrokeJoinClosureRecord
    side_edge_count i32
    join_count i32
    left_join_count i32
    right_join_count i32
    cap_policy GuiStrokeCap
    cap_resolution GuiSfntSimpleGlyphRenderStrokeCapResolution::ClosedContourNoCap
    join_policy GuiStrokeJoin
    miter_limit f32
```

`GuiSfntSimpleGlyphRenderStrokeJoinClosureRecord` は `from_side_edge_index`、`to_side_edge_index`、source metric / edge / contour provenance、directed endpoint、`GuiStrokeJoin`、`miter_limit` を保持する。さらに `GuiSfntSimpleGlyphRenderStrokeEdgeClosureAdjacency` と `source_edge_gap_count` を保持し、直接隣接、SkipNoSegment range 跨ぎ、contour wrap、self-target closure を区別する。これは座標一致ではなく、contour 内 `edge_index` order から計算する。

Left side は同じ contour / side の次の drawable edge へ進む。Right side は F5ky で source-reverse として記録済みなので、同じ contour / side の前の drawable edge へ進む。間に no-segment source edge がある場合も座標一致で補間せず、`source_edge_gap_count` と adjacency evidence を join record に残す。1 drawable edge しかない contour では self-target を許すが、通常隣接とは扱わず `SelfTarget` evidence を残す。

simple glyph contour は閉じているため cap geometry は作らない。要求された `GuiStrokeCap` は `cap_policy` として保持し、`ClosedContourNoCap` は「cap を無視した」ことではなく、closed contour なので cap が geometry 化されないことを示す typed evidence である。

Miter / Bevel / Round は F5kz では connector geometry にせず、`GuiStrokeJoin` と finite positive `miter_limit` の policy record として保持する。後続の stroke boundary がこの evidence を使って形状化する。

F5kz は stroke coverage mask、packed mask、render command、pixel write、platform API、font fallback、shadow、compositor へ進まない。

### SFNT simple glyph render stroke join geometry boundary

F5lc は completed F5kz stroke edge closure owner を消費し、scan-ready な stroke join geometry owner を作る境界である。F5lc の direct authority は completed F5kz owner だけであり、F5ba/F5az scalar stream、byte-backed glyph lookup、F5ku metric owner 単独、F5kw cursor/drain、F5kx geometry drain、F5ky side edge drain、F5kz closure drain を再実行しない。

F5lc join geometry owner は次を保持する。

```text
GuiSfntSimpleGlyphRenderStrokeJoinGeometryOwner:
    edge_closure_owner GuiSfntSimpleGlyphRenderStrokeEdgeClosureOwner
    joins Vec GuiSfntSimpleGlyphRenderStrokeJoinGeometryRecord
    join_count i32
    bevel_join_count i32
    miter_join_count i32
    round_join_count i32
```

Bevel join は F5kz join closure record の `from_end -> to_start` connector chord をそのまま保持する。Miter join は隣接する 2 本の line side edge の無限直線交点を miter point とし、`from_end -> miter` と `miter -> to_start` の 2 線分として後続 scan に渡す。miter limit は nested `GuiStroke` の stroke width と F5kz record の `miter_limit` を authority とし、交点が非有限、直線が平行、または miter limit を超える場合は typed bevel record として保持する。miter limit を超える場合は typed bevel record として保持し、通常 bevel と区別できるよう `miter_clipped` evidence を残す。miter / round join が quadratic side edge を含む場合は、line-only の miter intersection や round midpoint を捏造せず、F5kz の connector chord を `quadratic_bevel` 付き bevel record として保持する。

Round join は source vertex を中心にした 2 chord record として保持する。F5lc は referenced line side edge の directed source end / directed source start が同じ source vertex を指すことを検査し、offset endpoint の半径方向から `arc_mid` を計算して `from_end -> arc_mid` と `arc_mid -> to_start` を後続 scan に渡す。source center mismatch、stroke width evidence 不正、非有限 midpoint、180 度反転のように midpoint を一意に作れないケースは typed error として fail-closed にする。quadratic side edge を含む round join は round midpoint を捏造せず、`quadratic_bevel` 付き bevel connector として扱う。

F5lc は stroke coverage mask、packed mask、render command、pixel write、platform API、font fallback、shadow、compositor へ進まない。

### SFNT simple glyph render stroke coverage mask writer owner boundary

F5la は completed F5lc stroke join geometry owner を消費し、stroke coverage cell writer owner を作る境界である。F5la の direct authority は completed F5lc owner だけであり、F5ba/F5az scalar stream、byte-backed glyph lookup、F5ku metric owner 単独、F5kw cursor/drain、F5kx geometry drain、F5ky side edge drain、F5kz closure drain、F5lc join geometry drain を再実行しない。

F5la writer owner は次を保持する。

```text
GuiSfntSimpleGlyphRenderStrokeCoverageMaskWriterOwner:
    join_geometry_owner GuiSfntSimpleGlyphRenderStrokeJoinGeometryOwner
    shape GuiSfntSimpleGlyphRasterCoverageShape
    cells Vec i32
    written_cell_count i32
```

F5la completed owner は raw stroke coverage cells が `shape.cell_count` まで完全に埋まった状態だけを保持し、`cell_count` と Vec len/cap が一致することを要求する。`cells` は alpha-packed mask ではなく、sample-scale coverage value の i32 cell buffer である。

F5la start は既存の shared raster coverage config / shape validation helper を再利用するが、fill coverage writer owner を直接呼び出さない。さらに completed F5lc owner について、nested F5kz closure invariant、join geometry Vec len/cap、bevel / miter / round count 合計を再検査する。

F5la start error は shape validation error、F5lc join geometry invariant error、Vec storage error を別 payload として保持する。push error は rejected coverage value、owner、lower Vec push failure を保持し、push failure では returned Vec と pre-push `written_cell_count` を復元する。

F5la は coverage scan conversion、stroke join/cap geometry generation、packed mask conversion、render command、pixel write、platform API、font fallback、shadow、compositor へ進まない。packed stroke mask owner の前に、F5la writer を消費する stroke coverage scan converter を別 boundary として挟む。

### SFNT simple glyph render stroke coverage scan converter boundary

F5lb は F5la stroke coverage mask writer owner を消費し、stroke coverage cell を 1 cell ずつ計算して F5la `push_cell` boundary へ渡す scan converter である。F5lb の direct authority は F5la writer だけであり、F5lc completed join geometry owner、F5kz completed closure owner、F5ky side edge owner は writer の内側から読む。F5be fill coverage scan owner / terminal / error を直接再利用せず、F5kx/F5ky/F5kz/F5lc の drain を再実行しない。

F5lb scan owner は次を保持する。

```text
GuiSfntSimpleGlyphRenderStrokeCoverageScanOwner:
    writer GuiSfntSimpleGlyphRenderStrokeCoverageMaskWriterOwner
    cell_index i32
```

start は F5la writer の shape、cell storage、`written_cell_count == 0`、`quadratic_side_edge_segment_count > 0` を再検査し、さらに F5lc join geometry invariant を再検査する。quadratic side edge は endpoint chord として扱わず、明示 config による deterministic flattening だけで scan する。

coverage 計算は sample point に対して line side edge、quadratic side edge、F5lc join geometry record の交差数を数え、偶奇で inside を決める。F5lc join geometry record の交差数を数え、bevel は `from_end -> to_start` の 1 線分、miter は `from_end -> miter` と `miter -> to_start` の 2 線分、round は `from_end -> arc_mid` と `arc_mid -> to_start` の 2 線分として扱う。quadratic side edge は source quadratic point に start/end endpoint normal offset の線形補間を足した近似点列として扱う。left side は `+normal`、right side は `-normal` を用い、right side は F5ky の `SourceReverse` に従って reversed directed segment order で line crossing に渡す。f32 座標は scan 前に finite を確認し、不正なら typed error にする。

step は 1 cell 分の coverage を計算し、F5la `gui_sfnt_simple_glyph_render_stroke_coverage_mask_writer_owner_push_cell` だけを通して cell を追加する。push failure では returned writer と pre-push `cell_index` を保持する。bounded drain は exact full のときだけ F5la completion を呼び、未完了、budget exhausted、progress invariant failure を typed terminal / error として分ける。

F5lb は packed stroke mask、glyph paint composition、render command、pixel write、platform API、font fallback、shadow、compositor へ進まない。quadratic side edge の exact offset curve はこの boundary でも主張せず、config-driven flattening policy として扱う。

### SFNT simple glyph render stroke packed mask owner boundary

F5lf は F5lb の completed stroke coverage mask owner を direct authority とし、raw stroke coverage cell を normalized alpha cell へ変換する境界である。F5bf の fill raster packed mask owner は型 authority が `GuiSfntSimpleGlyphRasterCoverageMaskOwner` / raster edge owner であるため直接再利用しない。F5lf は F5lb completed owner の内側にある F5lc join geometry owner を stroke authority として保持する。

F5lf config は value-only の `alpha_max` を持ち、`alpha_max <= 0` を `InvalidAlphaMax` として拒否する。start は completed stroke coverage owner の shape、F5lc join geometry invariant、raw cell count / len / cap、`coverage_max * alpha_max` overflow、alpha Vec allocation を検査する。start error は consuming coverage owner と config を保持し、storage failure と closure invariant failure を typed evidence として分ける。

pack owner は completed stroke coverage owner、alpha cell Vec、config、cell index を所有する。drain / step / completion は budget、raw cell read、alpha push、completion より前に pack owner invariant を検査する。

```text
cell_index >= 0
shape invariant is valid
F5lc join geometry invariant is valid
cell_index <= shape.cell_count
alpha_cells.len == cell_index
alpha_cells.cap == shape.cell_count
coverage_owner.cell_count == shape.cell_count
coverage_owner.cells.len == shape.cell_count
coverage_owner.cells.cap == shape.cell_count
```

1 step は raw stroke coverage cell を 1 個読み、`0 <= coverage <= shape.coverage_max` を検査してから `coverage * alpha_max / shape.coverage_max` で alpha へ正規化する。`coverage > max_i32 / alpha_max` の場合は `AlphaScaleOverflow` として失敗する。`vec::push` failure は returned alpha Vec と pre-push `cell_index` を pack owner に戻す。

completion は `cell_index == shape.cell_count` の exact state でのみ成功する。成功時には raw stroke coverage cell Vec を `vec::free` し、completed packed stroke mask owner は `join_geometry_owner`、shape、alpha cell Vec、cell count、alpha max だけを保持する。completed owner は raw coverage cells や F5bf raster edge owner を保持しない。

F5lf は glyph paint composition、render command、pixel write、platform API、font fallback、shadow rasterization、2D compositor へ進まない。

### SFNT simple glyph render glyph paint composition order boundary

F5lg は completed fill alpha mask owner と completed stroke packed mask owner を direct authority とし、fill+stroke glyph paint の composition order を owner として固定する境界である。この boundary は fill-before-stroke の順序だけを証明し、stroke-only paint は `MissingStrokeFillMetadata` として拒否する。stroke-only composition は別 sibling boundary として後続に残す。

start はまず両 owner を個別に再検査する。fill owner と stroke owner はそれぞれ shape の `width_px > 0`、`height_px > 0`、`sample_scale > 0`、`coverage_max == sample_scale * sample_scale`、`cell_count == width_px * height_px`、`alpha_max > 0`、owner cell count / alpha cell len / alpha cell cap が shape cell count と一致することを満たさなければならない。stroke owner はさらに completed `join_geometry_owner` に対して `gui_sfnt_simple_glyph_render_stroke_join_geometry_owner_invariants_for_stroke_coverage` を通し、失敗時は lower join geometry error kind を recovery payload に保持する。

F5lg は stroke metadata を次の nested chain から読む。

```text
stroke_packed.join_geometry_owner.edge_closure_owner.side_edge_owner.geometry_owner.source_owner.metric_owner.plan_owner
```

この plan owner から origin / optional fill / stroke / blend を読み、fill owner の origin / fill paint / blend と照合する。stroke metadata の fill が `None` なら `MissingStrokeFillMetadata`、origin mismatch、fill paint mismatch、blend mismatch はそれぞれ typed error にする。blend は現行 alpha-mask composition contract に合わせて SourceOver だけを受理する。

両 owner の shape は、個別 invariant を通した後で `origin_x2`、`origin_y2`、`width_px`、`height_px`、`sample_scale`、`coverage_max`、`cell_count` の全 tuple を比較する。どれかが一致しなければ、field-specific mismatch error を返す。

成功時の completed composition order owner は次だけを保持する。

```text
GuiSfntSimpleGlyphRenderGlyphPaintCompositionOrderOwner:
    fill_owner
    stroke_owner
    origin
    fill_paint
    stroke
    blend
    fill_order = 0
    stroke_order = 1
```

start error は fill owner と stroke owner を同時に回収できる owner-bearing payload であり、split raw owner accessor を公開しない。free path は fill owner を先に閉じ、その後 stroke owner を閉じる。

F5lg は render command、alpha mask resource reservation / registration、pixel write、software surface、platform API、font fallback、shadow rasterization、2D compositor へ進まない。F5bf raster packed mask internals は直接再利用せず、F5bh/F5bg で completed fill owner 化された payload と、F5lf completed stroke packed owner のみを authority とする。

### SFNT simple glyph render stroke-only composition order boundary

F5lh は completed stroke packed mask owner を direct authority とし、stroke-only glyph paint の composition order を owner として固定する sibling boundary である。fill owner は入力に取らず、fake fill metadata も作らない。stroke packed mask の nested stroke metadata に `fill == Some` が残っている場合は `UnexpectedStrokeFillMetadata` として拒否し、fill+stroke は F5lg の責務に戻す。

F5lh は F5lg と同じ nested chain から stroke metadata を読む。

```text
stroke_packed.join_geometry_owner.edge_closure_owner.side_edge_owner.geometry_owner.source_owner.metric_owner.plan_owner
```

start は stroke owner を単独で再検査する。stroke owner は shape の `width_px > 0`、`height_px > 0`、`sample_scale > 0`、`coverage_max == sample_scale * sample_scale`、`cell_count == width_px * height_px`、`alpha_max > 0`、owner cell count / alpha cell len / alpha cell cap が shape cell count と一致することを満たさなければならない。stroke owner はさらに completed `join_geometry_owner` に対して `gui_sfnt_simple_glyph_render_stroke_join_geometry_owner_invariants_for_stroke_coverage` を通し、失敗時は lower join geometry error kind を recovery payload に保持する。

この plan owner から optional fill / origin / stroke / blend を読む。optional fill は `None` でなければならない。blend は現行 alpha-mask composition contract に合わせて SourceOver だけを受理する。

成功時の completed stroke-only composition order owner は次だけを保持する。

```text
GuiSfntSimpleGlyphRenderStrokeOnlyCompositionOrderOwner:
    stroke_owner
    origin
    stroke
    blend
    stroke_order = 0
```

start error は stroke owner を回収できる owner-bearing payload であり、error kind と optional lower join error だけを参照 accessor として出す。recovery は stroke owner を返す単一の consuming path である。free path は stroke packed mask owner を閉じる。

F5lh は render command、alpha mask resource reservation / registration、pixel write、software surface、platform API、font fallback、shadow rasterization、2D compositor へ進まない。F5bf raster packed mask internals は直接再利用せず、F5lf completed stroke packed owner のみを authority とする。

### SFNT simple glyph render shadow request boundary

F5li は shadow rasterization の最初の境界である。この phase は shadow metadata を completed path command stream writer authority と束ねるだけで、shadow blur、spread geometry、shadow mask、render command、alpha mask resource、pixel write、platform API、font fallback、2D compositor へは進まない。

direct authority は completed `GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathCommandStreamSinkWriterOwner` と `GuiSfntSimpleGlyphRenderShadowRequestConfig` である。F5li は fill alpha mask owner、stroke packed mask owner、F5lg / F5lh composition owner を消費しない。shadow source が fill / stroke / fill+stroke のどれであるかは metadata として保持し、後続の shadow mask boundary が選択する。

path command writer authority は F5kq と共通の module-private helper で再検査する。helper は stored capacity、path sink / raster mask capacity、path sink scalar len、raster mask len zero、written count、path sink scalar count、move / line / quadratic / skip / last command count を検査し、F5kq と F5li はそれぞれの typed error kind へ写す。

paint validation は fail closed である。

```text
NoShadow -> MissingShadowPaint
ShadowRun -> UnsupportedShadowRun
SingleShadow -> accepted first slice
shadow.blur_radius < 0 -> ShadowBlurInvalid
shadow.spread < 0 -> ShadowSpreadInvalid
fill == None and stroke == None -> MissingShadowSourcePaint
stroke == Some and stroke.width <= 0 -> StrokeWidthInvalid
blend != SourceOver -> UnsupportedBlendMode
```

`ShadowRun` は alloc-owned multi-shadow run resolver がまだないため、この boundary では受理しない。`SingleShadow` だけを O(1) value として保持する。成功 owner は次を保持する。

```text
GuiSfntSimpleGlyphRenderShadowRequestOwner:
    writer
    origin
    fill
    stroke
    shadow
    blend
```

owner、start error、recovery payload は path command writer authority を所有するため `Clone` / `Copy` を実装しない。start error は writer と config を同時に返す recovery payload を持つ。F5li は既存の F5bh / F5kq が shadow-bearing paint を引き続き拒否する contract を変更しない。

### SFNT simple glyph render shadow source coverage config boundary

F5lj は F5li の shadow request owner に caller supplied coverage config を結びつけ、後続の shadow source mask boundary が使う source coverage plan を作る境界である。この phase は raster edge drain、coverage mask allocation、scan conversion、packed mask、blur kernel、spread geometry mutation、render command、alpha mask resource、pixel write、platform API、font fallback、2D compositor へ進まない。

F5bd と同じく、coverage 寸法は path edge から推測しない。caller は `GuiSfntSimpleGlyphRasterCoverageConfig` を渡し、F5lj は `gui_sfnt_simple_glyph_raster_coverage_shape_from_config` で検査済み `source_shape` に固定する。成功 owner では `source_shape` が唯一の coverage authority であり、`coverage_config` は成功 owner に残さない。`coverage_config` は start error / recovery のための入力 config としてだけ保持する。

成功 owner は次を保持する。

```text
GuiSfntSimpleGlyphRenderShadowSourceCoverageOwner:
    request_owner
    source_shape
    source_fill
    source_stroke
    source_placement_origin
    shadow_offset
    shadow_blur_radius
    shadow_spread
    shadow_extent
    shadow_paint
    blend
```

`source_fill` / `source_stroke` は F5lj で再検査した source metadata である。fill と stroke が両方 `None` なら `MissingShadowSourcePaint`、stroke が `Some` かつ `stroke.width <= 0` なら `StrokeWidthInvalid` を返す。F5li の検査を信用して通過せず、新しい owner boundary として再検査する。

`source_shape.origin_x2/y2` は source mask sampling origin であり、shadow offset では変更しない。`source_placement_origin = request_origin + shadow.offset` は pixel placement metadata であり、x / y それぞれを i64 roundtrip で i32 overflow 検査してから `gui_point_new` する。`gui_point_add` は使わない。

`shadow_extent = shadow.spread + shadow.blur_radius` は non-negative shadow padding metadata である。F5lj は blur / spread を非負として再検査し、checked addition に失敗したら `ShadowExtentOverflow` を返す。まだ shape を拡張したり blur kernel を作ったりはしない。

coverage config error は `shape_from_config` が返す shape/config 系だけを F5lj error kind へ写す。

```text
InvalidWidth -> CoverageInvalidWidth
InvalidHeight -> CoverageInvalidHeight
InvalidSampleScale -> CoverageInvalidSampleScale
InvalidMaxCellCount -> CoverageInvalidMaxCellCount
CoverageMaxOverflow -> CoverageMaxOverflow
CellCountOverflow -> CoverageCellCountOverflow
CellCountLimitExceeded -> CoverageCellCountLimitExceeded
otherwise -> CoverageUnexpectedLowerError
```

`CoverageUnexpectedLowerError` は `shape_from_config` contract が将来変わった場合の fail-closed guard である。F5lj は edge count、edge storage、cell storage allocation を扱わない。

### SFNT simple glyph render shadow source edge drain owner boundary

F5lk は F5lj の shadow source coverage owner を direct authority とし、completed path sink scalar stream から shadow source 用 raster edge owner を作る境界である。この phase は source mask allocation、mask scan conversion、packed mask、spread mutation、blur kernel、resource table、render command、pixel write、platform API、font fallback、2D compositor へ進まない。

F5lk は generic `GuiSfntSimpleGlyphOutlinePointStreamItemCollectionRasterEdgeDrainOwner` を再利用しない。generic drain は completed raster mask writer owner を入力にし、raster mask scalar len/count が完成済みであることを契約に含む。F5lj の時点では raster mask writer は存在せず、`path_sink_scalars` だけが shadow source edge の authority であるため、F5lk は shadow 専用 owner として path sink scalar を読む。

F5lk context は value-only であり、`Clone` / `Copy` を実装できる。

```text
GuiSfntSimpleGlyphRenderShadowSourceEdgeContext:
    request_origin
    request_fill
    request_stroke
    request_shadow
    request_blend
    source_shape
    source_fill
    source_stroke
    source_placement_origin
    shadow_offset
    shadow_blur_radius
    shadow_spread
    shadow_extent
    shadow_paint
    blend
```

drain owner と completed owner は writer authority と edge Vec を所有するため `Clone` / `Copy` を実装しない。start は F5lj owner を借用して context 不変条件、writer authority、capacity を検査し、edge Vec allocation が成功した後に request owner から writer だけを split する。allocation failure では F5lj owner を消費せず start error に返す。

F5lk は `path_sink_scalars` の record だけを読む。record 形式は `MoveTo = tag + x + y`、`LineTo = tag + end_x + end_y`、`QuadraticTo = tag + control_x + control_y + end_x + end_y` である。`SkipNoSegment` は path sink scalar record を持たないため、scalar stream 内の tag 4 は `UnexpectedSkipNoSegmentTag` として fail closed にする。skip count は drain progress field に持たず、shared writer authority / plan validation で検査する。

`zero drawable edges` は正当な completion である。line/quadratic count が 0 なら edge Vec は len/cap 0 の exact owner として完成できる。F5kr の stroke segment plan のように `NoDrawableStrokeSegments` で拒否しない。

### SFNT simple glyph render shadow source coverage mask writer owner boundary

F5ll は F5lk completed shadow source edge owner を direct authority とし、後続 shadow source coverage scan converter が raw coverage cell を書き込む writer owner を作る境界である。この phase は coverage scan conversion、blur kernel、spread mutation、packed mask、resource table、render command、pixel write、platform API、font fallback、2D compositor へ進まない。

F5ll は generic `GuiSfntSimpleGlyphRasterCoverageMaskWriterOwner` や stroke coverage writer を再利用しない。F5lk の edge owner は shadow request / source shape / shadow metadata を context に持つ専用 authority であり、generic fill edge owner を偽造したり、F5la stroke owner に詰め替えたりしない。

F5ll は新しい coverage config を受け取らない。`source_shape` は F5lj で固定され、F5lk context に保存された canonical value である。F5ll writer はこの `source_shape` を cached canonical value として保持するが、writer invariant では edge owner の context に残る `source_shape` と一致することを再検査する。したがって config / shape authority は追加されない。

start は F5lk owner を nested writer plan / capacity まで再検査する。`line_edge_count == plan.line_to_count`、`quadratic_edge_count == plan.quadratic_to_count`、`edge_count == raster_edge_capacity`、`edge_count == line_edge_count + quadratic_edge_count`、`edges.len == edge_count`、`edges.cap == raster_edge_capacity` をすべて要求する。`edges.cap == edge_count or raster_edge_capacity` のような緩い条件は許可しない。

writer owner は `edge_owner`、cached `source_shape`、raw coverage `cells`、`written_cell_count` を持つ。push は `cells.len == written_cell_count`、`cells.cap == source_shape.cell_count`、`written_cell_count <= source_shape.cell_count`、coverage value が `0..=coverage_max` であることを検査し、Vec push 失敗では返却 Vec と pre-push progress を保持する。completion は `written_cell_count == source_shape.cell_count` の exact state だけを completed owner とし、未満なら incomplete terminal を返す。

zero-edge glyph と nonzero cell count の組み合わせは正当である。F5ll は cell storage writer なので、後続 scan が各 cell に 0 coverage を書く。edge が 0 件であることを理由に F5ll start や completion を拒否しない。

### SFNT simple glyph render shadow source coverage scan converter boundary

F5lm は F5ll shadow source coverage mask writer owner を direct authority とし、F5lk で作った shadow source raster edge を even-odd rule で走査して raw coverage cell を 1 cell ずつ F5ll `push_cell` へ渡す境界である。この phase は blur kernel、spread mutation、packed mask、resource table、render command、pixel write、platform API、font fallback、2D compositor へ進まない。

F5lm は F5be の `GuiSfntSimpleGlyphRasterCoverageScanOwner` / error / terminal を再利用しない。F5ll writer の内側にある F5lk edge owner が shadow request / source shape / shadow metadata を保持する authority であり、generic fill coverage writer へ詰め替えたり、stroke coverage scan に渡したりしてはいけない。ただし、`sample_coordinate`、`scaled_edge_coordinate`、`line_crosses_scaled`、`quadratic_point_scaled` のような owner を持たない整数幾何 helper は、F5lm の専用 owner / error / terminal から呼ぶ限り再利用できる。

F5lm config は value-only の `quadratic_segment_count` だけを持つ。`quadratic_segment_count <= 0` は `InvalidQuadraticSegmentCount` として拒否する。quadratic edge を line edge として黙って扱うこと、0 coverage にすること、platform text stack へ逃がすことは禁止する。

start は F5ll writer invariant を再検査し、失敗時は lower F5ll error kind を保持する。さらに `source_shape` を新しい scan trust boundary として再検査する。

```text
width_px > 0
height_px > 0
sample_scale > 0
coverage_max == sample_scale * sample_scale
cell_count == width_px * height_px
written_cell_count == 0
cells.len == 0
cells.cap == cell_count
```

drain / step は completion 判定、budget 判定、coordinate math、edge scan、push の前に `0 <= cell_index <= cell_count` を検査する。`cell_index < 0` と `cell_index > cell_count` は owner-bearing typed error であり、completed mask や `StepBudgetExhausted` へ変換してはいけない。

edge read は F5ll writer の nested F5lk edge owner から行う。read 前に F5lk edge owner invariant と edge Vec len/cap を再検査し、negative index、out-of-range、missing slot、storage mismatch を typed error として返す。zero-edge glyph では edge crossing count が 0 になり、nonzero cell count がある場合でも通常の sample loop が 0 coverage cell を push する。

coverage は F5be と同じ doubled-coordinate integer sample space で計算する。line crossing は strict y activation と i64 cross product を用いる。quadratic edge は `quadratic_segment_count` による t 分割で source / control / end を評価し、各 segment を同じ line crossing helper へ渡す。inside 判定は crossing count の奇偶で決める。

bounded drain は `cell_index == cell_count` の exact state だけで F5ll completion を呼ぶ。completion が incomplete terminal を返した場合は `CompletionIncomplete` として失敗させる。`StepBudgetExhausted` は未完了かつ budget が尽きた場合だけ返し、step 後は `cell_index` と writer `written_cell_count` がそれぞれ 1 だけ進んだことを検査する。

### SFNT simple glyph render shadow source blur mask owner boundary

F5ln は F5lm completed shadow source raw coverage mask owner を direct authority とし、raw source coverage に spread と blur を適用して shadow coverage mask owner を作る境界である。この phase は packed alpha mask、resource table、render command、pixel write、platform API、font fallback、2D compositor へ進まない。

F5ln は shadow paint / blend を blur owner に重複保持しない。後続の packing / composition は completed blur owner に残る F5lk edge owner の context から shadow paint / blend / placement metadata を読む。F5ln は F5lm completed owner の `source_shape` と raw source `cells` を読み、completion 時に raw source cells を解放して、completed blur owner には blurred shadow cells だけを残す。

shadow shape は F5lk context の `shadow_extent == spread + blur_radius` から導出する。`padding_px = shadow_extent`、origin は `source_origin_x2/y2 - padding_px * 2`、width / height は `source_width/height + padding_px * 2` とし、すべて i64 roundtrip による checked arithmetic を通す。`sample_scale` と `coverage_max` は source shape からコピーし、`shadow_cell_count == shadow_width_px * shadow_height_px` を検査する。

spread は source coverage への inclusive square max-filter である。`spread_coverage(x, y)` は source logical coordinate `(x, y)` の周囲 `[x - spread, x + spread] x [y - spread, y + spread]` から最大 coverage を返す。outside-source coordinates contribute zero coverage であり、Vec read の前に out-of-source 判定を行う。

blur は spread 後 coverage への inclusive square box filter である。`blurred_coverage(x, y)` は `[x - blur_radius, x + blur_radius] x [y - blur_radius, y + blur_radius]` の `spread_coverage` を合計し、kernel count で整数除算する。平均は truncating integer average である。F5ln は `(2 * spread + 1)^2`、`(2 * blur_radius + 1)^2`、`blur_kernel_count * coverage_max` を checked arithmetic で検査し、blur accumulation が i32 に収まることを要求する。

build owner は F5lm completed coverage owner、derived shadow shape、output cell Vec、`cell_index` を持つ。start は F5lm completed owner invariant、F5lk context / `shadow_extent` invariant、source shape arithmetic、raw source cells len/cap、kernel bounds を再検査してから、shadow cell count と等しい capacity の output Vec を確保する。step は 1 shadow cell を計算して push し、push failure では returned Vec と unchanged `cell_index` を owner-bearing error として返す。

bounded drain は `cell_index == shadow_cell_count` の exact state だけで completion を呼ぶ。未完了で budget が尽きた場合は `StepBudgetExhausted` を返す。step 後は `cell_index` と output cells len がそれぞれ 1 だけ進んだことを検査する。completion は exact full でなければ `CompletionIncomplete` とし、成功時は raw source cells を解放して completed blur owner を返す。

### SFNT simple glyph render shadow source packed mask owner boundary

F5lo は F5ln completed shadow source blur mask owner を direct authority とし、blurred coverage cells を shadow composition が読める alpha cells へ正規化する境界である。この phase は composition、resource table、render command、pixel write、platform API、font fallback、2D compositor へ進まない。

F5lo は shadow paint / blend を packed owner に重複保持しない。後続の composition は completed packed owner に残る F5lk edge owner の context から shadow paint / blend / placement metadata を読む。F5lo は F5ln completed owner の `shadow_shape` と raw blurred `cells` を読み、completion 時に raw blurred cells を解放して、completed packed owner には alpha cells だけを残す。

F5lo normalizes each blurred coverage cell by `alpha = (coverage * alpha_max) / coverage_max` using truncating integer division. `alpha_max` は positive でなければならない。start と step は `coverage_max * alpha_max` と `coverage * alpha_max` が i32 に収まることを検査し、raw blurred coverage が `0..coverage_max` に入ることを要求する。

pack owner は F5ln completed blur owner、alpha cell Vec、config、`cell_index` を持つ。start は F5ln completed owner invariant、`alpha_max > 0`、raw blur cell count / Vec len/cap、alpha scale overflow を再検査してから、shadow cell count と等しい capacity の alpha Vec を確保する。step は 1 raw blurred cell を読み、alpha に正規化して push し、push failure では returned Vec と unchanged `cell_index` を owner-bearing error として返す。

completion は `cell_index == shadow_cell_count` の exact state だけで成功する。成功時は F5ln blur owner を分解し、raw blurred cells を free して、F5lk edge owner、source shape、shadow shape、alpha cells、cell count、alpha max を持つ completed packed owner を返す。completed owner invariant は nested F5lk edge authority、cached source shape、derived shadow shape、alpha max、alpha Vec len/cap を再検査する。

F5lo は generic F5be packed mask owner、stroke packed mask owner、fill alpha mask owner、composition order、render command、resource table、software surface、platform/backend API、font fallback、shadow rasterizer、2D compositor を呼ばない。

### SFNT simple glyph render shadow source composition order boundary

F5lp は F5lo completed shadow source packed mask owner を direct authority とし、shadow source contribution が source paint より前に合成される順序だけを owner 化する境界である。この phase は fill/stroke glyph paint composition、sample cursor、resource table、render command、pixel write、platform API、font fallback、2D compositor へ進まない。

F5lp owner は F5lo owner を所有したまま、F5lk context 由来の `source_placement_origin`、`shadow_offset`、`shadow_extent`、`shadow_paint`、`blend` を downstream 用の固定証跡として保持する。`shadow_order = 0`、`source_order = 1` を必須とし、shadow contribution を先に、source paint を後に置く。

start は F5lo completed owner invariant と nested F5lk edge owner invariant を再検査する。F5lo invariant 失敗時は lower packed mask error kind を `packed_error` として保持する。F5lo invariant が nested edge invalidity を `EdgeOwnerInvariantFailed` に畳んだ場合も、F5lp は nested edge invariant を再実行し、具体的な lower edge error kind を `edge_error` として併せて保持する。`blend` は F5lk の SourceOver-only support helper で検査する。

completed owner invariant は F5lo owner invariant、nested F5lk edge owner invariant、F5lk context の placement / shadow metadata / blend と owner に固定した値の一致、SourceOver-only support、`shadow_order = 0`、`source_order = 1` を再検査する。

F5lp は F5lo owner の alpha cells を再パックせず、fill / stroke owner を消費せず、F5lg / F5lh の paint composition helper を再利用しない。sample cursor、resource reservation、render command、software surface、platform/backend API、shadow rasterizer、2D compositor も呼ばない。

### SFNT simple glyph render shadow source sample cursor boundary

F5lq は F5lp completed shadow source composition order owner を direct authority とし、shadow alpha mask を cell ごとの sample stream として読み出す境界である。この phase はまだ resource reservation、render command、pixel write、platform API、font fallback、2D compositor へ進まない。

sample は value-only であり、`position`、`alpha`、`alpha_max`、`shadow_paint`、`blend`、`shadow_order`、`source_order` を持つ。cursor は F5lp owner と `cell_index` を所有するため、cursor、start error、step error、terminal は `Clone` / `Copy` を実装しない。

cursor start と step は最初に F5lp completed owner invariant を再検査する。失敗時は F5lq error kind を `CompositionOrderInvariantFailed` とし、lower F5lp error kind を `order_error` として保持する。これにより、F5lo/F5lk 由来の根本原因を F5lq で単なる sample cursor failure に潰さない。

shadow storage invariant は F5lp owner 内の F5lo packed mask owner を参照し、次を再検査する。

```text
shadow_shape.width_px > 0
shadow_shape.height_px > 0
shadow_shape.sample_scale > 0
shadow_shape.coverage_max == sample_scale * sample_scale
shadow_shape.cell_count == width_px * height_px
alpha_max > 0
owner.cell_count == shadow_shape.cell_count
alpha_cells.len == shadow_shape.cell_count
alpha_cells.cap == shadow_shape.cell_count
```

cursor bounds は fail-closed に扱う。

```text
cell_index < 0          -> CellIndexNegative
cell_index > cell_count -> CellIndexOutOfRange
cell_index == cell_count -> Completed owner
cell_index < cell_count -> read sample
```

sample position は F5lo の shadow shape local cell から、F5lp に固定された source placement と shadow extent を使って作る。

```text
source_placement_origin + (local_x - shadow_extent, local_y - shadow_extent)
```

`local_y = cell_index / width_px`、`local_x = cell_index - local_y * width_px` とし、`local_x - shadow_extent`、`local_y - shadow_extent`、origin への加算はすべて i32 checked arithmetic で検査してから `gui_point_new` へ渡す。

sample read は `vec::get` で alpha slot を読み、slot missing、negative alpha、`alpha > alpha_max` を typed error として返す。成功時は F5lp owner に固定された `shadow_paint`、`blend`、`shadow_order`、`source_order` を sample へコピーする。

F5lq は fill / stroke owner、F5lg / F5lh composition helper、resource table、resource reservation、render command、software surface、platform/backend API、shadow rasterizer、2D compositor、Vec allocation / push を呼ばない。

### SFNT simple glyph render shadow source sample command bridge boundary

F5lr は F5lq の sample cursor を authority とし、1 shadow sample を 1 typed `RenderCommand::FillRect` へ変換する境界である。これは shadow contribution command を作る correctness bridge であり、最終的な shadow/source composition order、resource registration、pixel write、software surface、platform API、font fallback、2D compositor を表さない。

現行の `FillRectCommand` は blend mode を payload に持たない。つまり FillRectCommand は blend mode を payload に持たないため、F5lr は `GuiBlendMode::SourceOver` だけを受理し、`Copy` / `Multiply` / `Screen` は `UnsupportedBlendMode` として fail closed に返す。`sample.blend` を黙って捨ててはいけない。

alpha は次の式で scale する。

```text
command_alpha = sample.alpha * shadow_paint.alpha / sample.alpha_max
```

ただし `cast i32 u8` の前に次を検査する。

```text
sample.alpha_max <= 0 -> InvalidAlphaMax
sample.alpha < 0 -> AlphaNegative
sample.alpha > sample.alpha_max -> AlphaExceedsMax
sample.alpha * shadow_paint.alpha overflow -> PaintAlphaMultiplyOverflow
scaled alpha not in 0..255 -> ScaledAlphaOutOfRange
```

`sample.alpha == 0` または `shadow_paint.alpha == 0` は透明な `FillRect` command を返す。silent skip や no-op にしてはいけない。

cursor command step は F5lp completed owner invariant を最初に再検査する。失敗時は F5lr error kind を `SampleCursorFailed CompositionOrderInvariantFailed` とし、lower F5lp error kind を `order_error` として保持する。storage / read / command conversion failure では `order_error = None` のままにする。

`cell_index == cell_count` は `read` より先に `Completed owner` として扱う。`cell_index > cell_count` は completion ではなく error である。`cell_index < cell_count` の場合は、F5lq cursor を参照で `read` し、command 変換が成功してから owner を取り出して next cursor を作る。command conversion failure は元 cursor と `rejected_sample = Some sample` を error に保持し、cursor を進めない。

F5lr は F5lq の owning `sample_cursor_step` を呼ばない。F5lr の `FillRect` は shadow contribution command だけであり、F5lp の `shadow_order` / `source_order` を command に encode しない。最終的な shadow/source ordering と resource/compositor integration は後続境界で扱う。

F5lr は次を呼ばない。

```text
F5lq owning step
fill / stroke owner
F5lg / F5lh composition helper
resource table / reservation
software surface
DrawTarget / RenderTarget
platform / host APIs
font fallback
shadow rasterizer
2D compositor
```

### SFNT simple glyph render shadow source resource reservation boundary

F5ls は F5lp completed shadow source composition order owner を、F5bk の `AlphaMaskId` と同じ owner-bearing reservation value に束ねる内部境界である。これは F5lr の per-sample `FillRect` bridge とは別の resource path であり、F5lr cursor / command payload を authority にしない。

この phase は resource table 登録ではない。`RenderCommand::AlphaMaskRect` を発行せず、renderer / host / platform へは渡さず、shadow mask storage が backend で解決可能であることも証明しない。`AlphaMaskId` について証明するのは raw value が nonzero であり、completed owner と同じ owner-bearing value に保持されていることだけである。

F5ls が作る成功 value は次である。

```text
GuiSfntSimpleGlyphRenderShadowSourceResourceReservationConfig:
    mask_id AlphaMaskId

GuiSfntSimpleGlyphRenderShadowSourceResourceReservationOwner:
    owner GuiSfntSimpleGlyphRenderShadowSourceCompositionOrderOwner
    mask_id AlphaMaskId
    rect GuiRect
    paint GuiPaint
    shadow_order i32
    source_order i32
```

config は value-only で `Clone` / `Copy` を持つ。reservation owner と start error は F5lp owner を保持するため `Clone` / `Copy` を持たない。

validation は fail closed である。

```text
AlphaMaskId.raw <= 0 -> InvalidMaskId
F5lp composition order invariant failure -> CompositionOrderInvariantFailed with lower order_error
shadow_shape.width_px <= 0 -> ShadowShapeInvalidWidth
shadow_shape.height_px <= 0 -> ShadowShapeInvalidHeight
shadow_shape.sample_scale <= 0 -> ShadowShapeInvalidSampleScale
shadow_shape.coverage_max != sample_scale * sample_scale -> ShadowShapeCoverageMaxMismatch
shadow_shape.cell_count != width_px * height_px -> ShadowShapeCellCountMismatch
owner.alpha_max <= 0 -> InvalidAlphaMax
owner.cell_count != shadow_shape.cell_count -> ShadowAlphaCellCountMismatch
owner.alpha_cells.len != shadow_shape.cell_count -> ShadowAlphaStorageLenMismatch
owner.alpha_cells.cap != shadow_shape.cell_count -> ShadowAlphaStorageCapacityMismatch
owner.blend != SourceOver -> UnsupportedBlendMode
source_placement_origin.x - shadow_extent overflow -> RectXOverflow
source_placement_origin.y - shadow_extent overflow -> RectYOverflow
```

成功時の `rect` は F5lp owner の `source_placement_origin - shadow_extent` を左上とし、shadow shape の width / height を size とする。右端 / 下端 overflow、id uniqueness、table lookup、host upload、renderability は後続境界の責務である。`paint` は F5lp owner の `shadow_paint`、`shadow_order` / `source_order` は F5lp owner の order metadata をそのまま保持する。F5ls は alpha Vec を copy しない。

F5ls は次を呼ばない。

```text
F5lq cursor start / read / step
F5lr sample command bridge
render_command_alpha_mask_rect
render_command_fill_rect
resource table registration
Vec push / owner-bearing Vec payload
DrawTarget / RenderTarget
platform / host / backend API
Canvas / DOM / minifb
font fallback
zero-fill fallback
shadow rasterizer
software surface
2D compositor drain
```

### SFNT simple glyph render shadow source resource table boundary

F5lt は F5ls の `GuiSfntSimpleGlyphRenderShadowSourceResourceReservationOwner` を消費し、shadow source alpha mask id を metadata-only table に登録する内部 alloc/font 境界である。この phase は host-visible resource 登録ではない。`RenderCommand::AlphaMaskRect` を発行せず、renderer / host / platform へ storage を渡さず、shadow mask が presentation layer で解決可能であることも証明しない。

table は `AlphaMaskId`、rect、paint、width、height、cell count、alpha max、shadow/source order だけを持つ index である。shadow alpha storage owner は table の `Vec` へ入れず、成功 owner が table owner と registered resource owner を同時に保持する。これにより、metadata だけが残り storage owner を失う partial registration を禁止する。

```text
GuiSfntSimpleGlyphRenderShadowSourceResourceRecord:
    mask_id AlphaMaskId
    rect GuiRect
    paint GuiPaint
    width_px i32
    height_px i32
    cell_count i32
    alpha_max i32
    shadow_order i32
    source_order i32

GuiSfntSimpleGlyphRenderShadowSourceResourceTableOwner:
    records Vec ResourceRecord

GuiSfntSimpleGlyphRenderShadowSourceRegisteredResourceOwner:
    reservation GuiSfntSimpleGlyphRenderShadowSourceResourceReservationOwner
    record ResourceRecord

GuiSfntSimpleGlyphRenderShadowSourceResourceTableRegistrationOwner:
    table GuiSfntSimpleGlyphRenderShadowSourceResourceTableOwner
    resource GuiSfntSimpleGlyphRenderShadowSourceRegisteredResourceOwner
```

registration は push 前に次を検査する。

```text
AlphaMaskId.raw <= 0 -> InvalidMaskId
F5lp composition order invariant failure -> CompositionOrderInvariantFailed with lower order_error
shadow storage invariant mismatch -> corresponding F5ls storage error
blend != SourceOver -> UnsupportedBlendMode
rect derivation overflow -> RectXOverflow / RectYOverflow
reservation rect != F5lp-derived rect -> RectMetadataMismatch
reservation paint != F5lp shadow paint -> PaintMetadataMismatch
reservation shadow_order != F5lp shadow_order -> ShadowOrderMetadataMismatch
reservation source_order != F5lp source_order -> SourceOrderMetadataMismatch
table already contains mask_id -> DuplicateMaskId
Vec push failure -> TablePushFailed with storage_error
```

`lookup` は metadata record だけを返す。これは id が table 内で一意に登録されていることを示すだけで、storage の借用、host upload、texture availability、renderability を示さない。missing resource、unsupported backend、transport failure は後続 renderer / host layer が `Result` で返す。

成功 owner は callback 型の continuation により updated table owner と registered resource owner を同時に次境界へ渡す。error recovery も table owner と reservation owner を同時に保持する rejected owner を経由し、table だけ、または reservation だけを消費回収する accessor は持たない。

F5lt は次を呼ばない。

```text
F5lq cursor start / read / step
F5lr sample command bridge
render_command_alpha_mask_rect
render_command_fill_rect
DrawTarget / RenderTarget
platform / host / backend API
Canvas / DOM / minifb
font fallback
zero-fill fallback
shadow rasterizer
software surface
owner-bearing Vec payload
alpha Vec copy
2D compositor drain
```

### SFNT simple glyph render shadow source prepared command boundary

F5lu は F5lt の registered resource owner を消費し、`RenderCommand::AlphaMaskRect` を作るための metadata を再検証したうえで、resource owner と command を同じ prepared owner に閉じ込める内部 alloc/font 境界である。この phase は command stream emission ではない。`RenderCommand` は Copy value なので、raw command を accessor や任意 callback で外へ出すと resource owner を失った dangling `AlphaMaskId` command を作れる。したがって F5lu は raw command escape を禁止する。

```text
GuiSfntSimpleGlyphRenderShadowSourceResourcePreparedCommandOwner:
    resource GuiSfntSimpleGlyphRenderShadowSourceRegisteredResourceOwner
    command RenderCommand

GuiSfntSimpleGlyphRenderShadowSourceResourcePreparedCommandError:
    kind GuiSfntSimpleGlyphRenderShadowSourceResourcePreparedCommandErrorKind
    resource GuiSfntSimpleGlyphRenderShadowSourceRegisteredResourceOwner
    order_error Option GuiSfntSimpleGlyphRenderShadowSourceCompositionOrderStartErrorKind
```

prepare は次の順で実行する。

```text
1. registered resource の stored record を読む
2. AlphaMaskId.raw <= 0 を InvalidMaskId として拒否する
3. internal reservation から expected record を再導出する
4. F5lp invariant failure は CompositionOrderInvariantFailed と lower order_error を保持する
5. F5ls storage / SourceOver / rect / paint / order metadata の不一致を typed error にする
6. stored record と expected record の mask id、rect、paint、width、height、cell count、alpha max、shadow_order、source_order を比較する
7. 一致した場合だけ render_command_alpha_mask_rect を呼ぶ
8. 返った RenderCommand は prepared owner の内部に保存する
```

prepared owner は `RenderCommand` を返す accessor、borrow accessor、または arbitrary callback helper を持たない。command は後続の formal transport / drain owner が resource lifetime と command lifetime を同時に所有する境界でだけ消費する。error path も command を保持せず、registered resource owner と lower `order_error` evidence を typed error から回収または free できる形にする。

F5lu は次を呼ばない。

```text
render_command_fill_rect
F5lq cursor start / read / step
F5lr sample command bridge
resource table lookup / registration / push
DrawTarget / RenderTarget
platform / host / backend API
Canvas / DOM / minifb
font fallback
zero-fill fallback
shadow rasterizer
software surface
owner-bearing Vec payload
alpha Vec copy
tile / bitmap transport
2D compositor drain
```

### SFNT simple glyph render shadow source software drain-start boundary

F5lv は F5lu の prepared command owner と `GuiRgba8888SoftwareSurfaceOwner` を同時に消費し、後続の bounded shadow SourceOver drain step が使う cursor owner を作る内部 alloc/font 境界である。この phase は pixel write、SourceOver 合成、dirty region 作成、tile / bitmap transport、host present、2D compositor drain ではない。

```text
GuiSfntSimpleGlyphRenderShadowSourceSoftwareDrainOwner:
    prepared GuiSfntSimpleGlyphRenderShadowSourceResourcePreparedCommandOwner
    surface GuiRgba8888SoftwareSurfaceOwner
    cell_index i32

GuiSfntSimpleGlyphRenderShadowSourceSoftwareDrainStartError:
    kind GuiSfntSimpleGlyphRenderShadowSourceSoftwareDrainErrorKind
    prepared GuiSfntSimpleGlyphRenderShadowSourceResourcePreparedCommandOwner
    surface GuiRgba8888SoftwareSurfaceOwner
    order_error Option GuiSfntSimpleGlyphRenderShadowSourceCompositionOrderStartErrorKind
```

start validation は次の順で実行する。

```text
1. prepared owner 内の registered resource と surface owner を借用する
2. internal reservation から shadow source resource record を再導出する
3. F5lp invariant failure は CompositionOrderInvariantFailed と lower order_error を保持する
4. stored record と expected record を F5lu record equality で比較する
5. width / height / cell_count / alpha_max を再検証する
6. private command validation helper 内だけで prepared owner の command field を読み、AlphaMaskRect だけを受理する
7. command の mask id、rect、paint を rederived record と比較する
8. rect origin / size / checked right-bottom / surface containment を検査する
9. 成功後だけ cell_index = 0 の drain owner を返す
```

start error と rejected owner は prepared owner と surface owner を pair のまま回収する。prepared owner だけ、surface owner だけを取り出す consuming split accessor は持たない。`order_error` は Copy metadata なので start error から借用 accessor で読めるが、rejected recovery callback は owner pair だけを返し、raw command や lower error を command transport authority として渡さない。

F5lv は次を呼ばない。

```text
gui_rgba8888_software_surface_write_pixel
gui_rgba8888_software_surface_read_pixel
gui_rgba8888_source_over_alpha_mask
render_command_fill_rect
F5lq cursor start / read / step
F5lr sample command bridge
resource table lookup / registration / push
DrawTarget / RenderTarget
platform / host / backend API
Canvas / DOM / minifb
font fallback
zero-fill fallback
dirty region
tile / bitmap transport
2D compositor drain
```

### SFNT simple glyph render shadow source software drain-step boundary

F5lw は F5lv の drain owner を bounded work slice として進め、shadow source alpha mask を RGBA8888 software surface へ SourceOver 合成する境界である。この phase の one-cell step は alloc 内の software surface mutation までに限定し、dirty region metadata、tile / bitmap transport、host present、2D compositor drain へは進まない。

```text
GuiSfntSimpleGlyphRenderShadowSourceSoftwareDrainCompletedOwner:
    prepared GuiSfntSimpleGlyphRenderShadowSourceResourcePreparedCommandOwner
    surface GuiRgba8888SoftwareSurfaceOwner
    dirty DirtyRegion

GuiSfntSimpleGlyphRenderShadowSourceSoftwareDrainTerminal:
    Completed GuiSfntSimpleGlyphRenderShadowSourceSoftwareDrainCompletedOwner
    StepBudgetExhausted GuiSfntSimpleGlyphRenderShadowSourceSoftwareDrainOwner

GuiSfntSimpleGlyphRenderShadowSourceSoftwareDrainStepError:
    kind GuiSfntSimpleGlyphRenderShadowSourceSoftwareDrainErrorKind
    owner GuiSfntSimpleGlyphRenderShadowSourceSoftwareDrainOwner
    order_error Option GuiSfntSimpleGlyphRenderShadowSourceCompositionOrderStartErrorKind
```

`owner_step_once` は 1 cell だけを処理する。最初に F5lv の start validation を再実行し、lower F5lp `order_error` を step error に保持する。次に record を再導出し、`cell_index`、alpha cell、pixel position、destination pixel、SourceOver result を順に検査する。prepared / surface owner は write 直前まで move しない。write failure では `GuiRgba8888SoftwareSurfaceWriteError` から surface owner を回収し、同じ `cell_index` の owner-bearing step error として返す。write 成功後だけ `cell_index + 1` へ進める。

`to_complete_budget` は `cell_index == cell_count` を budget 検査より先に completed とする。未完了で `remaining_steps <= 0` なら `InvalidBudget`、正の budget で少なくとも 1 cell 進んだが completed に達していない場合だけ `StepBudgetExhausted` を返す。completed owner は F5lx で追加された dirty metadata も保持するが、pixel mutation 自体は F5lw の bounded SourceOver step に限定する。

F5lw の one-cell step は `gui_rgba8888_software_surface_read_pixel`、`gui_rgba8888_software_surface_write_pixel`、`gui_rgba8888_source_over_alpha_mask` だけを software drain のために使える。F5lq sample cursor、F5lr sample command bridge、`render_command_fill_rect`、raw `RenderCommand` accessor、resource table lookup / register / mutation、dirty region helper、DrawTarget / RenderTarget、platform / host / backend API、Canvas / DOM / minifb、font fallback、zero-fill fallback、tile / bitmap transport、2D compositor drain は使わない。dirty metadata は F5lx の completion branch だけで checked constructor を通して追加する。

### SFNT simple glyph render shadow source software drain dirty-region completion boundary

F5lx は F5lw の completed authority に、present / tile transport へ進むための dirty metadata を追加する境界である。この phase でも Web / Native / bare / headless backend へ present しない。正式な tile / bitmap transport、複数 dirty region の集約、FHD 60fps batching、host present、2D compositor drain は後続 phase の責務である。

completed owner は prepared owner、surface owner、dirty region を同時に保持する。

```text
GuiSfntSimpleGlyphRenderShadowSourceSoftwareDrainCompletedOwner:
    prepared GuiSfntSimpleGlyphRenderShadowSourceResourcePreparedCommandOwner
    surface GuiRgba8888SoftwareSurfaceOwner
    dirty DirtyRegion
```

`dirty` は `DirtyRegion` の Copy metadata であるため、borrowed accessor で読むことを許す。一方で `prepared` と `surface` の split accessor は引き続き禁止する。surface が必要な場合は completed owner を消費し、prepared owner を free して surface owner を返す finish helper を使う。presentation に dirty region が必要な caller は、finish helper の前に dirty accessor で value を読む。

dirty region は F5lw で再導出した shadow source resource record の rect から `dirty_region_rect_checked` で作る。F5lv/F5lw の start validation により rect / surface containment はすでに検査済みだが、dirty metadata の authority は `core/gui/dirty_region` の checked constructor である。`dirty_region_rect_checked` が失敗した場合、Full や Empty へ silent conversion せず、`DirtyRegionInvalid` の owner-bearing step error として元の drain owner を返す。lower F5lp `order_error` evidence は既存の validation / record rederive failure で保持し、dirty construction failure に対して合成しない。

completion branch の順序は次とする。

```text
1. prepared / surface / command / record / rect / bounds を再検証する
2. cell_index == cell_count を確認する
3. record rect から dirty_region_rect_checked で DirtyRegion を作る
4. dirty 作成が成功した後だけ owner から prepared / surface を取り出す
5. prepared + surface + dirty を completed owner に入れる
```

F5lx は F5lq sample cursor、F5lr command bridge、old FillRect bridge、raw `RenderCommand` accessor、DrawTarget、RenderTarget、Canvas、DOM、minifb、platform / host API、tile / bitmap publish、font fallback、zero-fill fallback、silent no-op、unchecked dirty region fallback、2D compositor drain を使わない。

### SFNT simple glyph render software drain dirty-owner bridge boundary

F5ly は F5br の fill completed owner と F5lx の shadow completed owner を、render2d の `GuiRgba8888SoftwareSurfaceDirtyOwner` へ渡す bridge boundary である。これは 2D compositor drain 本体、bitmap frame prepare、row byte copy、tile / RLE transport、host present、platform backend ではない。

fill / shadow の completed owner は `prepared + surface + dirty` を同時に保持する。bridge は dirty value を borrowed accessor で読み、`dirty_regions_push_region_checked dirty_regions_empty dirty` を先に通して fixed-capacity `DirtyRegionSet` を作る。dirty set 化が失敗した場合は、元の completed owner を owner-bearing bridge error に保持し、prepared / surface を move しない。

成功時だけ completed owner を consume し、既存 `completed_owner_finish_surface` helper で prepared side を free して surface owner を取り出し、`GuiRgba8888SoftwareSurfaceDirtyOwner surface next_dirty` を作る。この順序により、dirty aggregation 失敗で completed owner を失わず、success path だけが render2d の dirty owner boundary へ進む。

bridge error は fill / shadow で別型にし、`Clone` / `Copy` を実装しない。error free は completed owner free に委譲し、surface free failure を握りつぶさない。F5ly は `dirty_regions_push_unchecked`、`dirty_region_merge`、unchecked dirty fallback、`gui_rgba8888_bitmap_frame_prepare`、row byte storage、tile / RLE、publish / present、Canvas / DOM / minifb、platform / host API、fallback / silent no-op を使わない。

### Render2d compositor frame entry boundary

F5lz は F5ly が返す `GuiRgba8888SoftwareSurfaceDirtyOwner` を、2D compositor drain の最初の entry owner へ正規化する boundary である。これは compositor drain の全完了ではなく、既存の `gui_rgba8888_bitmap_frame_prepare`、`gui_rgba8888_row_batch_plan_prepare`、`gui_rgba8888_row_batch_cursor_start` を順に接続し、後続の row batch drain が消費できる `GuiRgba8888CompositorFrameEntryOwner` を作る入口である。

F5lz の config は `frame_id` と `max_rows_per_batch` だけを持つ。`frame_id <= 0` や `max_rows_per_batch <= 0` は ownerless error へ逃がさず、Copy config aggregate を lower prepare へ渡し、lower の owner-bearing error から最終的に `GuiRgba8888SoftwareSurfaceDirtyOwner` を回収する。error kind は `BitmapFramePrepareFailed`、`RowBatchPlanPrepareFailed`、`RowBatchCursorStartFailed` に分け、lower kind と coarse `GuiError` category を保持する。row plan 以降の失敗では、bitmap frame / row batch plan が保持する dirty metadata を surface owner より先に読み、dirty owner boundary へ戻してから caller へ返す。

success metadata は `gui_rgba8888_row_batch_cursor_start plan` の前に plan から Copy value として読む。metadata は frame id、width、height、row_start、row_count、batch_count、max_rows_per_batch を保持する。success path だけが plan owner を cursor owner へ move し、entry owner は cursor owner と metadata を保持する。

F5lz は row batch drain、row batch range、row byte storage、tile plan / payload、RLE encode、std present、host import、video memory、Canvas / DOM / minifb、platform API、fallback / silent no-op へ進まない。

### Render2d compositor batch drain boundary

F5ma は F5lz の `GuiRgba8888CompositorFrameEntryOwner` を、F5bx の `gui_rgba8888_row_batch_drain_budget` へ 1 回だけ委譲する compositor batch drain continuation boundary である。これは row batch cursor の status / next batch / progress invariant を再実装する phase ではなく、lower row batch drain の terminal / error に F5lz metadata を保持して、scheduler continuation が compositor entry owner として戻れるようにする phase である。

F5ma の terminal は `GuiRgba8888CompositorBatchDrainTerminal` であり、`Completed` / `StepBudgetExhausted` の status、lower `GuiRgba8888RowBatchDrainTerminal`、`GuiRgba8888CompositorFrameEntryMetadata` を保持する。error は `GuiRgba8888CompositorBatchDrainError` であり、`RowBatchDrainFailed lower_kind`、coarse `GuiError` category、lower owner-bearing drain error、metadata を保持する。terminal / error は Clone / Copy を実装しない。status、error kind、metadata は Copy value である。

F5ma は entry owner を cursor へ分解する前に metadata を Copy value として読む。terminal / error から entry owner を再構成するときも、lower terminal / error を消費する前に wrapper metadata を読む。empty dirty cursor は lower drain の契約どおり負 budget でも Completed になり、ready cursor への負 budget は InvalidBudget の owner-bearing error になる。

F5ma は row batch range、row byte storage、tile plan / payload、RLE、std present、host import、video memory、Canvas / DOM / minifb、platform API、fallback / silent no-op へ進まない。row batch range 以降の payload transport と std present は後続の compositor drain continuation boundary で扱う。

### Render2d compositor batch range boundary

F5mb は F5lz の `GuiRgba8888CompositorFrameEntryOwner` を、F5bw の `gui_rgba8888_row_batch_cursor_next_batch` と F5by の `gui_rgba8888_row_batch_range_prepare` へ 1 回ずつ通す compositor batch range bridge である。これは row byte storage や tile / RLE payload を作る phase ではなく、1 batch 分の row range metadata を compositor metadata と束ねる phase である。

F5mb の success owner は `GuiRgba8888CompositorBatchRangeOwner` であり、lower `GuiRgba8888RowBatchRangeOwner` と `GuiRgba8888CompositorFrameEntryMetadata` を保持する。error は `GuiRgba8888CompositorBatchRangeError` であり、`CursorNextBatchFailed lower_kind` または `RowBatchRangePrepareFailed lower_kind`、coarse `GuiError` category、回収済み `GuiRgba8888CompositorFrameEntryOwner` を保持する。success owner / error は Clone / Copy を実装しない。error kind と metadata は Copy value である。

F5mb は entry owner を cursor へ分解する前に metadata を Copy value として読む。cursor next-batch failure では lower step error から kind / category を読んでから cursor owner を entry owner へ正規化し、range prepare failure では lower prepare error から kind / category を読んでから batch owner を cursor、さらに entry owner へ正規化する。complete cursor は normal terminal へ変換せず、lower `CursorIndexPastEnd` を `CursorNextBatchFailed` として保持した owner-bearing error で返す。

F5mb は row byte storage、tile plan / payload、RLE、std present、host import、video memory、Canvas / DOM / minifb、platform API、fallback / silent no-op へ進まない。row byte storage 以降の payload transport と std present は後続の compositor continuation boundary で扱う。

### Render2d compositor byte storage boundary

F5mc は F5mb の `GuiRgba8888CompositorBatchRangeOwner` を、F5bz の `gui_rgba8888_row_byte_storage_prepare` へ 1 回だけ通す compositor byte storage bridge である。これは row tile plan、tile payload、RLE、std present を作る phase ではなく、1 batch 分の copied row byte storage owner を compositor metadata と束ねる phase である。

F5mc の success owner は `GuiRgba8888CompositorByteStorageOwner` であり、lower `GuiRgba8888RowByteStorageOwner` と `GuiRgba8888CompositorFrameEntryMetadata` を保持する。prepare error は `GuiRgba8888CompositorByteStoragePrepareError` であり、`RowByteStoragePrepareFailed lower_kind`、coarse `GuiError` category、回収済み `GuiRgba8888CompositorBatchRangeOwner` を保持する。finish error は `GuiRgba8888CompositorByteStorageFinishError` であり、`RowByteStorageFinishFailed lower_kind`、`BackendFailure` category、回収済み `GuiRgba8888CompositorFrameEntryOwner` を保持する。success owner / prepare error / finish error は Clone / Copy を実装しない。error kind と metadata は Copy value である。

F5mc は compositor range owner を lower range owner へ分解する前に metadata を Copy value として読む。prepare failure では lower prepare error から kind / category を読んでから range owner を compositor batch range owner へ正規化する。finish では lower storage owner を消費する前に metadata を Copy value として読み、lower finish failure でも returned cursor を compositor frame entry owner へ戻す。`owner_free` は finish failure と finish 成功後の entry free failure を別の free error kind として返す。

F5mc は checked byte count / byte read 以外の storage accessor を公開せず、raw `RegionToken` / `MemPtr`、row tile、RLE、std present、host import、video memory、Canvas / DOM / minifb、platform API、fallback / silent no-op へ進まない。row tile 以降の payload transport と std present は後続 boundary で扱う。

### Render2d compositor tile plan boundary

F5md は F5mc の `GuiRgba8888CompositorByteStorageOwner` を、F5ca の `gui_rgba8888_row_tile_plan_prepare` へ 1 回だけ通す compositor tile plan bridge である。これは tile payload、RLE、std present を作る phase ではなく、1 batch 分の lower row tile plan owner を compositor metadata と束ねる phase である。

F5md の success owner は `GuiRgba8888CompositorTilePlanOwner` であり、lower `GuiRgba8888RowTilePlanOwner` と `GuiRgba8888CompositorFrameEntryMetadata` を保持する。prepare error は `GuiRgba8888CompositorTilePlanPrepareError` であり、`RowTilePlanPrepareFailed lower_kind`、coarse `GuiError` category、回収済み `GuiRgba8888CompositorByteStorageOwner` を保持する。finish error は `GuiRgba8888CompositorTilePlanFinishError` であり、`ByteStorageFinishFailed lower_kind`、coarse `GuiError` category、回収済み `GuiRgba8888CompositorFrameEntryOwner` を保持する。success owner / prepare error / finish error は Clone / Copy を実装しない。error kind と metadata は Copy value である。

F5md は compositor byte storage owner を lower byte storage owner へ分解する前に metadata を Copy value として読む。prepare failure では lower row tile plan prepare error から kind / category を読んでから lower byte storage owner を `GuiRgba8888CompositorByteStorageOwner` へ正規化し、prepare error は `kind/category/storage` を持つ。descriptor access は `gui_rgba8888_row_tile_plan_descriptor_at` に委譲し、storage-relative descriptor metadata だけを返す。finish では lower tile plan owner を消費する前に metadata を Copy value として読み、lower byte storage owner に戻してから F5mc の finish entry recovery へ委譲する。`owner_free` は finish failure と finish 成功後の entry free failure を別の free error kind として返す。

F5md は lower `gui_rgba8888_row_byte_storage_validate_authority` を直接呼ばず、authority validation は F5ca の prepare / `descriptor_at` に任せる。F5md は row tile storage ref、byte read、tile payload、RLE、std present、host import、video memory、Canvas / DOM / minifb、platform API、fallback / silent no-op へ進まない。この phase は no RLE / host present の tile plan metadata bridge で止まり、payload transport と std present は後続 boundary で扱う。

### Render2d compositor tile payload boundary

F5me は F5md の `GuiRgba8888CompositorTilePlanOwner` を、F5cb の `gui_rgba8888_row_tile_payload_prepare` へ 1 回だけ通す compositor tile payload bridge である。これは tile-relative byte payload view を作る phase であり、RLE encode、std present、host present、platform backend、fallback / silent no-op を作る phase ではない。

F5me の success owner は `GuiRgba8888CompositorTilePayloadOwner` であり、lower `GuiRgba8888RowTilePayloadOwner` と `GuiRgba8888CompositorFrameEntryMetadata` を保持する。prepare error は `GuiRgba8888CompositorTilePayloadPrepareError` であり、`RowTilePayloadPrepareFailed lower_kind`、coarse `GuiError` category、回収済み `GuiRgba8888CompositorTilePlanOwner` を保持する。finish error は `GuiRgba8888CompositorTilePayloadFinishError` であり、`TilePlanFinishFailed lower_kind`、coarse `GuiError` category、回収済み `GuiRgba8888CompositorFrameEntryOwner` を保持する。success owner / prepare error / finish error は Clone / Copy を実装しない。error kind と metadata は Copy value である。

F5me は compositor tile plan owner を lower tile plan owner へ分解する前に metadata を Copy value として読む。prepare failure では lower row tile payload prepare error から kind / category を読んでから lower tile plan owner を `GuiRgba8888CompositorTilePlanOwner` へ正規化し、prepare error は `kind/category/plan` を持つ。descriptor / plan metadata は lower checked helper に委譲し、tile-relative byte read は lower `gui_rgba8888_row_tile_payload_byte_at` へ委譲する。finish では lower payload owner を消費する前に metadata を Copy value として読み、lower tile plan owner に戻してから F5md の finish entry recovery へ委譲する。`owner_free` は finish failure と finish 成功後の entry free failure を別の free error kind として返す。

F5me は row tile plan storage ref、direct row byte storage API、raw `RegionToken` / `MemPtr`、RLE、std present、host import、host present、video memory、Canvas / DOM / minifb、platform API、fallback / silent no-op へ進まない。この phase は no RLE / host present の compositor tile payload bridge で止まり、payload transport と std present は後続 boundary で扱う。

### Render2d compositor tile RLE count boundary

F5mf は F5me の `GuiRgba8888CompositorTilePayloadOwner` を、lower `gui_rgba8888_row_tile_rle_cursor_start` と `gui_rgba8888_row_tile_rle_count_start` へ順に 1 回ずつ通す compositor tile RLE count start bridge である。これは RLE cursor と run count owner を compositor metadata と束ねる phase であり、drain、completed count、encode、std present、host present、platform backend、fallback / silent no-op を作る phase ではない。

F5mf の success owner は `GuiRgba8888CompositorTileRleCountOwner` であり、lower `GuiRgba8888RowTileRleCountOwner` と `GuiRgba8888CompositorFrameEntryMetadata` を保持する。start error は `GuiRgba8888CompositorTileRleCountStartError` であり、`CursorStartFailed lower_kind` または `CountStartFailed lower_kind`、coarse `GuiError` category、回収済み `GuiRgba8888CompositorTilePayloadOwner` を保持する。finish error は `GuiRgba8888CompositorTileRleCountFinishError` であり、`PayloadFinishFailed lower_kind`、coarse `GuiError` category、回収済み `GuiRgba8888CompositorFrameEntryOwner` を保持する。success owner / start error / finish error は Clone / Copy を実装しない。error kind と metadata は Copy value である。

F5mf は compositor tile payload owner を lower payload owner へ分解する前に metadata を Copy value として読む。cursor start failure では lower row tile RLE start error から kind / category を読んでから lower row tile payload owner を `GuiRgba8888CompositorTilePayloadOwner` へ正規化し、start error は `kind/category/payload` を持つ。count start failure では lower row tile RLE count error から kind / category を読んでから lower cursor owner を payload owner へ戻し、同じく `kind/category/payload` を持つ。accumulated run count、cursor next pixel index、cursor status accessor は lower count owner helper に委譲する。

finish では owner_finish_payload が metadata を Copy してから lower count owner を消費し、lower cursor owner、lower payload owner の順に戻して `GuiRgba8888CompositorTilePayloadOwner` を復元する。`owner_finish_entry` は F5me の payload finish entry recovery へ委譲し、payload finish failure では lower kind / category を読んでから entry owner を取る。`owner_free` は finish failure と finish 成功後の entry free failure を別の free error kind として返す。

F5mf は row tile RLE drain、count step、completed count、encode cursor / writer / storage / encoded / packet、tile payload direct byte reader、row byte storage、raw `RegionToken` / `MemPtr`、std present、host import、host present、video memory、Canvas / DOM / minifb、platform API、fallback / silent no-op へ進まない。この phase は no drain / encode / present の compositor tile RLE count bridge で止まり、payload transport と std present は後続 boundary で扱う。

### Render2d compositor tile RLE count step boundary

F5mg は F5mf の `GuiRgba8888CompositorTileRleCountOwner` を、lower `gui_rgba8888_row_tile_rle_count_step_budget` へ 1 回だけ渡す compositor tile RLE count step bridge である。これは scheduler slice ごとの count continuation であり、completed count、encode、std present、host present、platform backend、fallback / silent no-op を作る phase ではない。F5mg は no completed / encode / present の boundary で止まる。

F5mg の success terminal は `GuiRgba8888CompositorTileRleCountStep` であり、lower `GuiRgba8888RowTileRleCountStepStatus` と次の `GuiRgba8888CompositorTileRleCountOwner` を保持する。success step / step error は Clone / Copy を実装しない。error kind は `GuiRgba8888CompositorTileRleCountStepErrorKind::CountStepFailed lower_kind` として Copy value で保持する。

F5mg は compositor count owner を lower count owner へ分解する前に metadata を Copy value として読む。lower count step success では lower step から status を読み、lower next count owner を取り出して metadata 付き `GuiRgba8888CompositorTileRleCountOwner` へ戻す。lower count step error では lower kind / category / accumulated run count / cursor next pixel index を読んでから lower cursor owner を取り出し、cursor を payload owner へ戻して `GuiRgba8888CompositorTilePayloadOwner` へ正規化する。F5mg は error 側で fake continuation count owner を作らず、caller が payload owner を free / finish / restart できるようにする。

success step の finish / free は F5mf の count owner finish / free へ委譲する。step error の finish / free は、count owner が存在しないため F5me の tile payload finish / free へ委譲する。F5mg は direct drain、completed count、encode cursor / writer / storage / encoded / packet、tile payload direct byte reader、row byte storage、raw `RegionToken` / `MemPtr`、std present、host import、host present、video memory、Canvas / DOM / minifb、platform API、fallback / silent no-op へ進まない。

### Render2d compositor tile RLE completed count boundary

F5mh は F5mf/F5mg の `GuiRgba8888CompositorTileRleCountOwner` を、lower `gui_rgba8888_row_tile_rle_count_completed_prepare` へ 1 回だけ渡す compositor tile RLE completed count bridge である。これは encoded transport の exact capacity evidence を作る phase であり、count step 再実行、encode、std present、host present、platform backend、fallback / silent no-op を作る phase ではない。F5mh は no count step / encode / present の boundary で止まる。

F5mh の success owner は `GuiRgba8888CompositorTileRleCountCompletedOwner` であり、lower `GuiRgba8888RowTileRleCountCompletedOwner` と copied compositor metadata を保持する。completed owner / completed error は Clone / Copy を実装しない。error kind は `GuiRgba8888CompositorTileRleCountCompletedErrorKind::CompletedPrepareFailed lower_kind` として Copy value で保持する。

F5mh は compositor count owner を lower count owner へ分解する前に metadata を Copy value として読む。lower completed prepare success では lower completed owner を metadata 付き completed owner へ束ねる。lower completed prepare error では lower kind / category / total run count / cursor next pixel index を読んでから lower error の original count owner を取り出し、metadata 付き `GuiRgba8888CompositorTileRleCountOwner` へ戻す。pending cursor は `CountNotCompleted` を wrapped kind として返し、caller が count owner を free / finish / retry できる。

success completed owner と completed error の finish / free は、どちらも metadata 付き count owner へ戻してから F5mf の count owner finish / free へ委譲する。F5mh は count step、direct drain、encode cursor / writer / storage / encoded / packet、tile payload direct byte reader、row byte storage、raw `RegionToken` / `MemPtr`、std present、host import、host present、video memory、Canvas / DOM / minifb、platform API、fallback / silent no-op へ進まない。

### Render2d compositor tile RLE encode seed boundary

F5mi は F5mh の `GuiRgba8888CompositorTileRleCountCompletedOwner` を、lower `gui_rgba8888_row_tile_rle_encode_seed_prepare` へ 1 回だけ渡す compositor tile RLE encode seed bridge である。これは payload seed ownership を compositor metadata 付きで保持する phase であり、cursor restart、encode cursor、writer、storage、packet、std present、host present、platform backend、fallback / silent no-op を作る phase ではない。F5mi は no cursor restart / encode / present の boundary で止まる。

F5mi の success owner は `GuiRgba8888CompositorTileRleEncodeSeedOwner` であり、lower `GuiRgba8888RowTileRleEncodeSeedOwner` と copied compositor metadata を保持する。seed owner / seed error は Clone / Copy を実装しない。error kind は `GuiRgba8888CompositorTileRleEncodeSeedErrorKind::SeedPrepareFailed lower_kind` として Copy value で保持する。

F5mi は compositor completed owner を lower completed owner へ分解する前に metadata を Copy value として読む。lower seed prepare success では lower seed owner を metadata 付き seed owner へ束ねる。lower seed prepare error では lower kind / category / total run count を読んでから lower error の completed owner を取り出し、metadata 付き `GuiRgba8888CompositorTileRleCountCompletedOwner` へ戻す。F5mi error は payload owner へ fallback せず、completed evidence recovery を保持する。

success seed owner の finish / free は metadata 付き `GuiRgba8888CompositorTilePayloadOwner` へ戻してから F5me の payload finish / free へ委譲する。seed error の finish / free は metadata 付き completed owner へ戻してから F5mh の completed owner finish / free へ委譲する。F5mi は cursor restart、count step、direct drain、encode cursor / writer / storage / encoded / packet、tile payload direct byte reader、row byte storage、raw `RegionToken` / `MemPtr`、std present、host import、host present、video memory、Canvas / DOM / minifb、platform API、fallback / silent no-op へ進まない。

### Render2d compositor tile RLE encode cursor boundary

F5mj は F5mi の `GuiRgba8888CompositorTileRleEncodeSeedOwner` を、lower `gui_rgba8888_row_tile_rle_encode_cursor_start` へ 1 回だけ渡す compositor tile RLE encode cursor bridge である。これは ready cursor ownership を compositor metadata 付きで保持する phase であり、writer、storage、packet、std present、host present、platform backend、fallback / silent no-op を作る phase ではない。F5mj は no writer / storage / packet / present の boundary で止まる。

F5mj の success owner は `GuiRgba8888CompositorTileRleEncodeCursorOwner` であり、lower `GuiRgba8888RowTileRleEncodeCursorOwner` と copied compositor metadata を保持する。cursor owner / cursor error は Clone / Copy を実装しない。error kind は `GuiRgba8888CompositorTileRleEncodeCursorErrorKind::CursorStartFailed lower_kind` として Copy value で保持する。

F5mj は compositor seed owner を lower seed owner へ分解する前に metadata を Copy value として読む。lower cursor start success では lower ready cursor owner を metadata 付き ready cursor owner へ束ねる。lower cursor start error では lower kind / category / total run count / start kind を読んでから lower error の start error payload を取り出し、metadata 付き `GuiRgba8888CompositorTilePayloadOwner` へ戻す。F5mj error は lower cursor / lower error を公開 recovery payload にせず、payload owner recovery に正規化する。

success ready cursor owner の finish / free は metadata 付き `GuiRgba8888CompositorTilePayloadOwner` へ戻してから F5me の payload finish / free へ委譲する。cursor error の finish / free も metadata 付き payload owner へ戻してから F5me の payload finish / free へ委譲する。F5mj は direct cursor start、count step、direct drain、writer / storage / encoded / packet、tile payload direct byte reader、row byte storage、raw `RegionToken` / `MemPtr`、std present、host import、host present、video memory、Canvas / DOM / minifb、platform API、fallback / silent no-op へ進まない。

### Render2d compositor tile RLE writer plan boundary

F5mk は F5mj の `GuiRgba8888CompositorTileRleEncodeCursorOwner` を、lower `gui_rgba8888_row_tile_rle_writer_plan_prepare` へ 1 回だけ渡す compositor tile RLE writer plan bridge である。これは exact run count から encoded byte count を確定する capacity phase であり、storage allocation、write step、encoded seal、packet、std present、host present、platform backend、fallback / silent no-op を作る phase ではない。F5mk は no storage / packet / present の boundary で止まる。

F5mk の success owner は `GuiRgba8888CompositorTileRleWriterPlanOwner` であり、lower `GuiRgba8888RowTileRleWriterPlanOwner` と copied compositor metadata を保持する。writer plan owner / writer plan error は Clone / Copy を実装しない。error kind は `GuiRgba8888CompositorTileRleWriterPlanErrorKind::WriterPlanPrepareFailed lower_kind` として Copy value で保持する。

F5mk は compositor ready cursor owner を lower ready cursor owner へ分解する前に metadata を Copy value として読む。lower writer plan success では lower writer plan owner を metadata 付き writer plan owner へ束ね、total run count、encoded byte count、cursor next pixel index、cursor pixel count を non-consuming accessor で返す。lower writer plan error では lower kind / category / total run count を読んでから lower ready cursor owner を取り出し、metadata 付き `GuiRgba8888CompositorTileRleEncodeCursorOwner` へ戻す。F5mk error は lower writer plan error を公開 recovery payload にせず、retry 可能な F5mj ready cursor owner recovery に正規化する。

success writer plan owner の finish / free は lower writer plan owner から lower cursor、lower payload を取り出し、metadata 付き `GuiRgba8888CompositorTilePayloadOwner` へ戻してから F5me の payload finish / free へ委譲する。writer plan error の finish / free は F5mj ready cursor owner 経由で metadata 付き payload owner へ戻し、F5me の payload finish / free へ委譲する。F5mk は direct cursor start、count step、direct drain、storage / write step / encoded / packet、tile payload direct byte reader、row byte storage、raw `RegionToken` / `MemPtr`、std present、host import、host present、video memory、Canvas / DOM / minifb、platform API、fallback / silent no-op へ進まない。

### Render2d compositor tile RLE storage boundary

F5ml は F5mk の `GuiRgba8888CompositorTileRleWriterPlanOwner` を、lower `gui_rgba8888_row_tile_rle_storage_prepare` へ 1 回だけ渡す compositor tile RLE storage bridge である。これは exact encoded byte count に基づく encoded storage allocation phase であり、write cursor start、write step、encoded seal、packet、std present、host present、platform backend、fallback / silent no-op を作る phase ではない。F5ml は no write / encoded / packet / present の boundary で止まる。

F5ml の success owner は `GuiRgba8888CompositorTileRleStorageOwner` であり、lower `GuiRgba8888RowTileRleStorageOwner` と copied compositor metadata を保持する。storage owner / prepare error / finish error は Clone / Copy を実装しない。prepare error kind は `GuiRgba8888CompositorTileRleStoragePrepareErrorKind::StoragePrepareFailed lower_kind`、finish error kind は `GuiRgba8888CompositorTileRleStorageFinishErrorKind::StorageFinishFailed lower_kind` として Copy value で保持する。

F5ml は compositor writer plan owner を lower writer plan owner へ分解する前に metadata を Copy value として読む。lower storage prepare success では lower storage owner を metadata 付き storage owner へ束ね、total run count、encoded byte count、cursor next pixel index、cursor pixel count を non-consuming accessor で返す。lower storage prepare error では lower kind / category / total run count / encoded byte count を読んでから lower writer plan owner を取り出し、metadata 付き `GuiRgba8888CompositorTileRleWriterPlanOwner` へ戻す。F5ml error は lower storage prepare error を公開 recovery payload にせず、retry / free 可能な F5mk writer plan owner recovery に正規化する。

success storage owner の `owner_finish_payload` は lower storage owner から storage deallocation 後の lower cursor を取り出し、lower payload を metadata 付き `GuiRgba8888CompositorTilePayloadOwner` へ戻す。storage deallocation が失敗した場合も lower finish error の cursor を metadata 付き payload owner へ戻し、`GuiRgba8888CompositorTileRleStorageFinishError` がその payload owner を保持する。`owner_free` は lower storage owner free に委譲し、lower storage finish kind を compositor storage finish kind に包む。storage finish と payload finish は error domain が異なるため、F5ml は `owner_finish_entry` を作らない。prepare error の finish / free は F5mk writer plan owner recovery から F5me payload finish / free へ委譲する。F5ml は direct write cursor start、write step、encoded seal、packet、packet record reader、tile payload direct byte reader、row byte storage accessor、raw `RegionToken` / `MemPtr`、raw load/store、std present、host import、host present、video memory、Canvas / DOM / minifb、platform API、fallback / silent no-op へ進まない。

### Render2d compositor tile RLE write cursor boundary

F5mm は F5ml の `GuiRgba8888CompositorTileRleStorageOwner` を、lower `gui_rgba8888_row_tile_rle_write_cursor_start` へ 1 回だけ渡す compositor tile RLE write cursor bridge である。これは encoded storage owner を lower write cursor owner に移す write cursor start phase であり、write step、encoded seal、packet、std present、host present、platform backend、fallback / silent no-op を作る phase ではない。F5mm は no step / encoded / packet / present の boundary で止まる。

F5mm の success owner は `GuiRgba8888CompositorTileRleWriteCursorOwner` であり、lower `GuiRgba8888RowTileRleWriteCursorOwner` と copied compositor metadata を保持する。write cursor owner / start error / finish error は Clone / Copy を実装しない。start error kind は `GuiRgba8888CompositorTileRleWriteCursorStartErrorKind::WriteCursorStartFailed lower_kind`、finish error kind は `GuiRgba8888CompositorTileRleWriteCursorFinishErrorKind::WriteCursorFinishFailed lower_kind` として Copy value で保持する。

F5mm は compositor storage owner を lower storage owner へ分解する前に metadata を Copy value として読む。lower write cursor start success では lower write cursor owner を metadata 付き write cursor owner へ束ね、total run count、encoded byte count、written run count、written byte count、cursor next pixel index、cursor pixel count を non-consuming accessor で返す。start 直後の written run count と written byte count は 0 であり、後続 write step boundary だけが進める。lower write cursor start error では lower kind / category を読んでから lower storage owner を取り出し、metadata 付き `GuiRgba8888CompositorTileRleStorageOwner` へ戻す。F5mm error は lower write cursor start error を公開 recovery payload にせず、retry / free 可能な storage owner recovery に正規化する。

success write cursor owner の `owner_finish_payload` は lower write cursor owner から storage deallocation 後の lower cursor を取り出し、lower payload を metadata 付き `GuiRgba8888CompositorTilePayloadOwner` へ戻す。storage deallocation が失敗した場合も lower finish error の cursor を metadata 付き payload owner へ戻し、`GuiRgba8888CompositorTileRleWriteCursorFinishError` がその payload owner を保持する。`owner_free` は lower write cursor owner free に委譲し、lower storage finish kind を compositor write cursor finish kind に包む。start error free は F5ml storage owner free に委譲する。storage finish と payload finish は error domain が異なるため、F5mm は `owner_finish_entry` を作らない。F5mm は write step、encoded seal、packet、packet record reader、tile payload direct byte reader、row byte storage accessor、raw `RegionToken` / `MemPtr`、raw load/store、std present、host import、host present、video memory、Canvas / DOM / minifb、platform API、fallback / silent no-op へ進まない。

F5mn は F5mm の `GuiRgba8888CompositorTileRleWriteCursorOwner` を、lower `gui_rgba8888_row_tile_rle_write_cursor_step_one` へ 1 回だけ渡す compositor tile RLE write step bridge である。これは encoded storage writer を 1 lower step だけ進める phase であり、encoded seal、packet、std present、host present、platform backend、fallback / silent no-op を作る phase ではない。F5mn は no encoded / packet / present の boundary で止まる。

F5mn の success terminal は `GuiRgba8888CompositorTileRleWriteStep` であり、lower `GuiRgba8888RowTileRleWriteStepStatus` と metadata 付き next write cursor owner を保持する。write step / step error は Clone / Copy を実装しない。error kind は `GuiRgba8888CompositorTileRleWriteStepErrorKind::WriteStepFailed lower_kind` として Copy value で保持する。

F5mn は compositor write cursor owner を lower write cursor owner へ分解する前に metadata を Copy value として読む。lower write step success では lower step status を読み、lower next write cursor owner を metadata 付き write cursor owner へ束ねる。accessor は metadata、total run count、encoded byte count、written run count、written byte count、cursor next pixel index、cursor pixel count を返す。2 run の fixture では最初の 2 step が `WroteRun`、3 step 目が `Completed` で、written count と cursor progress は committed lower step の後だけ進む。

lower write step error では lower kind / category を読んでから lower write cursor owner を取り出し、metadata 付き `GuiRgba8888CompositorTileRleWriteCursorOwner` へ戻す。F5mn error は lower write step error を公開 recovery payload にせず、retry / finish payload / free 可能な write cursor owner recovery に正規化する。success / error の `finish_payload` と `free` は F5mm write cursor owner finish payload / free に委譲する。encoded completion ではなく recovery / abort helper であり、F5mn は `finish_entry` を作らない。F5mn は encoded seal、packet、packet record reader、tile payload direct byte reader、row byte storage accessor、raw `RegionToken` / `MemPtr`、raw load/store、std present、host import、host present、video memory、Canvas / DOM / minifb、platform API、fallback / silent no-op へ進まない。

F5mo は F5mn の `GuiRgba8888CompositorTileRleWriteCursorOwner` を、lower `gui_rgba8888_row_tile_rle_encoded_seal` へ 1 回だけ渡す compositor tile RLE encoded seal bridge である。これは fully written lower writer を sealed encoded owner へ移す phase であり、packet、std present、host present、platform backend、fallback / silent no-op を作る phase ではない。F5mo は no packet / present / raw byte boundary で止まる。

F5mo の success owner は `GuiRgba8888CompositorTileRleEncodedOwner` であり、lower `GuiRgba8888RowTileRleEncodedOwner` と copied compositor metadata を保持する。encoded owner / seal error / finish error は Clone / Copy を実装しない。seal error kind は `GuiRgba8888CompositorTileRleEncodedSealErrorKind::EncodedSealFailed lower_kind`、finish error kind は `GuiRgba8888CompositorTileRleEncodedFinishErrorKind::EncodedFinishFailed lower_kind` として Copy value で保持する。

F5mo は compositor write cursor owner を lower write cursor owner へ分解する前に metadata を Copy value として読む。lower encoded seal success では lower encoded owner を metadata 付き encoded owner へ束ね、total run count、encoded byte count、cursor next pixel index、cursor pixel count を non-consuming accessor で返す。lower encoded seal error では lower kind / category を読んでから lower write cursor owner を取り出し、metadata 付き `GuiRgba8888CompositorTileRleWriteCursorOwner` へ戻す。F5mo error は lower encoded seal error を公開 recovery payload にせず、retry / finish payload / free 可能な write cursor owner recovery に正規化する。

success encoded owner の `owner_finish_payload` は lower encoded owner から storage deallocation 後の lower cursor を取り出し、lower payload を metadata 付き `GuiRgba8888CompositorTilePayloadOwner` へ戻す。storage deallocation が失敗した場合も lower finish error の cursor を metadata 付き payload owner へ戻し、`GuiRgba8888CompositorTileRleEncodedFinishError` がその payload owner を保持する。seal error の `finish_payload` と `free` は F5mm write cursor owner finish payload / free に委譲する。`owner_free` は lower encoded owner free に委譲し、lower finish kind を compositor encoded finish kind に包む。encoded finish payload は packet completion ではなく recovery / abort helper であり、F5mo は `finish_entry` を作らない。F5mo は `gui_rgba8888_row_tile_rle_encoded_tile_descriptor_checked` / `gui_rgba8888_row_tile_rle_encoded_tile_plan_metadata_checked`、packet、packet record reader、tile payload direct byte reader、row byte storage accessor、raw `RegionToken` / `MemPtr`、raw load/store、std present、host import、host present、video memory、Canvas / DOM / minifb、platform API、fallback / silent no-op へ進まない。

F5mp は F5mo の `GuiRgba8888CompositorTileRleEncodedOwner` を、lower `gui_rgba8888_row_tile_rle_packet_prepare` へ 1 回だけ渡す compositor tile RLE packet bridge である。これは lower F5cm の descriptor authority validation を compositor metadata 付きで接続する phase であり、packet record reader、std present、host present、platform backend、fallback / silent no-op を作る phase ではない。F5mp は no packet record / present / raw byte boundary で止まる。

F5mp の success owner は `GuiRgba8888CompositorTileRlePacketOwner` であり、lower `GuiRgba8888RowTileRlePacketOwner` と copied compositor metadata を保持する。packet owner / prepare error は Clone / Copy を実装しない。`GuiRgba8888CompositorTileRlePacketDescriptor` は lower `GuiRgba8888RowTileRlePacketDescriptor` と copied metadata を束ねる metadata付き descriptor wrapper であり、Copy value として公開する。prepare error kind は `GuiRgba8888CompositorTileRlePacketPrepareErrorKind::PacketPrepareFailed lower_kind` として保持する。

F5mp は compositor encoded owner を lower encoded owner へ分解する前に metadata を Copy value として読む。lower packet prepare success では lower packet owner を metadata 付き packet owner へ束ねる。descriptor は lower descriptor を裸で返さず、metadata 付き descriptor wrapper として返す。descriptor accessor は frame id、batch index、tile index、plan row range、tile row range、surface shape、tile count、pixel count、run count、encoded byte count を lower packet descriptor accessor に委譲する。

lower packet prepare error では lower kind / category を読んでから lower encoded owner を取り出し、metadata 付き `GuiRgba8888CompositorTileRleEncodedOwner` へ戻す。F5mp error は lower packet prepare error を公開 recovery payload にせず、retry / finish encoded / free 可能な encoded owner recovery に正規化する。`owner_finish_encoded` は lower packet owner から lower encoded owner を取り出し、metadata 付き encoded owner へ戻す recovery / abort helper である。`prepare_error_free` は F5mo encoded owner free に委譲し、`owner_free` は lower packet owner free に委譲して lower encoded finish kind を `GuiRgba8888CompositorTileRleEncodedFinishErrorKind::EncodedFinishFailed` に包む。finish_payload / finish_entry は F5mp に置かず、payload recovery が必要な caller は明示的に F5mo encoded owner helper へ戻す。F5mp は `gui_rgba8888_row_tile_rle_encoded_tile_descriptor_checked` / `gui_rgba8888_row_tile_rle_encoded_tile_plan_metadata_checked` を直接呼ばず、F5cm lower packet prepare に委譲する。F5mp は packet record reader、row byte storage accessor、raw `RegionToken` / `MemPtr`、raw load/store、std present、host import、host present、video memory、Canvas / DOM / minifb、platform API、fallback / silent no-op へ進まない。

F5mq は F5mp の `GuiRgba8888CompositorTileRlePacketOwner` と caller supplied `SurfaceId` を、lower `gui_rgba8888_row_tile_rle_present_frame_prepare` へ 1 回だけ渡す compositor tile RLE present-frame bridge である。これは compositor metadata 付き packet owner を std present-frame owner へ昇格する phase であり、packet record reader、run cursor、host import、platform backend、fallback / silent no-op を作る phase ではない。F5mq は no cursor / record / host / platform boundary で止まる。

F5mq の success owner は `GuiRgba8888CompositorTileRlePresentFrameOwner` であり、lower `GuiRgba8888RowTileRlePresentFrameOwner` と copied compositor metadata を保持する。success owner / prepare error は Clone / Copy を実装しない。`GuiRgba8888CompositorTileRlePresentFrameDescriptor` は lower `GuiRgba8888RowTileRlePresentDescriptor` と copied metadata を束ねる Copy descriptor wrapper である。prepare error kind は `FrameIdInvalid`、`FrameIdMismatch`、`PresentFramePrepareFailed lower_kind` を持つ。

F5mq は lower packet owner を取り出す前に metadata と packet descriptor を Copy value として読み、metadata frame id と packet descriptor frame id を照合する。不一致は `FrameIdMismatch` として owner-bearing error にし、frame id が `frame_id_result` で `FrameId` を作れない場合は `FrameIdInvalid` として original compositor packet owner を保持する。surface id は compositor metadata にないため、caller supplied `SurfaceId` をそのまま F5cn へ渡し、surface raw validation と geometry validation は lower F5cn に委譲する。

lower F5cn present prepare error では lower kind / category を読んでから lower packet owner を取り出し、metadata 付き `GuiRgba8888CompositorTileRlePacketOwner` へ戻す。F5mq error は lower present prepare error を公開 recovery payload にせず、retry / finish packet / free 可能な packet owner recovery に正規化する。success `owner_finish_packet` は lower present frame owner から lower packet owner を取り出し、metadata 付き compositor packet owner へ戻す recovery / abort helper である。`owner_free` は lower present frame owner free に委譲し、lower encoded finish kind を `GuiRgba8888CompositorTileRleEncodedFinishErrorKind::EncodedFinishFailed` に包む。F5mq は `tile_present_run_cursor`、`tile_present_command_cursor`、packet record reader、`gui_rgba8888_row_tile_rle_packet_record_at`、surface id 再構築、raw `RegionToken` / `MemPtr`、raw load/store、finish_encoded / finish_payload / finish_entry、host import、host present、scheduler、video memory、Canvas / DOM / minifb、platform API、fallback / silent no-op へ進まない。

F5mq は後続 bridge が lower present owner を一度取り出した後に metadata 付き owner へ戻すため、狭い public rewrap helper `gui_rgba8888_compositor_tile_rle_present_frame_rewrap` を持つ。rewrap は lower present descriptor frame id と compositor metadata frame id を照合し、不一致は `GuiRgba8888CompositorTileRlePresentFrameRewrapErrorKind::FrameIdMismatch` として owner-bearing error にする。rewrap error も `GuiRgba8888CompositorTileRlePresentFrameOwner` を保持し、caller は finish packet / free を選べる。

F5mr は compositor tile RLE present run cursor bridge であり、F5mq の `GuiRgba8888CompositorTileRlePresentFrameOwner` を lower F5co `gui_rgba8888_row_tile_rle_present_run_cursor_start` へ 1 回だけ渡す。`GuiRgba8888CompositorTileRlePresentRunCursorOwner` は lower `GuiRgba8888RowTileRlePresentRunCursorOwner` と copied `GuiRgba8888CompositorFrameEntryMetadata` を保持し、success owner / start error は Clone / Copy を実装しない。start は metadata-before-owner-move を守り、lower start failure では lower kind / category を読んでから lower present owner を F5mq rewrap helper で metadata 付き present-frame owner へ戻す。rewrap failure は `PresentFrameRewrapFailed` として start error に保持し、direct `GuiRgba8888CompositorTileRlePresentFrameOwner` constructor は使わない。

F5mr の owner は metadata、next record index、total run count を読めるが、run step は実行しない。`owner_finish_present_frame` は lower run cursor owner から lower present owner を取り出し、F5mq rewrap helper の `Result` で metadata 付き present-frame owner へ戻す。`owner_free` は lower run cursor owner free に委譲し、lower encoded finish kind を compositor encoded finish kind に包む。F5mr は `tile_present_command_cursor`、`tile_present_host_command`、`tile_present_run_span`、run cursor step、packet record reader、host import、dispatch、scheduler、platform API、video memory、Canvas / DOM / minifb、fallback / silent no-op へ進まない。

F5ms は compositor tile RLE present run step bridge であり、F5mr の `GuiRgba8888CompositorTileRlePresentRunCursorOwner` を lower F5co `gui_rgba8888_row_tile_rle_present_run_cursor_step` へ 1 回だけ渡す。`GuiRgba8888CompositorTileRlePresentRunStep` は lower `GuiRgba8888RowTileRlePresentRunCursorStepResult` と metadata 付き next `GuiRgba8888CompositorTileRlePresentRunCursorOwner` を保持し、success step / step error は Clone / Copy を実装しない。step は metadata-before-owner-move を守り、success では lower result を Copy value として読んでから lower next owner を回収し、metadata 付き compositor run cursor owner へ戻す。

F5ms の lower step error は lower kind / category を読んでから lower run cursor owner を回収し、metadata 付き `GuiRgba8888CompositorTileRlePresentRunCursorOwner` を保持する owner-bearing error に正規化する。lower step error を公開 recovery payload にせず、caller は retry / finish present-frame / free を F5ms accessor から選ぶ。`step_finish_present_frame` と `step_error_finish_present_frame` は F5mr `owner_finish_present_frame` の `Result` を潰さず返し、`step_free` と `step_error_free` は F5mr `owner_free` に委譲する。F5ms は `tile_present_command_cursor`、`tile_present_host_command`、`tile_present_run_span`、packet record reader、host import、dispatch、scheduler、platform API、video memory、Canvas / DOM / minifb、finish_encoded / finish_payload / finish_entry、fallback / silent no-op へ進まない。

F5mt は compositor tile RLE present command cursor であり、F5mq の present-frame owner から metadata 付き command stream へ昇格する。start は `GuiRgba8888CompositorTileRlePresentFrameDescriptor` を Copy value として読んでから F5mr `gui_rgba8888_compositor_tile_rle_present_run_cursor_start` を 1 回だけ呼び、`GuiRgba8888CompositorTileRlePresentCommandCursorOwner` に F5mr run cursor owner、descriptor、phase を保持する。command は `GuiRgba8888CompositorTileRlePresentCommand::BeginFrame`、`Run`、`GuiRgba8888CompositorTileRlePresentCommand::EndFrame` である。owner / step / error は owner-bearing なので Clone / Copy を実装しない。

F5mt step は one typed output per public step を守る。BeginPending は F5ms を呼ばず BeginFrame を返し、RunPending だけが F5ms `gui_rgba8888_compositor_tile_rle_present_run_step_one` を 1 回だけ呼ぶ。F5ms success の `RunReady` は Run command と RunPending continuation を返し、F5ms success の `Completed` は同じ public step で EndFrame を返して next owner を Completed phase にする。Completed phase は terminal Completed を返す。F5mr start error と F5ms step error は kind / category を読んでから owner を回収し、present-frame owner または command cursor owner を失わない。finish present-frame / free は F5mr owner helper に委譲し、F5mq rewrap `Result` を潰さない。F5mt は lower `tile_present_command_cursor`、`tile_present_host_command`、host import、packet record reader、raw storage、platform API、video memory、Canvas / DOM / minifb、finish_encoded / finish_payload / finish_entry、fallback / silent no-op へ進まない。

F5mu は compositor tile RLE present host-command record であり、F5mt の command cursor step を metadata 付き host-command record へ写す pure projection である。`GuiRgba8888CompositorTileRlePresentHostCommandRecord` は `BeginFrame`、`RunRecord`、`EndFrame` を持ち、`GuiRgba8888CompositorTileRlePresentHostCommandStepResult` は `Record` と terminal `Completed` を分ける。`GuiRgba8888CompositorTileRlePresentHostCommandRunRecord` は `GuiRgba8888CompositorTileRlePresentFrameDescriptor` と `GuiRgba8888RowTileRleRun` の両方を保持する。record shape は does not flatten to kind plus optional run であり、Run-without-run や run payload 付き EndFrame を表現できない形にする。

F5mu mapping は `&GuiRgba8888CompositorTileRlePresentCommandCursorStep` を受け、F5mt の public `gui_rgba8888_compositor_tile_rle_present_command_cursor_step_descriptor` と `gui_rgba8888_compositor_tile_rle_present_command_cursor_step_result` accessor だけを authority とする。step continuation owner を消費せず、advance / finish / free を行わない。BeginFrame / EndFrame では step descriptor accessor の `GuiRgba8888CompositorTileRlePresentFrameDescriptor` を record に保持し、Run では同じ descriptor と run を RunRecord に束ねる。F5mu は does not bypass F5mt。lower `tile_present_host_command` / `tile_present_command_cursor` / F5co run cursor、packet record reader、raw storage、host import、dispatch、scheduler、virtual drain、run-span、platform API、video memory、Canvas / DOM / minifb、fallback / silent no-op へ進まない。

F5mv は compositor tile RLE present virtual drain であり、F5mu compositor host-command records only を入力にする target-free / headless test boundary である。`GuiRgba8888CompositorTileRlePresentVirtualDrain` は Begin / Run / End phase、optional surface / frame、optional `GuiRgba8888CompositorFrameEntryMetadata`、expected / seen run count、expected / seen pixel count を保持する。metadata is part of the drain authority であり、BeginFrame で固定した compositor metadata と RunRecord / EndFrame descriptor metadata の full equality を検査する。descriptor frame と metadata frame id の内部不一致も typed error として扱う。

F5mv step は `GuiRgba8888CompositorTileRlePresentHostCommandRecord` だけを受け取り、RunRecord では `run_pixel_offset == seen_pixel_count` を要求して gap / overlap / reorder を拒否する。EndFrame は expected run count と expected pixel count が完了している場合だけ Ended になる。F5mv does not reuse lower F5cq/F5cs。lower host-command record や lower virtual drain へ落とすと compositor metadata が検査対象から外れるためである。F5mv は presentation target ではなく、host import、dispatch、scheduler、run-span、platform API、raw storage、Vec、video memory、Canvas / DOM / minifb、fallback / silent no-op へ進まない。

F5mw は std layer compositor tile RLE present schedule boundary であり、F5mu compositor host-command record stream を host continuation / scheduler へ渡す前に deterministic slice budget で区切る。`GuiRgba8888CompositorTileRlePresentScheduleState` は F5mv virtual drain state と slice-local command / pixel counters だけを保持する。stream validation is delegated to F5mv virtual drain であり、Begin / Run / End ordering、metadata equality、run offset continuity を schedule layer で再実装しない。metadata is part of the F5mv drain authority であるため、F5mw は metadata copy を別 authority として持たない。

F5mw の `Yield means exact slice budget` は、valid record を消費した後に command budget または pixel budget へちょうど到達した場合だけ `Yield` を返すという意味である。over-budget is a typed error であり、single RunRecord pixel budget 超過、total command / pixel budget 超過、checked arithmetic overflow、lower F5mv failure は previous schedule state を持つ error で返す。EndFrame により F5mv が Ended へ進む場合は terminal `Completed` を返し、`resume_slice` は F5mv drain を保持して slice counters だけ reset する。F5mw does not bypass F5mv and does not reuse lower F5cq/F5cs。lower F5ct / F5cs / F5cq、host import、dispatch、real scheduler、timer、queue、platform API、raw storage、Vec、video memory、Canvas / DOM / minifb、fallback / silent no-op へ進まない。

F5mx は std layer compositor tile RLE present host continuation request boundary であり、F5mu compositor host-command record を `GuiRgba8888CompositorTileRlePresentHostImportRequest` に包む。`GuiRgba8888CompositorTileRlePresentHostImportTarget` は Window / Offscreen / Device の 3 target だけを表し、Headless is not a presentation target である。host capability の color format は `FormatRgba8888` でなければならず、Window target は WindowPixel surface kind、windowing capability、default window id をすべて要求する。

F5mx does not execute host imports。unsupported target から別 target への fallback や silent no-op は行わず、`GuiError::Unsupported` を返す。F5mx consumes F5mu compositor host-command record only であり、F5mx does not depend on F5mw。F5mw schedule state にはまだ接続しない。F5mx does not reuse lower F5cr/F5cq。lower row-tile request / record へ投影すると compositor metadata が request surface から外れるためである。F5mx は lower F5cr / F5cq / F5ct / F5cs、compositor cursor、virtual drain、schedule、dispatch、host execution action、raw storage、Vec、platform API、video memory、Canvas / DOM / minifb、fallback / silent no-op へ進まない。

F5my は std layer compositor tile RLE present scheduled dispatch boundary であり、`GuiRgba8888CompositorTileRlePresentDispatchState` に F5mw schedule state だけを保持し、F5mw before F5mx の順序で schedule validation / budget decision と host import request construction を接続する。success output は `GuiRgba8888CompositorTileRlePresentDispatchReadyRequest` を含む `RequestReady request plus post phase` であり、exact-budget `Yield` でも EndFrame `Completed` でも、消費した F5mu record の request を落とさない。

F5my の error は previous dispatch state を返す。F5mw failure は lower kind / category を `ScheduleFailed` として包み、F5mx request construction failure は `HostImportRequestFailed` と `Option::Some host_error` を返す。F5mx failure では同じ step で得た updated schedule state を公開せず、caller は previous dispatch state から retry / unsupported handling を選ぶ。F5my does not execute host imports and does not call F5mv directly。F5mv authority は F5mw に閉じ、lower F5cu/F5ct/F5cs/F5cr/F5cq、raw storage、Vec、queue、timer、scheduler、platform API、video memory、Canvas / DOM / minifb、fallback / silent no-op へ進まない。

F5mz は std layer compositor tile RLE present host execution action boundary であり、F5mx request accessor だけで `GuiRgba8888CompositorTileRlePresentHostImportRequest` の target と record を読み、`GuiRgba8888CompositorTileRlePresentHostExecutionAction` へ写す。出力は Window / Offscreen / Device と BeginFrame / RunRecord / EndFrame の flat target x record action であり、Begin / End は `GuiRgba8888CompositorTileRlePresentFrameDescriptor`、Run は `GuiRgba8888CompositorTileRlePresentHostCommandRunRecord` を保持する metadata-preserving action である。

F5mz consumes F5mx requests, not F5my ready requests。F5mz does not depend on F5my and does not depend on F5mw/F5mv schedule or drain state。F5mz does not execute host imports。capability validation と request construction は F5mx の責務であり、F5mz は `Result` を作らない。lower F5cw/F5cr/F5cq へ投影すると compositor metadata を失うため、lower row-tile host execution / import / command、F5my dispatch、F5mw schedule、F5mv virtual drain、raw storage、Vec、queue、timer、scheduler、platform API、video memory、Canvas / DOM / minifb、fallback / silent no-op へ進まない。

F5na は std layer compositor tile RLE present host execution report boundary であり、F5mz action と executor-supplied `Result unit GuiError` を `GuiRgba8888CompositorTileRlePresentHostExecutionReport` に束ねる。report は action context and executor outcome を 1 つの value に保持する metadata-preserving envelope であり、kind は `Succeeded` または `Failed GuiError` である。F5mx request bridge は F5mz action decoding を 1 回だけ呼び、request と outcome から同じ report を作る。

F5na is not actual execution and not pending completion。F5na does not execute host imports and does not depend on F5my / F5mw / F5mv。capability validation、request construction、schedule / dispatch state advance、pending completion は別境界の責務である。`report_outcome` は report kind を original `Result unit GuiError` に戻すための accessor であり、completion boundary へ渡す値を復元する。lower row-tile host execution / import / command / report、F5my dispatch、F5mw schedule、F5mv virtual drain、raw storage、Vec、queue、timer、scheduler、platform API、video memory、Canvas / DOM / minifb、fallback / silent no-op へ進まない。

F5nb は std layer compositor tile RLE present host executor validation boundary であり、actual Web / native / bare executor の手前で F5mz action と F5na report の対応を検査する。`GuiRgba8888CompositorTileRlePresentHostExecutorSupport` は Window / Offscreen / Device と非空の組み合わせだけを表す。`validate_report_for_action` は support check、report action read、full action equality の順序で進み、unsupported target を `UnsupportedAction`、wrong report action を `ReportActionMismatch` として返す。

F5nb の full action identity は variant だけでなく、Window action の `window_id_raw`、descriptor の `surface_id_raw` / `frame_id_raw` / expected run count / expected pixel count、packet descriptor の frame / batch / tile / row / width / height / stride / tile rows / pixel count / total run count / encoded byte count、compositor metadata の frame id / width / height / row start / row count / batch count / max rows per batch、Run の pixel offset / pixel count / RGBA channel を比較する。matching action の failed report は valid であり、executor outcome の解釈は F5na `report_outcome` と後続 completion boundary に残す。F5nb is not actual execution and does not execute host imports。F5my / F5mw / F5mv、F5mx request construction、lower row-tile host / dispatch / schedule / virtual paths、raw storage、Vec、queue、timer、scheduler、platform API、video memory、Canvas / DOM / minifb、fallback / silent no-op へ進まない。

F5nc は std layer compositor tile RLE present dispatch loop outcome boundary であり、F5my の `RequestReady request plus post phase` を platform executor の host outcome と接続する one-shot pending value に包む。`GuiRgba8888CompositorTileRlePresentDispatchLoopPendingRequest` は previous loop state、next loop state、`GuiRgba8888CompositorTileRlePresentHostImportRequest`、post phase を保持し、Clone / Copy を持たない。`complete_request consumes pending` ため、同じ executor outcome を二重に state へ反映できない。host outcome が Err の場合は previous state を持つ `HostImportExecutionFailed` error を返し、Ok の場合だけ post phase に従って Continue / Yield / Completed の completion に next state を入れる。F5nc は F5my dispatch step only を authority とし、F5mw schedule、F5mx request construction、F5mv virtual drain を直接呼ばない。lower row-tile path、raw storage、Vec、queue、timer、scheduler、platform API、video memory、Canvas / DOM / minifb、fallback / silent no-op へ進まない。

F5nd は std layer compositor tile RLE present host report loop bridge boundary であり、F5nc pending request、F5mz action decoding、F5na report_outcome、F5nb validate_report_for_action を validation before completion の順序で接続する。`GuiRgba8888CompositorTileRlePresentHostReportLoopBridgeError` は `ExecutorValidationFailed` または `LoopCompletionFailed` の lower typed error、category、loop state を保持する。validation failure では F5nc `complete_request` を呼ばず、pending previous state を返す。validation success の場合だけ F5na `report_outcome` を F5nc `complete_request` に渡して pending を消費する。matching action の failed report は F5nc の `HostImportExecutionFailed` へ進み、unsupported support や wrong action / metadata report は completion 前に `ExecutorValidationFailed` で止まる。F5nd は F5my / F5mw / F5mx / F5mv direct call、lower row-tile host / dispatch / schedule / virtual path、raw storage、Vec、queue、timer、scheduler、platform API、video memory、Canvas / DOM / minifb、fallback / silent no-op へ進まない。

F5ne は std layer compositor tile RLE present host execution driver boundary であり、F5nc の one-shot pending request を actual Web / native / bare / headless executor が読む action と completion 用 pending value の組に束ねる。`GuiRgba8888CompositorTileRlePresentHostExecutionDriverPending` は `GuiRgba8888CompositorTileRlePresentDispatchLoopPendingRequest` と `GuiRgba8888CompositorTileRlePresentHostExecutionAction` を保持し、pending を所有するため Clone / Copy を持たない。`prepare` は pending request accessor から request を読み、F5mz action を 1 回だけ導出して original pending value と一緒に保持する。executor は `pending_action` で action を読み、実行結果は `Result unit GuiError` として `complete_outcome` に返す。`complete_outcome` は stored action と outcome から F5na report を作り、F5nd bridge に validation before completion と loop completion を委譲する。F5ne は F5nc `complete_request`、F5nb `validate_report_for_action`、F5mx request construction を直接呼ばず、actual platform API、DOM / Canvas / minifb、video memory、queue、timer、scheduler、F5my / F5mw / F5mv、lower row-tile path、raw storage、fallback、silent no-op を提供しない。

`std/gui/compositor_tile_present_host_action_sink` は std layer compositor tile RLE present host action sink boundary であり、actual Web / native / bare / headless executor が返した executor-supplied outcome を `GuiRgba8888CompositorTileRlePresentHostActionSinkStep` に包む。F5nf sink は F5nb `require_supported` を step construction より前に呼び、unsupported target は `UnsupportedAction` として返す。F5nf sink does not manufacture success。`Result::Ok unit` や fallback success は作らず、caller から渡された `Result unit GuiError` を保持するだけである。この boundary は actual platform execution、F5ne driver pending ownership、F5ne completion、F5na report construction、F5nd bridge、F5mx request construction、queue、timer、scheduler、raw storage、DOM / Canvas / minifb、video memory、fallback、silent no-op を提供しない。

`std/gui/compositor_tile_present_host_action_sink_driver` は std layer compositor tile RLE present host action sink driver boundary であり、F5nf sink の support preflight / executor-supplied outcome packaging と F5ne の one-shot driver completion を接続する。`GuiRgba8888CompositorTileRlePresentHostActionSinkDriverStep` は F5nf sink step と dispatch loop completion を保持する。F5nf driver はまず F5ne driver pending から action を借用で読み、F5nf sink `gui_rgba8888_compositor_tile_rle_present_host_action_sink_step` に caller-supplied outcome を渡す。F5nf sink が `SinkRejected` になる場合は F5ne completion を呼ばず、original driver pending を owner-bearing error に入れて返す。F5nf sink が成功した場合だけ、同じ outcome で F5ne `complete_outcome` を呼ぶ。F5nf driver does not manufacture executor outcome。`Result::Ok unit` や synthetic `Result::Err` を作らず、actual executor が返した `Result unit GuiError` だけを渡す。この boundary は F5nc direct completion、F5nd bridge direct call、F5nb validation direct call、F5na report construction、F5mx request construction、F5my / F5mw / F5mv、lower row-tile path、queue、timer、scheduler、raw storage、DOM / Canvas / minifb、video memory、fallback、silent no-op を提供しない。

`std/gui/compositor_tile_present_host_action_attempt_driver` は std layer compositor tile RLE present host action attempt driver boundary であり、actual executor の action attempt と F5ne driver pending の action identity を F5nf sink driver の前で固定する。`GuiRgba8888CompositorTileRlePresentHostActionAttempt` は attempted action と executor-supplied outcome を保持する。F5ng は driver pending から expected action を借用で読み、attempted action と F5nb full action equality で比較する。mismatch では F5nf sink driver を呼ばず、`AttemptActionMismatch` owner-bearing error に expected action、attempted action、`GuiError::InvalidCommand` category、original driver pending を保持する。match した場合だけ、attempt outcome を F5nf action sink driver に委譲する。F5ng does not manufacture executor outcome。`Result::Ok unit` や synthetic `Result::Err` を作らず、attempt が持つ `Result unit GuiError` だけを渡す。この boundary は F5nf sink direct call、F5ne direct completion、F5nd bridge direct call、F5nb validation direct call、F5na report construction、F5mx request construction、F5my / F5mw / F5mv、lower row-tile path、queue、timer、scheduler、raw storage、DOM / Canvas / minifb、video memory、fallback、silent no-op を提供しない。

`std/gui/compositor_tile_present_host_action_executor_session` は std layer compositor tile RLE present host action executor session boundary であり、F5ne one-shot driver pending を actual Web / native / bare / headless executor が扱う request / complete contract に包む。`GuiRgba8888CompositorTileRlePresentHostActionExecutorSessionState` は `Ready driver` または `Completed` である。`Completed` への request は terminal `Completed` を返し lower call を行わない。`Ready` への request は F5ne pending action を借用で読み、`GuiRgba8888CompositorTileRlePresentHostActionExecutorSessionPending` に driver owner と borrowed-derived expected action value を保持する。F5nh の complete は outcome-only complete であり、executor から action identity を受け取らず、session pending の expected action と caller supplied outcome から F5ng attempt を作る。F5ng `attempt_driver_step` を 1 回だけ呼び、success では F5ng completion accessor から `GuiRgba8888CompositorTileRlePresentDispatchLoopCompletion` を返す。failure では F5ng error category accessor と lower F5ng error を `GuiRgba8888CompositorTileRlePresentHostActionExecutorSessionCompleteError` に保持する。F5nh does not manufacture executor outcome。`Result::Ok unit` や synthetic `Result::Err` を作らず、caller supplied `Result unit GuiError` だけを attempt に包む。この boundary は F5nf sink / sink driver direct call、F5ne direct completion、F5nd bridge direct call、F5nb validation direct call、F5na report construction、F5mx request construction、F5my / F5mw / F5mv、lower row-tile path、queue、timer、scheduler、raw storage、DOM / Canvas / minifb、video memory、fallback、silent no-op を提供しない。

`std/gui/compositor_tile_present_host_action_platform_bridge` は F5ni の std layer compositor tile RLE present host action platform bridge boundary であり、F5nh session pending から borrowed pending accessor で expected action を読み、target / record kind / descriptor を platform executor 用に投影する。completion は outcome-only complete を保ち、platform executor が返した `Result unit GuiError` を F5nh complete へ戻すだけである。この helper は action identity、report、attempt、raw host status、platform host import を作らず、does not manufacture platform outcome。F5ng / F5nf / F5ne lower completion、F5nd bridge、F5nb validation、F5na report construction、F5mx request construction、scheduler、queue、timer、DOM / Canvas / minifb、video memory、fallback、silent no-op を提供しない。

`platforms/gui/web/compositor_host_executor` は F5ni の Web compositor host action executor backend bridge であり、F5ni std bridge から得た expected action を `nepl_gui_web.compositor_tile_present_begin/run/end` host import ABI の begin / run / end いずれか 1 回に渡す。raw status `0` は `Result::Ok unit`、負 status は `GuiError::Unsupported` などの typed error に写し、最後に F5ni bridge / F5nh outcome-only complete へ戻す。`nodesrc/run_test.js` の default Web import は stdlib doctest 用の fail-closed boundary として `GuiError::Unsupported` 相当を返す。これは no video memory fallback の境界であり、legacy stdout transport、Canvas / DOM 直接描画、queue、timer、scheduler、present loop、silent no-op は行わない。

F5nj の Web compositor host import actual implementation は、Web worker 内で full-frame video memory surface backing を使い、`begin` が `GuiVideoMemorySurface` から write slot を取得して caller supplied frame id に紐付け、`run` が tile-local contiguous RLE pixel offset を RGBA8888 slot bytes へ書き、全 batch / tile の `end` が完了したときだけ publish して既存 `gui_video_memory_present` ack path へ渡す。target は Window target only であり、Offscreen / Device は `GuiError::Unsupported` 相当へ fail-closed に写す。compositor ABI に title が無いため、Web worker は deterministic title policy として surface handle 由来の固定 title を生成し、空文字 fallback や DOM / Canvas 直接描画には進まない。

F5nk の partial dirty slot preservation/copy は、Web surface record が committed snapshot を正式な baseline authority として保持する。full publish は write slot 全体を committed snapshot へ copy し、partial begin は committed snapshot が存在する場合だけ新しい write slot へ copy してから dirty row range の RLE run を書く。baseline が無い partial begin と raw rect publish は `InvalidCommand` 相当へ fail-closed にし、published slot を presenter API で読み返して baseline にしない。partial end は metadata row range を absolute row range として検証し、全 batch / tile の完了後だけ dirty rect publish を行う。snapshot 候補は publish 前に作り、publish 成功後だけ committed snapshot と frame state を確定するため、allocation failure や publish failure は retry 可能な active frame を残す。

F5nl の Web Playground font drawing readiness boundary は、`fonts/HackGenConsoleNF-Regular.ttf` を VFS に配置した時点の記録である。当時の例では標準出力に文字列の描画命令を送る段階までを確認した。その後、[Web プレビューのベクターフォント描画](#web-プレビューのベクターフォント描画)で、書体の取得、登録、組版、輪郭の描画、画素の転送を接続した。汎用の字形置換や文字の整形、描画結果を共通のコンポジタに直接渡す処理は別の課題である。

F5nn の Web font resource bytes provider boundary は、`GuiFontResourceRequest` から Web VFS の mounted binary payload へ進む最初の formal provider 経路である。`std/gui/font_resource` は `GuiFontResourceBytes` owner と typed provider errors を持ち、success owner は request、source、byte length、actual `GuiResourceHash`、decode policy、owned `ByteBuf` を保持する。Web platform module は `nepl_gui_web.font_resource_byte_len` / `font_resource_read_bytes` を使い、canonical path を UTF-8 bytes として host に渡し、host は exact canonical lookup だけで `/fonts/...` internal path を導出する。`expected_hash` がある場合は ByteBuf 上で FNV-1a 32-bit bit pattern を計算して照合し、mismatch では bytes owner を解放して `HashMismatch` を返す。

F5nn native follow-upは同じrequest/bytes owner契約を`nepl_gui_native`専用ABIへ接続する。guestはcanonical path bytesとdecode policy tagだけをopenへ渡し、同じsnapshot session handleでlen/read/closeを行う。closeは返却statusにかかわらずhandleを消費・無効化し、guestは再試行しない。written lengthとsnapshot lengthの完全一致、close成功、expected hash検査後だけ`FileSystem` sourceとなる。configured resource root、absolute OS path、font display nameをguestへ渡さず、suffix探索、OS font registry fallback、root未設定時のsilent successは禁止する。

Native runner follow-upは`nepl-cli --run --gui-font-resource-root DIRECTORY`だけをroot authorityとし、同一wasmi store ownerへ4 importを接続する。未指定は`Unsupported`、compile-onlyはfilesystem非参照とし、environmentやcurrent working directoryからrootを暗黙選択しない。

macOS native resource openはconfigured root directory handleから各canonical segmentを`openat`で解決し、全segmentに`O_NOFOLLOW`、中間segmentに`O_DIRECTORY`を要求する。parent directory fdを保持したまま次segmentを開き、symlink差し替えやroot外symlink aliasをresource identityとして受理しない。Windowsは同等のroot-handle-relative backendが実装されるまでfail-closedとする。

F5nn は font registry、face selection、SFNT metadata parsing、glyph shaping、layout、rasterization、render2d drain、Web compositor presentation を開かない。`std/fs` / Web WASI `path_open`、suffix match、display name authority、browser CSS font、`FontFace`、Canvas `fillText` / `measureText`、stdout text transport、empty fake bytes、system font fallback は provider success evidence ではない。

### SFNT simple glyph render fill alpha mask sample cursor boundary

F5bi は F5bg / F5bh で得られた completed fill alpha mask owner を authority とし、後続の 2D renderer boundary が消費できる sample stream を作る境界である。この phase はまだ `RenderCommand` を発行せず、pixel buffer へ書かず、DrawTarget / RenderTarget / platform / host API に接続しない。

sample は次を持つ。

```text
RenderFillAlphaMaskSample:
    position
    alpha
    alpha_max
    fill_paint
    blend
```

cursor は completed owner と cell index を所有する。cursor、start error、step error、terminal は owner-bearing であり、`Clone` / `Copy` を実装しない。sample 本体は value-only であり、`Clone` / `Copy` を実装できる。

F5bi は cursor start 前と cursor step / read 前に completed owner invariant を再検査する。

```text
shape.width_px > 0
shape.height_px > 0
shape.sample_scale > 0
shape.coverage_max == sample_scale * sample_scale
shape.cell_count == width_px * height_px
owner.alpha_max > 0
owner.cell_count == shape.cell_count
owner.alpha_cells.len == shape.cell_count
owner.alpha_cells.cap == shape.cell_count
```

cursor bounds は fail-closed に扱う。

```text
cell_index < 0          -> CellIndexNegative
cell_index > cell_count -> CellIndexOutOfRange
cell_index == cell_count -> Completed owner
cell_index < cell_count -> read sample
```

特に `cell_index > cell_count` を completed として扱ってはいけない。これは壊れた cursor progress を隠すため、`CellIndexOutOfRange` として報告する。

sample position は `origin + local_cell_position` から作る。ただし `gui_point_new` の前に x / y それぞれで i32 overflow を検査し、`PositionXOverflow` / `PositionYOverflow` を返す。unchecked `gui_point_add` は使わない。

sample read は alpha slot を `vec::get` で読み、slot missing、negative alpha、`alpha > alpha_max` を typed error として返す。成功時は owner に保持された `fill_paint` と `blend` をそのまま sample へコピーする。

F5bi は次を呼ばない。

```text
byte-backed lookup helper
old path sink action traversal
zero-fill fallback
RenderCommand emission
DrawTarget / RenderTarget
platform / host APIs
font fallback
stroke / shadow rasterizer
2D compositor
```

### SFNT simple glyph render fill alpha mask sample command bridge boundary

F5bj は F5bi の sample cursor を authority とし、1 sample を 1 typed `RenderCommand::FillRect` へ変換する境界である。これは高速 compositor が無い場合の fallback ではない。目的は、後続の 2D renderer / compositor へ進む前に、alpha scale、paint access、cursor recovery、command emission の最小契約を静的に固定することである。

現行の `FillRectCommand` は blend mode を payload に持たない。そのため F5bj は `GuiBlendMode::SourceOver` だけを受理し、`Copy` / `Multiply` / `Screen` は `UnsupportedBlendMode` として fail closed に返す。`sample.blend` を黙って捨ててはいけない。

alpha は次の式で scale する。

```text
command_alpha = sample.alpha * paint.alpha / sample.alpha_max
```

ただし `cast i32 u8` の前に次を検査する。

```text
sample.alpha_max <= 0 -> InvalidAlphaMax
sample.alpha < 0 -> AlphaNegative
sample.alpha > sample.alpha_max -> AlphaExceedsMax
sample.alpha * paint.alpha overflow -> PaintAlphaMultiplyOverflow
scaled alpha not in 0..255 -> ScaledAlphaOutOfRange
```

`sample.alpha == 0` または `paint.alpha == 0` は透明な `FillRect` command を返す。silent skip や no-op にしてはいけない。

cursor command step は `cell_index == cell_count` を `read` より先に `Completed owner` として扱う。`cell_index > cell_count` は completion ではなく error である。`cell_index < cell_count` の場合は、F5bi cursor を参照で `read` し、command 変換が成功してから owner を取り出して next cursor を作る。command 変換に失敗した場合は元 cursor と rejected sample を error に保持し、cursor を進めない。

F5bj は次を呼ばない。

```text
byte-backed lookup helper
old path sink action traversal
zero-fill fallback
DrawTarget / RenderTarget
platform / host APIs
font fallback
stroke / shadow rasterizer
2D compositor
```

### SFNT simple glyph alpha mask render command boundary

F5bk は F5bj の per-sample `FillRect` correctness bridge を最終描画経路にしないため、core render command に `AlphaMaskRect` を追加する境界である。目的は、glyph の coverage mask を 1 pixel ごとの command stream へ展開せず、opaque resource handle と配置矩形と paint だけで renderer / host に渡せる no_alloc contract を作ることである。

```text
AlphaMaskId:
    raw i32

AlphaMaskRectCommand:
    mask_id AlphaMaskId
    rect GuiRect
    paint GuiPaint
```

`AlphaMaskRect` は SourceOver 専用 command である。mask alpha と `GuiPaint` alpha は renderer 側で SourceOver contract に従って合成する。RGB は `GuiPaint` に由来し、mask は coverage / opacity だけを表す。任意の blend mode はこの payload に入れないため、F5bj と同じく non-SourceOver glyph blend は command 構築前に typed error で拒否する。

core は mask byte storage、mask dimensions、resource lifetime、texture upload、renderer backend を保持しない。`AlphaMaskId` が見つからない場合、target が alpha mask command を扱えない場合、または resource dimensions が command rect と矛盾する場合は renderer / host 層が `Result` / `GuiError` で返す。silent no-op と fallback rasterization は禁止する。

F5bk が追加する public API は次である。

```text
alpha_mask_id_new
alpha_mask_id_raw
alpha_mask_rect_command_mask_id
alpha_mask_rect_command_rect
alpha_mask_rect_command_paint
render_command_alpha_mask_rect
RenderCommand::AlphaMaskRect
```

F5bk は次を呼ばない。

```text
Vec / String / allocator
DrawTarget / RenderTarget implementation
platform / host APIs
Canvas / DOM / minifb
font internals
font fallback
zero-fill fallback
2D compositor drain
```

### SFNT simple glyph alpha mask resource reservation boundary

F5bl は F5bg / F5bh の completed fill alpha mask owner を、F5bk の `AlphaMaskId` と安全に結びつける内部 reservation 境界である。この phase は resource table 登録ではない。`RenderCommand::AlphaMaskRect` を発行せず、renderer / host / platform へは渡さず、mask storage が backend で解決可能であることも証明しない。

F5bl が作る成功 value は owner-bearing であり、次の内部境界が table 登録を行うまで alpha storage owner を保持し続ける。

```text
GuiSfntSimpleGlyphRenderFillAlphaMaskResourceReservationConfig:
    mask_id AlphaMaskId

GuiSfntSimpleGlyphRenderFillAlphaMaskResourceReservationOwner:
    owner GuiSfntSimpleGlyphRenderFillAlphaMaskOwner
    mask_id AlphaMaskId
    rect GuiRect
    paint GuiPaint
```

config は value-only で `Clone` / `Copy` を持つ。reservation owner と start error は alpha storage owner を保持するため `Clone` / `Copy` を持たない。

validation は fail closed である。

```text
AlphaMaskId.raw <= 0 -> InvalidMaskId
shape.width_px <= 0 -> ShapeInvalidWidth
shape.height_px <= 0 -> ShapeInvalidHeight
shape.sample_scale <= 0 -> ShapeInvalidSampleScale
shape.coverage_max != sample_scale * sample_scale -> ShapeCoverageMaxMismatch
shape.cell_count != width_px * height_px -> ShapeCellCountMismatch
owner.alpha_max <= 0 -> InvalidAlphaMax
owner.cell_count != shape.cell_count -> AlphaCellCountMismatch
owner.alpha_cells.len != shape.cell_count -> AlphaStorageLenMismatch
owner.alpha_cells.cap != shape.cell_count -> AlphaStorageCapacityMismatch
owner.blend != SourceOver -> UnsupportedBlendMode
```

成功時の `rect` は owner の origin と size から作る。`paint` は owner の fill paint をそのまま保持する。F5bl は alpha Vec を copy しない。success owner の consuming recovery helper は元の `GuiSfntSimpleGlyphRenderFillAlphaMaskOwner` を返せるようにし、次の table 登録境界は reservation owner を消費してから resource を登録し、その後で初めて `RenderCommand::AlphaMaskRect` を構築する。

F5bl は次を呼ばない。

```text
render_command_alpha_mask_rect
render_command_fill_rect
DrawTarget / RenderTarget
platform / host / backend API
Canvas / DOM / minifb
font fallback
zero-fill fallback
per-sample FillRect bridge
alpha Vec copy
2D compositor drain
```

### SFNT simple glyph alpha mask resource table boundary

F5bm は F5bl の reservation owner を消費し、alpha mask id を metadata-only table に登録する内部 alloc/font 境界である。この phase は host-visible resource 登録ではない。`RenderCommand::AlphaMaskRect` を発行せず、renderer / host / platform へ storage を渡さず、mask が presentation layer で解決可能であることも証明しない。

table は `AlphaMaskId`、rect、paint、width、height、cell count、alpha max だけを持つ index である。alpha storage owner は table の `Vec` へ入れず、成功 owner が table owner と registered resource owner を同時に保持する。これにより、metadata だけが残り storage owner を失う partial registration を禁止する。

```text
GuiSfntSimpleGlyphRenderFillAlphaMaskResourceRecord:
    mask_id AlphaMaskId
    rect GuiRect
    paint GuiPaint
    width_px i32
    height_px i32
    cell_count i32
    alpha_max i32

GuiSfntSimpleGlyphRenderFillAlphaMaskResourceTableOwner:
    records Vec ResourceRecord

GuiSfntSimpleGlyphRenderFillAlphaMaskRegisteredResourceOwner:
    reservation GuiSfntSimpleGlyphRenderFillAlphaMaskResourceReservationOwner
    record ResourceRecord

GuiSfntSimpleGlyphRenderFillAlphaMaskResourceTableRegistrationOwner:
    table GuiSfntSimpleGlyphRenderFillAlphaMaskResourceTableOwner
    resource GuiSfntSimpleGlyphRenderFillAlphaMaskRegisteredResourceOwner
```

registration は push 前に次を検査する。

```text
AlphaMaskId.raw <= 0 -> InvalidMaskId
reservation owner invariant mismatch -> corresponding invariant error
reservation rect != owner origin/size -> RectMetadataMismatch
reservation paint != owner fill paint -> PaintMetadataMismatch
blend != SourceOver -> UnsupportedBlendMode
table already contains mask_id -> DuplicateMaskId
Vec push failure -> TablePushFailed
```

`lookup` は metadata record だけを返す。これは id が table 内で一意に登録されていることを示すだけで、storage の借用、host upload、texture availability、renderability を示さない。missing resource、unsupported backend、transport failure は後続 renderer / host layer が `Result` で返す。

成功 owner は callback 型の continuation により updated table owner と registered resource owner を同時に次境界へ渡す。error recovery も table owner と reservation owner を同時に保持する rejected owner を経由し、table だけ、または reservation だけを消費回収する accessor は持たない。

F5bm は次を呼ばない。

```text
render_command_alpha_mask_rect
render_command_fill_rect
DrawTarget / RenderTarget
platform / host / backend API
Canvas / DOM / minifb
font fallback
zero-fill fallback
per-sample FillRect bridge
sample cursor
owner-bearing Vec payload
alpha Vec copy
2D compositor drain
```

### SFNT simple glyph alpha mask prepared command boundary

F5bn は F5bm の registered resource owner を消費し、`RenderCommand::AlphaMaskRect` を作るための metadata を再検証したうえで、resource owner と command を同じ prepared owner に閉じ込める内部 alloc/font 境界である。この phase は command stream emission ではない。`RenderCommand` は Copy value なので、raw command を accessor や任意 callback で外へ出すと resource owner を失った dangling `AlphaMaskId` command を作れる。したがって F5bn は raw command escape を禁止する。

```text
GuiSfntSimpleGlyphRenderFillAlphaMaskResourcePreparedCommandOwner:
    resource GuiSfntSimpleGlyphRenderFillAlphaMaskRegisteredResourceOwner
    command RenderCommand

GuiSfntSimpleGlyphRenderFillAlphaMaskResourcePreparedCommandError:
    kind GuiSfntSimpleGlyphRenderFillAlphaMaskResourcePreparedCommandErrorKind
    resource GuiSfntSimpleGlyphRenderFillAlphaMaskRegisteredResourceOwner
```

prepare は次の順で実行する。

```text
1. registered resource の stored record を読む
2. AlphaMaskId.raw <= 0 を InvalidMaskId として拒否する
3. internal reservation から expected record を再導出する
4. reservation invariant / SourceOver / rect / paint metadata の不一致を typed error にする
5. stored record と expected record の mask id、rect、paint、width、height、cell count、alpha max を比較する
6. 一致した場合だけ render_command_alpha_mask_rect を呼ぶ
7. 返った RenderCommand は prepared owner の内部に保存する
```

prepared owner は `RenderCommand` を返す accessor、borrow accessor、または arbitrary callback helper を持たない。command は後続の formal transport / drain owner が resource lifetime と command lifetime を同時に所有する境界でだけ消費する。error path も command を保持せず、registered resource owner を typed error から回収または free できる形にする。

F5bn は次を呼ばない。

```text
render_command_fill_rect
DrawTarget / RenderTarget
platform / host / backend API
Canvas / DOM / minifb
font fallback
zero-fill fallback
per-sample FillRect bridge
sample cursor
resource table lookup
owner-bearing Vec payload
alpha Vec copy
tile / bitmap transport
2D compositor drain
```

### Software RGBA8888 surface owner boundary

F5bo は F5bn の prepared command を直接消費する compositor phase ではなく、2D renderer と font rasterizer が共有する software pixel memory boundary である。初回 plan review では、RGBA8888 surface owner と SourceOver compositor drain を `alloc/gui/font/sfnt/glyf.nepl` に置く案が block された。pixel buffer は font glyf 固有ではなく render2d 全体の基盤なので、F5bo は `alloc/gui/render2d` に切り出す。

この boundary の最小 contract は次である。

```text
GuiRgba8888SoftwareSurfaceOwner:
    width i32
    height i32
    stride_bytes i32
    byte_len i32
    storage RegionToken u8
```

`storage` は owner が保持する。owner は `Clone` / `Copy` を持たない。raw pointer、raw `RegionToken` accessor、platform surface、DrawTarget、RenderTarget、RenderCommand、Canvas、DOM、minifb、font glyf API は public contract に出さない。

作成時の検査は fail-closed である。

```text
width <= 0 or height <= 0
    -> InvalidGeometry

width * height overflow
    -> PixelCountOverflow

width * 4 overflow
    -> StrideOverflow

height * stride_bytes overflow
    -> ByteLengthOverflow

allocation failure
    -> OutOfMemory
```

pixel write は owner-consuming API とする。

```text
write_pixel owner x y color
    -> Ok updated_owner
    -> Err owner_bearing_write_error
```

pixel read は borrow-only API とする。

```text
read_pixel &owner x y
    -> Result Rgba8888 GuiRgba8888SoftwareSurfaceErrorKind
```

範囲外 index、byte offset overflow、pointer projection failure、load / store failure は enum error kind として返す。unsupported や fallback を silent no-op にしない。

SourceOver alpha-mask drain は次 phase の責務であり、F5bo では実装しない。F5bo はあくまで surface owner の lifetime、bounds、byte layout を固定する。

### SourceOver alpha-mask software drain-start owner boundary

F5bp は F5bn の prepared command owner と F5bo の RGBA8888 software surface owner を同時に消費し、後続の bounded drain step が使う cursor owner を作る境界である。この phase は completed drain ではない。pixel write、SourceOver 合成、dirty region 更新、tile / bitmap transport、host present は実行しない。

```text
GuiSfntSimpleGlyphRenderFillAlphaMaskSoftwareDrainOwner:
    prepared GuiSfntSimpleGlyphRenderFillAlphaMaskResourcePreparedCommandOwner
    surface GuiRgba8888SoftwareSurfaceOwner
    cell_index i32
```

start は次の検査をすべて fail closed に行う。

```text
1. prepared owner 内部の registered resource を internal reservation から再検証する
2. stored record と rederived record の mask id / rect / paint / dimensions / alpha metadata を比較する
3. private command field は start validation helper 内だけで読む
4. command が AlphaMaskRect であることを確認する
5. command payload の mask id / rect / paint が rederived record と一致することを確認する
6. rect origin が 0 以上で、rect size が正であることを確認する
7. checked add で right / bottom を計算する
8. surface width / height が rect を含むことを確認する
9. 成功時だけ cell_index = 0 の drain owner を返す
```

error は prepared owner と surface owner を同時に保持する。片方だけを取り出す consuming accessor は作らない。回収は rejected owner と paired callback だけで行う。

```text
GuiSfntSimpleGlyphRenderFillAlphaMaskSoftwareDrainStartError:
    kind GuiSfntSimpleGlyphRenderFillAlphaMaskSoftwareDrainErrorKind
    prepared GuiSfntSimpleGlyphRenderFillAlphaMaskResourcePreparedCommandOwner
    surface GuiRgba8888SoftwareSurfaceOwner

GuiSfntSimpleGlyphRenderFillAlphaMaskSoftwareDrainRejected:
    prepared GuiSfntSimpleGlyphRenderFillAlphaMaskResourcePreparedCommandOwner
    surface GuiRgba8888SoftwareSurfaceOwner
```

F5bp は raw `RenderCommand` accessor、`&RenderCommand` accessor、command callback、prepared owner と surface owner の split accessor、`gui_rgba8888_software_surface_write_pixel`、DrawTarget、RenderTarget、Canvas、DOM、minifb、platform / host API、fallback、zero-fill fallback を使わない。

### SourceOver alpha-mask software drain-step boundary

F5bq は F5bp の drain owner を消費し、bounded work slice として RGBA8888 software surface へ alpha-mask pixel を SourceOver 合成する境界である。この phase は Web / Native / bare / headless の backend へ present しない。dirty region completion metadata、tile / bitmap transport、FHD 60fps batching、stroke、shadow は後続 phase の責務である。

SourceOver 算術は font/glyf 固有ではなく `alloc/gui/render2d/composite` の純粋 helper とする。

```text
gui_rgba8888_source_over_alpha_mask:
    source Rgba8888
    mask_alpha i32
    mask_alpha_max i32
    dest Rgba8888
    -> Result Rgba8888 GuiRgba8888SourceOverAlphaMaskErrorKind
```

合成式は straight alpha とする。

```text
src_a = mask_alpha * source.a / mask_alpha_max
inv = 255 - src_a
out_alpha_num = src_a * 255 + dest.a * inv
out_a = out_alpha_num / 255
out_premul_num_c = source.c * src_a * 255 + dest.c * dest.a * inv
out_c = if out_alpha_num == 0 then 0 else out_premul_num_c / out_alpha_num
```

割り算は非負整数の signed division による floor とする。`mask_alpha_max <= 0`、`mask_alpha < 0`、`mask_alpha > mask_alpha_max`、`mask_alpha * source.a` overflow、`src_a` が `0..255` の外に出る場合は typed error で返す。`out_a` と各 `out_c` は `u8` cast 前に `0..255` を満たすことを検査する。low alpha 同士の合成でも `out_alpha_num` を分母として保持するため、`source = rgba 255 255 255 1`、`dest = rgba 255 255 255 1` は RGB 255 を超えない。

ソフトウェア描画で 1 画素を書き込む際は、最初に `region_ptr_at` で RGBA の全 4 チャンネルの `MemPtr u8` を取得する。いずれかの取得に失敗した場合は、全チャンネルの値を保持したまま `PointerProjectionFailed` を返す。各チャンネルの書き込みには `store ptr value` を用いる。`GuiRgba8888SoftwareSurfaceOwner` が正規のアロケータから取得した有効な `RegionToken` を保持していれば、ポインタ取得後の `store` は成功する。

drain terminal は completed と budget exhaustion を分ける。

```text
GuiSfntSimpleGlyphRenderFillAlphaMaskSoftwareDrainCompletedOwner:
    prepared GuiSfntSimpleGlyphRenderFillAlphaMaskResourcePreparedCommandOwner
    surface GuiRgba8888SoftwareSurfaceOwner

GuiSfntSimpleGlyphRenderFillAlphaMaskSoftwareDrainTerminal:
    Completed GuiSfntSimpleGlyphRenderFillAlphaMaskSoftwareDrainCompletedOwner
    StepBudgetExhausted GuiSfntSimpleGlyphRenderFillAlphaMaskSoftwareDrainOwner
```

`CompletedOwner` は prepared owner と surface owner を pair のまま保持する。surface だけを返す split accessor は作らない。surface が必要な場合は completed owner を消費し、prepared owner を free してから surface を返す explicit finish helper を使う。

step failure は owner-bearing error とする。

```text
GuiSfntSimpleGlyphRenderFillAlphaMaskSoftwareDrainStepError:
    kind GuiSfntSimpleGlyphRenderFillAlphaMaskSoftwareDrainErrorKind
    owner GuiSfntSimpleGlyphRenderFillAlphaMaskSoftwareDrainOwner
```

drain は次の順で進む。

```text
1. prepared / surface / command / record / rect / bounds を再検証する
2. cell_index < 0 または cell_index > cell_count を reject する
3. cell_index == cell_count なら Completed を返す
4. remaining_steps <= 0 なら InvalidBudget error を返す
5. alpha cell を borrow-only vec::get で読む
6. alpha が 0..alpha_max にあることを検査する
7. rect origin と local cell offset から checked position を計算する
8. surface から destination pixel を borrow read する
9. render2d SourceOver helper で output pixel を作る
10. software surface write が成功した後だけ cell_index を 1 つ進める
11. positive budget を使い切って未完了なら StepBudgetExhausted を返す
```

read / composite failure は元の owner を unchanged で返す。write failure は lower error kind を読み、surface owner を回収し、同じ `cell_index` で drain owner を復元して返す。成功した write の前に `cell_index` を進めてはいけない。

F5bq は F5bj の per-sample `FillRect` bridge、`render_command_fill_rect`、raw `RenderCommand` accessor、DrawTarget、RenderTarget、Canvas、DOM、minifb、platform / backend API、font fallback、zero-fill fallback、silent no-op、alpha Vec clone / copy、byte-backed lookup、old traversal、unchecked rect extent helper を使わない。

### SourceOver alpha-mask dirty-region completion boundary

F5br は F5bq の completed authority に、present / tile transport へ進むための dirty metadata を追加する境界である。この phase でも Web / Native / bare / headless backend へ present しない。正式な tile / bitmap transport、複数 dirty region の集約、FHD 60fps batching、host present は後続 phase の責務である。

completed owner は prepared owner、surface owner、dirty region を同時に保持する。

```text
GuiSfntSimpleGlyphRenderFillAlphaMaskSoftwareDrainCompletedOwner:
    prepared GuiSfntSimpleGlyphRenderFillAlphaMaskResourcePreparedCommandOwner
    surface GuiRgba8888SoftwareSurfaceOwner
    dirty DirtyRegion
```

`dirty` は `DirtyRegion` の Copy metadata であるため、borrowed accessor で読むことを許す。一方で `prepared` と `surface` の split accessor は引き続き禁止する。surface が必要な場合は completed owner を消費し、prepared owner を free して surface owner を返す finish helper を使う。presentation に dirty region が必要な caller は、finish helper の前に dirty accessor で value を読む。

dirty region は record rect から `dirty_region_rect_checked` で作る。F5bp/F5bq の start validation により rect / surface containment はすでに検査済みだが、dirty metadata の authority は `core/gui/dirty_region` の checked constructor である。`dirty_region_rect_checked` が失敗した場合、Full や Empty へ silent conversion せず、`DirtyRegionInvalid` の owner-bearing step error として元の drain owner を返す。

completion branch の順序は次とする。

```text
1. prepared / surface / command / record / rect / bounds を再検証する
2. cell_index == cell_count を確認する
3. record rect から dirty_region_rect_checked で DirtyRegion を作る
4. dirty 作成が成功した後だけ owner から prepared / surface を取り出す
5. prepared + surface + dirty を completed owner に入れる
```

F5br は old FillRect bridge、raw `RenderCommand` accessor、DrawTarget、RenderTarget、Canvas、DOM、minifb、platform / host API、tile / bitmap publish、font fallback、zero-fill fallback、silent no-op、unchecked dirty region fallback を使わない。

### SourceOver dirty region set aggregation boundary

F5bs は F5br の 1 glyph completed dirty metadata と、後続の formal tile / bitmap transport の間に置く pre-transport dirty aggregation contract である。この phase は render2d の generic `surface+dirty owner`、tile list、bitmap payload、host present、platform backend、FHD batching を実装しない。複数 glyph / widget draw が返す dirty を no_alloc の fixed-capacity `DirtyRegionSet` に取り込むための最小 API だけを `core/gui/dirty_region_set` に追加する。

```text
dirty_regions_push_region_checked:
    regions DirtyRegionSet
    region DirtyRegion
    -> Result DirtyRegionSet GuiError
```

`DirtyRegion::Empty` は dirty なしという明示状態であり、既存 set をそのまま返す。これは fallback や silent no-op ではなく、合成単位が「dirty なし」を返したという contract である。

`DirtyRegion::Full` は surface 全体 dirty を意味するため、既存 set の内容に関係なく `dirty_regions_full` を返す。

`DirtyRegion::Rect rect` は必ず `dirty_regions_push_checked` に通す。`dirty_region_rect_unchecked` で作られた invalid rect が混入しても、width / height が負なら `GuiError::InvalidGeometry` として拒否する。`dirty_regions_push_unchecked` や `dirty_region_merge` は使わない。F5bs は bounding rect merge ではなく、fixed-capacity dirty rect set への checked aggregation boundary である。

この phase は allocator、Vec、DOM、Canvas、minifb、DrawTarget、RenderTarget、platform API、present、publish、tile / bitmap transport、fallback を使わない。

### Render2d surface + dirty owner boundary

F5bt は F5bo の `GuiRgba8888SoftwareSurfaceOwner` と F5bs の `DirtyRegionSet` を、`alloc/gui/render2d` の共有 ownership boundary として束ねる phase である。これは formal tile / bitmap transport でも host present でもなく、描画済み surface と dirty metadata を同じ owner として次の transport 設計へ渡すための前段階である。

```text
GuiRgba8888SoftwareSurfaceDirtyOwner:
    surface GuiRgba8888SoftwareSurfaceOwner
    dirty DirtyRegionSet
```

dirty region の追加 API は次の形にする。

```text
gui_rgba8888_software_surface_dirty_owner_push_region_checked:
    owner GuiRgba8888SoftwareSurfaceDirtyOwner
    region DirtyRegion
    -> Result GuiRgba8888SoftwareSurfaceDirtyOwner GuiRgba8888SoftwareSurfaceDirtyPushError
```

`GuiRgba8888SoftwareSurfaceDirtyPushError` は `GuiError` と元の `GuiRgba8888SoftwareSurfaceDirtyOwner` を持つ owner-bearing error である。`dirty_regions_push_region_checked` が失敗した場合、surface を owner から取り出さず、元 owner をそのまま回収できるようにする。成功時だけ surface を move し、更新済み `DirtyRegionSet` と一緒に新しい owner を返す。

公開 accessor は width / height / stride_bytes / byte_len / dirty の Copy metadata だけである。surface の raw accessor、mutable accessor、split accessor は公開しない。`finish_surface` は recovery / teardown 向けに dirty metadata を捨てて surface だけを返す API であり、dirty metadata が必要な caller は `finish_surface` の前に borrowed dirty accessor で読む。

この phase は tile list、bitmap payload、row batch、host present、platform backend、font glyf との直接統合、pixel writing、fallback を実装しない。次の phase はこの owner を formal transport / scheduler / FHD 60fps batching に接続する。

### Render2d validated bitmap frame owner boundary

F5bu は F5bt の `GuiRgba8888SoftwareSurfaceDirtyOwner` を、formal tile / bitmap transport の前段で使う validated bitmap frame owner に変換する phase である。これは host present ではなく、platform API、video memory host import、Canvas / DOM / minifb、row byte copy、tile list はまだ使わない。

```text
GuiRgba8888SoftwareSurfaceDirtyOwner
    + GuiRgba8888BitmapFrameConfig
    -> Result GuiRgba8888BitmapFrameOwner GuiRgba8888BitmapFramePrepareError
```

`GuiRgba8888BitmapFrameConfig` は positive `frame_id` だけを持つ。`frame_id <= 0` は `FrameIdInvalid` として拒否する。`frame_id` は後続 transport が参照する host-facing metadata なので、0 を local sequence として許可しない。

`prepare` は public struct constructor で forged された value を前提に防御的に検査する。順序は次で固定する。

```text
1. frame_id > 0 を検査する
2. borrowed owner から width / height / stride_bytes / byte_len / dirty を読む
3. gui_rgba8888_software_surface_shape width height で shape を再計算する
4. expected stride_bytes / byte_len と owner metadata の完全一致を要求する
5. DirtyRegionSet を Empty / Full / One / Two で match する
6. Rect dirty は x/y >= 0、width/height >= 0、right/bottom overflow、surface bounds を検査する
7. 全 validation 成功後だけ finish_surface で surface owner を move する
```

`GuiRgba8888BitmapFramePrepareErrorKind` は `FrameIdInvalid`、`SurfaceInvalidGeometry`、`SurfaceStrideMismatch`、`SurfaceByteLengthMismatch`、`DirtyRectInvalidOrigin`、`DirtyRectInvalidSize`、`DirtyRectRightOverflow`、`DirtyRectBottomOverflow`、`DirtyRectOutOfBounds` を持つ。prepare error は元 dirty owner を保持する owner-bearing error であり、失敗時に surface owner を失わない。

`GuiRgba8888BitmapFrameOwner` は `frame_id`、width / height / stride_bytes / byte_len、`DirtyRegionSet`、`GuiRgba8888SoftwareSurfaceOwner` を保持する。raw pixel accessor、byte copy、tile list、host present、fallback / silent no-op は含めない。`finish_surface` は frame metadata を捨てて surface owner を返す recovery / teardown API である。

### Render2d row batch plan owner boundary

F5bv は F5bu の `GuiRgba8888BitmapFrameOwner` を、formal byte payload / host present の前段で row batch scheduler が読める row batch plan owner に変換する phase である。これは byte payload 作成、tile list 作成、host present、video memory host call、Canvas / DOM / minifb、fallback ではない。

```text
GuiRgba8888BitmapFrameOwner
    + GuiRgba8888RowBatchPlanConfig
    -> Result GuiRgba8888RowBatchPlanOwner GuiRgba8888RowBatchPlanPrepareError
```

`GuiRgba8888RowBatchPlanConfig` は `max_rows_per_batch` だけを持ち、`max_rows_per_batch <= 0` は `MaxRowsPerBatchInvalid` として拒否する。row count と batch count は scheduler が time slice を決めるための metadata であり、この phase では row bytes や platform queue を作らない。

`GuiRgba8888RowBatchPlanOwner` は元の `GuiRgba8888BitmapFrameOwner`、frame id、width / height / stride_bytes / byte_len、`DirtyRegionSet`、row_start、row_count、batch_count、max_rows_per_batch を保持する。通常の application code による owner aggregate 直 constructor は compiler が拒否するが、compiler memory boundary や trusted producer から forged frame owner が来てもよい前提にし、row planning 前に `frame_id > 0`、`gui_rgba8888_software_surface_shape` による width / height / stride / byte_len 再検証、dirty rect origin / size / right-bottom overflow / surface containment を再検査する。

dirty state は `Empty` / `Full` / `One` / `Two` を明示 `match` で扱う。`Empty` は row_start 0、row_count 0、batch_count 0 の clean-frame plan であり、fallback や silent no-op ではない。`Full` は surface 全体を contiguous row span とする。`One` は checked rect の y..bottom を row span とし、`Two` は 2 個の checked rect を覆う contiguous row span として計画する。固定容量 dirty set の 2 rect を row span に畳むだけであり、tile 分割や byte transport policy は後続 phase に残す。

`GuiRgba8888RowBatchPlanPrepareErrorKind` は `MaxRowsPerBatchInvalid`、`FrameIdInvalid`、`FrameInvalidGeometry`、`FrameStrideMismatch`、`FrameByteLengthMismatch`、`DirtyRectInvalidOrigin`、`DirtyRectInvalidSize`、`DirtyRectRightOverflow`、`DirtyRectBottomOverflow`、`DirtyRectOutOfBounds`、`RowSpanInvalid` を持つ。prepare error は元の bitmap frame owner を保持する owner-bearing error であり、失敗時に surface / frame owner を失わない。

batch count は `row_count + max_rows_per_batch - 1` のような overflow しやすい式を使わず、signed quotient / remainder による ceil division で計算する。`finish_frame` は row plan metadata を捨てて bitmap frame owner を返す recovery / teardown API であり、`finish_surface` とは異なる境界である。この phase は host present、row byte copy、tile list、video memory、Canvas / DOM / minifb、fallback を実装しない。

### Render2d row batch cursor owner boundary

F5bw は F5bv の `GuiRgba8888RowBatchPlanOwner` を、scheduler が 1 batch ずつ進められる row batch cursor owner に変換する phase である。これは byte payload 作成、row copy、tile list、host present、video memory host call、Canvas / DOM / minifb、fallback ではない。

```text
GuiRgba8888RowBatchPlanOwner
    -> gui_rgba8888_row_batch_cursor_start
    -> GuiRgba8888RowBatchCursorOwner
    -> gui_rgba8888_row_batch_cursor_status
    -> gui_rgba8888_row_batch_cursor_next_batch
    -> GuiRgba8888RowBatchCursorBatchOwner
```

`gui_rgba8888_row_batch_cursor_start` は、public owner aggregate や trusted producer から malformed plan owner が渡されてもよい前提で、`gui_rgba8888_row_batch_plan_validate_invariants` により full plan invariant を再検査する。失敗は `GuiRgba8888RowBatchCursorErrorKind::PlanInvariant` に lower `GuiRgba8888RowBatchPlanInvariantErrorKind` を payload として保持し、string や fallback へ潰さない。

`GuiRgba8888RowBatchCursorStatus` は `Ready` / `Complete` の Copy enum である。`batch_index < 0` と `batch_index > batch_count` は typed error、`batch_index == batch_count` だけが `Complete` である。`Complete` の plan owner 回収は `gui_rgba8888_row_batch_cursor_finish_plan` が行い、owner-bearing complete terminal wrapper は作らない。

`gui_rgba8888_row_batch_cursor_next_batch` は `Ready` cursor だけを 1 batch 進める。返す `GuiRgba8888RowBatchDescriptor` は frame_id、batch_index、row_start、row_count、width、height、stride_bytes、byte_len の metadata だけを持つ。caller は descriptor を読んだあと、`gui_rgba8888_row_batch_cursor_batch_finish_cursor` で continuation cursor owner を取り出して次 batch へ進む。次 index は checked arithmetic で計算し、descriptor 範囲も plan row span と frame height の内側にあることを検査する。drain / budget は F5bw には含めず、後続 phase で `status` と `next_batch` を使って設計する。

### Render2d row batch scheduler drain boundary

F5bx は F5bw の `GuiRgba8888RowBatchCursorOwner` を、scheduler の time slice 内で bounded に進める progress-only boundary である。これは row byte payload 作成、row copy、tile / RLE 作成、host present、video memory host call、Canvas / DOM / minifb、fallback ではない。

```text
GuiRgba8888RowBatchCursorOwner
    + remaining_steps
    -> Result GuiRgba8888RowBatchDrainTerminal GuiRgba8888RowBatchDrainError
```

`GuiRgba8888RowBatchDrainTerminal` は owner-bearing struct であり、`GuiRgba8888RowBatchDrainStatus`、continuation cursor owner、emitted count を保持する。`GuiRgba8888RowBatchDrainStatus` は Copy enum の `Completed` / `StepBudgetExhausted` である。terminal 自体は cursor owner を保持するため Clone / Copy を実装しない。

drain は status を budget より先に読む。すでに complete な cursor は、`remaining_steps` が 0 や負数でも `Completed` であり、budget exhaustion に隠れない。`Ready` cursor で `remaining_steps == 0` の場合は step を実行せず `StepBudgetExhausted` を返す。`Ready` cursor で `remaining_steps < 0` の場合は caller bug として `GuiRgba8888RowBatchDrainErrorKind::InvalidBudget` を返し、cursor owner を error に保持する。

positive budget では `gui_rgba8888_row_batch_cursor_next_batch` を 1 回ずつ呼ぶ。成功後は Copy descriptor の batch index が step 前 cursor index と一致すること、continuation cursor index が checked arithmetic で `previous + 1` になることを検査し、破れた場合は `ProgressInvariantInvalid` を返す。`emitted_count` の加算も checked であり、overflow は `EmittedCountOverflow` で owner-bearing error になる。`emitted_count` はこの call で進めた batch descriptor 数であり、transport payload 数や row bytes 数ではない。

### Render2d row batch range metadata boundary

F5by は F5bw の `GuiRgba8888RowBatchCursorBatchOwner` を、byte storage / host present の前段で使う row batch range metadata owner へ変換する phase である。これは row byte copy、tile / RLE 作成、video memory host call、Canvas / DOM / minifb、fallback ではない。

```text
GuiRgba8888RowBatchCursorBatchOwner
    -> gui_rgba8888_row_batch_range_prepare
    -> Result GuiRgba8888RowBatchRangeOwner GuiRgba8888RowBatchRangePrepareError
```

`GuiRgba8888RowBatchRangeOwner` は元の batch owner と Copy metadata の `GuiRgba8888RowBatchRange` を保持する。range metadata は `frame_id`、`batch_index`、`row_start`、`row_count`、width、height、stride_bytes、byte_len、`start_byte_offset`、`byte_count` を持つ。`start_byte_offset` は `row_start * stride_bytes`、`byte_count` は `row_count * stride_bytes` であり、どちらも checked arithmetic で計算する。`width * 4 == stride_bytes`、`height * stride_bytes == byte_len`、`row_start + row_count <= height`、`start_byte_offset + byte_count <= byte_len` を満たさない場合は typed error で止める。

F5by は descriptor を単独の authority として信頼しない。`gui_rgba8888_row_batch_cursor_batch_validate_descriptor_authority` が batch owner 内の continuation cursor と embedded plan を借用し、plan invariant を再検査してから正規 descriptor を再計算する。descriptor が embedded plan 由来の正規値と一致しない場合は `GuiRgba8888RowBatchRangePrepareErrorKind::BatchAuthorityInvalid` に lower `GuiRgba8888RowBatchCursorErrorKind` を保持し、元の batch owner を error から回収できる。

後続の byte storage boundary は range owner を再検証する必要があるため、`gui_rgba8888_row_batch_range_owner_validate_authority` は owner を消費せずに descriptor authority と stored range metadata を再計算して照合する。stored range が正規 range と一致しない場合は `RangeMetadataMismatch` を返す。

continuation cursor の検査も range prepare の責務である。descriptor の batch_index に checked `+ 1` を行い、embedded continuation cursor の index と一致することを確認する。index mismatch は `ContinuationIndexMismatch`、cursor status 自体が invalid な場合は `ContinuationCursorInvalid %GuiRgba8888RowBatchCursorErrorKind` として lower error を保持する。`gui_rgba8888_row_batch_range_prepare` は検査中に `gui_rgba8888_row_batch_cursor_batch_finish_cursor` を呼ばず、success owner の `finish_cursor` / `free` だけが batch owner を消費する。

### Render2d row byte storage boundary

F5bz は F5by の `GuiRgba8888RowBatchRangeOwner` を、formal tile / RLE / host present の前段で使う row byte storage owner へ変換する phase である。これは copied row bytes を作る境界であり、no tile / RLE / host present のまま止める。Canvas / DOM / minifb、video memory host call、platform surface、fallback には進まない。

```text
GuiRgba8888RowBatchRangeOwner
    -> gui_rgba8888_row_byte_storage_prepare
    -> Result GuiRgba8888RowByteStorageOwner GuiRgba8888RowByteStoragePrepareError
```

`GuiRgba8888RowByteStorageOwner` は continuation cursor、Copy metadata の `GuiRgba8888RowBatchRange`、exact `byte_count` で確保した copied byte storage を所有する。source surface storage は private sealed copy helper だけが借用し、public API は source `RegionToken` や `MemPtr` を返さない。prepare は最初に `gui_rgba8888_row_batch_range_owner_validate_authority` を呼び、range owner の descriptor authority、stored range metadata、continuation cursor status を再検証する。再検証が失敗した場合は `RangeAuthorityInvalid %GuiRgba8888RowBatchRangePrepareErrorKind` を返し、元の range owner を owner-bearing error に保持する。

copy は `start_byte_offset + index` と destination index を checked arithmetic で検査し、source projection、source load、destination projection、destination store の失敗を `GuiRgba8888RowByteStorageCopyErrorKind` へ分ける。copy が完全に成功するまでは `gui_rgba8888_row_batch_range_owner_finish_cursor` を呼ばない。copy 失敗後は scratch storage を dealloc し、dealloc 自体が失敗した場合は `ScratchDeallocFailed %GuiRgba8888RowByteStorageCopyErrorKind` として original copy failure と区別する。

### Render2d row tile plan boundary

F5ca は `GuiRgba8888RowByteStorageOwner` を、formal tile payload / RLE / host present の前段となる row tile plan metadata へ変換する phase である。success type は `GuiRgba8888RowTilePlanOwner` であり、exact copied storage owner と Copy metadata の `GuiRgba8888RowTilePlan` を同じ owner に束ねる。ここでは no RLE / host present とし、byte payload 分割、RLE encode、video memory host call、Canvas / DOM / minifb、platform surface、fallback には進まない。

```text
GuiRgba8888RowByteStorageOwner
    -> gui_rgba8888_row_byte_storage_validate_authority
    -> gui_rgba8888_row_tile_plan_prepare
    -> Result GuiRgba8888RowTilePlanOwner GuiRgba8888RowTilePlanPrepareError
```

`gui_rgba8888_row_byte_storage_validate_authority` は copied storage owner を消費せず、continuation cursor の `batch_index - 1` から expected row range を再計算する。stored `GuiRgba8888RowBatchRange` が frame_id / batch_index / row_start / row_count / width / height / stride_bytes / byte_count のいずれかで一致しない場合は `RangeMetadataMismatch` を返す。byte reader や raw storage access は使わない。

`GuiRgba8888RowTilePlan` は frame_id、batch_index、row_start、row_count、width、height、stride_bytes、byte_count、tile_rows、tile_count を持つ。`tile_count` は `row_count / tile_rows` の quotient / remainder から checked ceil として計算し、`row_count + tile_rows - 1` のような overflow しやすい式を使わない。`descriptor_at` は `&GuiRgba8888RowTilePlanOwner` を借用し、まず `gui_rgba8888_row_tile_plan_validate_invariants` を通す。

`GuiRgba8888RowTileDescriptor` の `row_start` は frame-absolute row であり、`byte_offset` は copied row byte storage 先頭からの storage-relative byte offset である。式は `local_row_start = tile_index * tile_rows`、`row_start = plan.row_start + local_row_start`、`byte_offset = local_row_start * stride_bytes`、`byte_count = descriptor.row_count * stride_bytes` とし、`byte_offset + byte_count <= plan.byte_count` を checked に検査する。この descriptor は payload ではなく、後続 phase が payload / RLE / host present へ進むための authority metadata である。

### Render2d row tile payload view boundary

F5cb は `GuiRgba8888RowTilePlanOwner` と tile index から `GuiRgba8888RowTilePayloadOwner` を作る phase である。これは owned payload buffer ではなく、existing copied row storage 上に `GuiRgba8888RowTileDescriptor` を重ねた tile-scoped byte payload view である。追加 allocation、追加 copy、RLE encode、video memory host call、Canvas / DOM / minifb、platform surface、fallback には進まない。

```text
GuiRgba8888RowTilePlanOwner
    -> gui_rgba8888_row_tile_plan_descriptor_at
    -> gui_rgba8888_row_tile_payload_prepare
    -> Result GuiRgba8888RowTilePayloadOwner GuiRgba8888RowTilePayloadPrepareError
```

`prepare` は descriptor lookup の borrowed validation を必ず通す。descriptor invalid は `DescriptorInvalid %GuiRgba8888RowTilePlanDescriptorErrorKind` とし、失敗時は tile plan owner を owner-bearing error で返す。これにより forged plan metadata や out-of-range tile index を panic や silent no-op へ落とさない。

byte read は `gui_rgba8888_row_tile_payload_byte_at owner index` として公開する。`index` は tile-relative byte index であり、まず `0 <= index < descriptor.byte_count` を検査する。その後 `descriptor.byte_offset + index` を checked add し、storage-relative index として `gui_rgba8888_row_byte_storage_byte_at` に渡す。lower storage read failure は `StorageReadFailed %GuiRgba8888RowByteStorageReadErrorKind` に包む。

`gui_rgba8888_row_tile_plan_storage_ref` は raw `RegionToken` / `MemPtr` を返さず、`&GuiRgba8888RowByteStorageOwner` という typed borrowed authority だけを返す。payload view はこの authority を使うが、source surface storage や copied storage の raw pointer を public API に出してはならない。

### Render2d row tile RLE cursor boundary

F5cc は `GuiRgba8888RowTilePayloadOwner` を `GuiRgba8888RowTileRleCursorOwner` へ変換し、tile 内の RGBA8888 pixel run を streaming で 1 件ずつ返す phase である。これは encoded RLE buffer、transport payload、video memory host call、Canvas / DOM / minifb、platform surface、fallback ではない。

```text
GuiRgba8888RowTilePayloadOwner
    -> gui_rgba8888_row_tile_rle_cursor_start
    -> Result GuiRgba8888RowTileRleCursorOwner GuiRgba8888RowTileRleStartError

GuiRgba8888RowTileRleCursorOwner
    -> gui_rgba8888_row_tile_rle_cursor_next_run
    -> Result GuiRgba8888RowTileRleStep GuiRgba8888RowTileRleStepError
```

`GuiRgba8888RowTileRleRun` は `pixel_offset`、`pixel_count`、`Rgba8888 color` を持つ Copy metadata である。`GuiRgba8888RowTileRleCursorOwner` は payload owner、pixel_count、next_pixel_index を持つ owner-bearing cursor なので Clone / Copy を実装しない。`GuiRgba8888RowTileRleStep` は continuation cursor owner と Copy run を束ねる owner-bearing value である。

`start` は payload byte count が正で、4 byte RGBA8888 pixel に整列していることを検査する。失敗は `PayloadByteCountInvalid` または `PayloadByteCountNotRgbaAligned` であり、payload owner を start error に保持する。`status` は `Ready` / `Complete` の Copy enum を返し、`next_pixel_index < 0` と `next_pixel_index > pixel_count` は typed error として止める。

`next_run` は complete cursor に対して silent no-op を返さず、`CursorComplete` を `GuiRgba8888RowTileRleStepError` に入れて cursor owner を保持する。pixel read は `pixel_index * 4`、`base + 1`、`base + 2`、`base + 3` をすべて checked arithmetic で検査し、payload read failure は `PayloadReadFailed %GuiRgba8888RowTilePayloadReadErrorKind` として包む。

### Render2d row tile RLE drain boundary

F5cd は `GuiRgba8888RowTileRleCursorOwner` を scheduler の bounded step として進める row tile RLE drain である。この phase は encoded RLE transport ではなく、cursor progress と emitted run count だけを返す。

```text
GuiRgba8888RowTileRleCursorOwner
    -> gui_rgba8888_row_tile_rle_drain_budget remaining_steps
    -> Result GuiRgba8888RowTileRleDrainTerminal GuiRgba8888RowTileRleDrainError
```

`GuiRgba8888RowTileRleDrainTerminal` は `status`、continuation `cursor`、`emitted_run_count` を持つ owner-bearing terminal であり、Clone / Copy を実装しない。`status` は Copy enum の `Completed` または `StepBudgetExhausted` である。`GuiRgba8888RowTileRleDrainError` も owner-bearing error であり、`InvalidBudget`、`CursorStepFailed %GuiRgba8888RowTileRleStepErrorKind`、`ProgressInvariantInvalid`、`EmittedCountOverflow` を typed kind として保持する。

drain は complete status を budget より先に判定する。complete cursor は `remaining_steps < 0` でも `Completed` として返り、Ready cursor だけが負 budget で `InvalidBudget` になる。`remaining_steps == 0` は step を実行せず `StepBudgetExhausted` を返す。

positive budget では `gui_rgba8888_row_tile_rle_cursor_next_run` を 1 run ずつ呼び、discard する `GuiRgba8888RowTileRleRun` の `pixel_offset == previous_next_pixel_index`、`pixel_count > 0`、`previous_next_pixel_index + pixel_count == continuation.next_pixel_index`、`continuation.next_pixel_index <= pixel_count` を検査する。`emitted_run_count` はこの call で消費した run metadata の数であり、encoded byte count ではない。

この layer は `Vec`、encoded RLE buffer、raw storage accessor、host present、video memory host call、Canvas / DOM / minifb、platform surface、fallback には進まない。formal encoded RLE payload と host presentation は後続 phase で別 owner boundary として設計する。

### Render2d row tile RLE count boundary

F5ce は F5cd の `GuiRgba8888RowTileRleDrainTerminal` が返す slice-local `emitted_run_count` を、future encoded RLE transport の exact capacity 前段として累積する row tile RLE count boundary である。これは encoded RLE buffer ではなく、`GuiRgba8888RowTileRleCursorOwner` と `accumulated_run_count` を同じ `GuiRgba8888RowTileRleCountOwner` に束ねる scheduler-facing owner である。

```text
GuiRgba8888RowTileRleCursorOwner
    -> gui_rgba8888_row_tile_rle_count_start
    -> GuiRgba8888RowTileRleCountOwner

GuiRgba8888RowTileRleCountOwner
    + remaining_steps
    -> gui_rgba8888_row_tile_rle_count_step_budget
    -> GuiRgba8888RowTileRleCountStep
```

`GuiRgba8888RowTileRleCountStepStatus` は `Pending` / `Completed` の Copy enum であり、step 自体は count owner を保持する owner-bearing value なので Clone / Copy を実装しない。`Pending` は lower drain の `StepBudgetExhausted`、`Completed` は lower drain の `Completed` からだけ作る。count step は RLE run を再走査せず、常に `gui_rgba8888_row_tile_rle_drain_budget` に委譲する。

`count_start` は Ready cursor だけを受け入れる。Complete cursor には過去に消費した run 数の evidence が無いため、`InitialCursorComplete` を `GuiRgba8888RowTileRleCountErrorKind` として返す。cursor status 自体が invalid な場合は `InitialCursorInvalid %GuiRgba8888RowTileRleStepErrorKind` で lower kind を保持する。

`count_step_budget` は lower drain terminal から `emitted_run_count` を読み、`accumulated_run_count + emitted_run_count` を checked add する。overflow は `AccumulatedRunCountOverflow` であり、cursor は drain 済み位置まで進んでいる可能性があるため、continuation count owner を偽造してはならない。error は recoverable cursor と prior `accumulated_run_count` を保持し、caller は free または restart を選ぶ。

この layer は `Vec`、encoded RLE buffer、raw storage accessor、host present、video memory host call、Canvas / DOM / minifb、platform surface、fallback、silent no-op には進まない。formal encoded RLE transport は、この count owner が produced した total run count を capacity evidence として別 phase で消費する。

### Render2d row tile RLE completed count boundary

F5cf は F5ce の `GuiRgba8888RowTileRleCountOwner` を、formal encoded RLE transport へ渡せる completed count evidence へ昇格する boundary である。`GuiRgba8888RowTileRleCountCompletedOwner` は元の count owner と `total_run_count` を保持し、cursor が `Complete` で total run count が正の場合だけ作られる。

```text
GuiRgba8888RowTileRleCountOwner
    -> gui_rgba8888_row_tile_rle_count_completed_prepare
    -> Result GuiRgba8888RowTileRleCountCompletedOwner GuiRgba8888RowTileRleCountCompletedError
```

`prepare` は cursor status を先に検査する。cursor status の検査に失敗した場合は `CursorInvalid %GuiRgba8888RowTileRleStepErrorKind`、cursor が `Ready` の場合は `CountNotCompleted` を返す。cursor が `Complete` の場合だけ `accumulated_run_count` を total run count として読み、0 以下なら `TotalRunCountInvalid` を返す。

error は元の count owner を保持する owner-bearing error であり、caller は `error_finish_count_owner` または `error_free` によって明示的に回収する。silent no-op と fallback は行わない。

この layer は encoded RLE buffer、`Vec`、raw storage accessor、host present、video memory host call、Canvas / DOM / minifb、platform surface、fallback には進まない。completed count は後続 transport allocation の exact capacity evidence であり、transport storage そのものではない。

### Render2d row tile RLE encode seed boundary

F5cg は `GuiRgba8888RowTileRleCountCompletedOwner` を、formal encoded RLE transport へ直接渡す前の payload seed に変換する boundary である。`GuiRgba8888RowTileRleEncodeSeedOwner` は underlying `GuiRgba8888RowTilePayloadOwner` と `total_run_count` だけを保持する。これは encoded storage ではなく、次 phase が cursor restart や encoded writer を始めるための所有 seed である。

```text
GuiRgba8888RowTileRleCountCompletedOwner
    -> gui_rgba8888_row_tile_rle_encode_seed_prepare
    -> Result GuiRgba8888RowTileRleEncodeSeedOwner GuiRgba8888RowTileRleEncodeSeedError
```

`prepare` は completed owner の `total_run_count` を再検査する。F5cf の public constructor path では正の値だけが到達するが、internal misuse や将来の constructor 変更を silent no-op にしないため、0 以下なら `TotalRunCountInvalid` として original completed owner を保持した error を返す。成功時は completed owner を count owner、cursor owner、payload owner の順に閉じ、payload seed owner を返す。

この layer は cursor restart、RLE run drain、payload byte read、encoded RLE buffer、`Vec`、raw storage accessor、host present、video memory host call、Canvas / DOM / minifb、platform surface、fallback、silent no-op には進まない。cursor restart の start error、exact encoded buffer allocation、row tile transport ABI は後続 phase の owner boundary として定義する。

### Render2d row tile RLE encode cursor boundary

F5ch は `GuiRgba8888RowTileRleEncodeSeedOwner` を、formal encoded RLE writer が使う ready cursor boundary へ変換する phase である。`GuiRgba8888RowTileRleEncodeCursorOwner` は `GuiRgba8888RowTileRleCursorOwner` と exact `total_run_count` を保持する。これは encoded storage ではなく、payload seed を再度 cursor 化し、後続 writer が run count evidence を失わないようにするための owner boundary である。

```text
GuiRgba8888RowTileRleEncodeSeedOwner
    -> gui_rgba8888_row_tile_rle_encode_cursor_start
    -> Result GuiRgba8888RowTileRleEncodeCursorOwner GuiRgba8888RowTileRleEncodeCursorError
```

`gui_rgba8888_row_tile_rle_encode_cursor_start` は seed owner の `total_run_count` を読んでから payload owner を取り出し、`gui_rgba8888_row_tile_rle_cursor_start` を 1 回だけ呼ぶ。F5cg で seed の `total_run_count` は正値として検査済みであり、direct constructor は public application surface ではないため、この boundary では invalid count branch を追加しない。start failure は `CursorStartFailed %GuiRgba8888RowTileRleStartErrorKind` とし、`GuiRgba8888RowTileRleStartError` と `total_run_count` を owner-bearing error に保持する。caller は lower start error を finish / free して payload owner を明示的に回収できる。

この layer は cursor status 再検査、RLE run drain、`cursor_next_run`、payload byte read、encoded RLE buffer、`Vec`、raw storage accessor、host present、video memory host call、Canvas / DOM / minifb、platform surface、fallback、silent no-op には進まない。`cursor_start` は正で RGBA8888 に整列した payload を `next_pixel_index = 0` かつ正の `pixel_count` の cursor として返すため、成功結果を ready cursor として扱う。

### Render2d row tile RLE writer plan boundary

F5ci は `GuiRgba8888RowTileRleEncodeCursorOwner` を、formal encoded RLE writer が使う byte capacity plan へ変換する phase である。`GuiRgba8888RowTileRleWriterPlanOwner` は `GuiRgba8888RowTileRleCursorOwner`、exact `total_run_count`、exact `encoded_byte_count` を保持する。これは encoded storage ではなく、future writer が確保前に capacity を検査できるようにする owner boundary である。

```text
GuiRgba8888RowTileRleEncodeCursorOwner
    -> gui_rgba8888_row_tile_rle_writer_plan_prepare
    -> Result GuiRgba8888RowTileRleWriterPlanOwner GuiRgba8888RowTileRleWriterPlanError
```

RLE transport の 1 run は固定 12 bytes である。

```text
pixel_offset i32
pixel_count  i32
rgba8888      4 bytes
```

`gui_rgba8888_row_tile_rle_writer_plan_prepare` は formal capacity boundary として `total_run_count > 0` を再検査する。F5cg で通常 path は正値になるが、future writer boundary では forged owner や internal misuse を fail-closed にする必要があるため、0 以下は `TotalRunCountInvalid` として original ready cursor owner を保持した error を返す。`total_run_count * 12` は checked multiplication で検査し、overflow は `EncodedByteCountOverflow` として同じく original ready cursor owner を保持する。

成功時だけ ready cursor owner を閉じて underlying cursor owner を writer plan owner に移す。error path では cursor owner を再構成しない。caller は error から original ready cursor owner を finish / free して明示的に回収できる。

この layer は cursor status 再検査、RLE run drain、`cursor_next_run`、payload byte read、encoded RLE buffer allocation、`Vec`、raw storage accessor、host present、video memory host call、Canvas / DOM / minifb、platform surface、fallback、silent no-op には進まない。actual writer、encoded storage owner、tile transport ABI は後続 phase の owner boundary として定義する。

### Render2d row tile RLE encoded storage boundary

F5cj は `GuiRgba8888RowTileRleWriterPlanOwner` を、formal encoded RLE writer が後続 phase で使う encoded byte storage owner へ変換する phase である。`GuiRgba8888RowTileRleStorageOwner` は `GuiRgba8888RowTileRleCursorOwner`、exact `total_run_count`、exact `encoded_byte_count`、`RegionToken u8` storage を保持する。これは allocation / reservation only boundary であり、RLE run writer ではない。

```text
GuiRgba8888RowTileRleWriterPlanOwner
    -> gui_rgba8888_row_tile_rle_storage_prepare
    -> Result GuiRgba8888RowTileRleStorageOwner GuiRgba8888RowTileRleStoragePrepareError
```

`GuiRgba8888RowTileRleStoragePrepareErrorKind` は少なくとも次を持つ。

```text
EncodedByteCountInvalid
TotalRunCountInvalid
EncodedByteCountOverflow
EncodedByteCountMismatch
AllocationFailed
```

prepare は stored `encoded_byte_count > 0`、stored `total_run_count > 0`、checked `total_run_count * 12`、stored byte count との一致をこの順に検査する。`EncodedByteCountMismatch` は forged / stale plan metadata を拒否するための fail-closed error であり、正常系では発生しない。allocation は exact `encoded_byte_count` bytes だけを確保する。failure path は allocation failure を含めて original writer plan owner を error に保持し、caller が finish / free して明示的に回収できる。

成功時だけ writer plan owner を閉じて underlying cursor owner を storage owner へ移す。`GuiRgba8888RowTileRleStorageOwner` は encoded storage を所有するが、この phase では storage byte の public reader / writer を提供しない。storage の byte 内容は後続 writer が初期化するまでは読めない。

この layer は RLE run drain、`cursor_next_run`、payload byte read、encoded byte write、`Vec`、host present、video memory host call、Canvas / DOM / minifb、platform surface、fallback、silent no-op には進まない。actual run writer、write cursor、tile transport ABI は後続 phase の owner boundary として定義する。

### Render2d row tile RLE run writer cursor boundary

F5ck は `GuiRgba8888RowTileRleStorageOwner` を、encoded byte storage へ 1 run ずつ書く `GuiRgba8888RowTileRleWriteCursorOwner` へ変換する phase である。writer cursor owner は underlying RLE cursor、exact `total_run_count`、exact `encoded_byte_count`、private `RegionToken u8` storage、`written_run_count`、`written_byte_count` を保持する。

```text
GuiRgba8888RowTileRleStorageOwner
    -> gui_rgba8888_row_tile_rle_write_cursor_start
    -> GuiRgba8888RowTileRleWriteCursorOwner

GuiRgba8888RowTileRleWriteCursorOwner
    -> gui_rgba8888_row_tile_rle_write_cursor_step_one
    -> WroteRun GuiRgba8888RowTileRleWriteCursorOwner
    -> Completed GuiRgba8888RowTileRleWriteCursorOwner
```

write record layout は固定 12 bytes である。

```text
byte 0..3    pixel_offset i32 little-endian
byte 4..7    pixel_count i32 little-endian
byte 8       r
byte 9       g
byte 10      b
byte 11      a
```

F5ck は consuming `gui_rgba8888_row_tile_rle_cursor_next_run` で run metadata と next cursor を一度だけ作る。writer は checked base pointer projection 後に `pixel_offset`、`pixel_count`、packed RGBA word の 3 個の i32 word として 12 byte record を store し、その write が成功した場合だけ next cursor を committed cursor として返す。projection / store failure では `gui_rgba8888_row_tile_rle_step_recover_start_cursor` で run 開始時の cursor を復元する。これにより write failure では original cursor と unchanged written counts を owner-bearing error で返せる。

`written_run_count == total_run_count` では lower cursor status を検査し、`Complete` なら `Completed` を返す。lower cursor がまだ `Ready` なら `RunCountExhaustedBeforeCursorComplete` であり、silent no-op や fallback completion にしない。逆に expected run が残っているのに lower cursor が `CursorComplete` を返す場合は `CursorCompleteBeforeExpectedRun` とする。

store / projection failure では `written_run_count` と `written_byte_count` を進めない。storage の対象 12 byte slot に一部 byte が書かれている可能性はあるが、その slot は uncommitted であり、この phase では public reader を提供しない。caller が retry する場合は同じ 12 byte を全て上書きする。

この layer は encoded byte reader、payload byte reader、RLE drain、`Vec`、host present、video memory host call、Canvas / DOM / minifb、platform surface、fallback、silent no-op には進まない。tile transport ABI と host-visible publish は後続 phase の owner boundary として定義する。

### Render2d row tile RLE sealed encoded owner boundary

F5cl は F5ck の `GuiRgba8888RowTileRleWriteCursorOwner` を、formal tile / bitmap transport の前段で使う row tile RLE sealed encoded owner に昇格する phase である。`GuiRgba8888RowTileRleEncodedOwner` は lower `GuiRgba8888RowTileRleCursorOwner`、exact `total_run_count`、exact `encoded_byte_count`、private `RegionToken u8` storage を保持する。

この phase は writer cursor が部分的に書いた storage を host-visible payload として扱わないための gate である。`gui_rgba8888_row_tile_rle_encoded_seal` は、encoded byte count が正、total run count が正、`total_run_count * 12 == encoded_byte_count`、`written_run_count` と `written_byte_count` が範囲内、`written_run_count * 12 == written_byte_count`、`written_run_count == total_run_count`、`written_byte_count == encoded_byte_count` の順に検査する。otherwise valid な count が completion に届いていない場合は `WriterNotComplete` であり、silent completion や fallback completion にしない。

count invariant が通った後でだけ lower cursor status を検査する。lower cursor status error は `CursorStatusInvalid %GuiRgba8888RowTileRleStepErrorKind`、lower cursor が `Ready` なら `CursorNotComplete` である。`Complete` の場合だけ cursor と storage を sealed owner へ move する。すべての seal failure は original `GuiRgba8888RowTileRleWriteCursorOwner` を owner-bearing `GuiRgba8888RowTileRleEncodedSealError` に保持し、fake owner を作らない。

sealed owner は encoded byte reader、storage pointer accessor、raw byte accessor を提供しない。metadata accessor は total run count、encoded byte count、cursor next pixel index、cursor pixel count に限定する。storage teardown は `gui_rgba8888_row_tile_rle_encoded_finish_cursor` と `gui_rgba8888_row_tile_rle_encoded_owner_free` に限り、dealloc storage の後で lower cursor を返すか free する。

この layer は encoded byte reader、payload byte reader、`cursor_next_run`、RLE drain、`Vec`、host present、video memory host call、Canvas / DOM / minifb、platform surface、fallback、silent no-op には進まない。formal tile transport ABI、host present ABI、dirty tile aggregation、FHD 60fps scheduler policy は後続 phase の責務である。

### Render2d row tile RLE packet owner boundary

F5cm は F5cl の `GuiRgba8888RowTileRleEncodedOwner` を、formal tile / bitmap transport の直前で使う row tile RLE packet owner に昇格する phase である。`GuiRgba8888RowTileRlePacketOwner` は sealed encoded owner と `GuiRgba8888RowTileRlePacketDescriptor` を保持するが、encoded byte reader、storage pointer、host present command は持たない。

packet descriptor は frame id、batch index、tile index、plan row range、tile frame-absolute row range、surface width / height、stride bytes、tile rows、tile count、cursor pixel count、total run count、encoded byte count を持つ Copy metadata である。これは host ABI へ渡す data shape を固定するための metadata authority であり、Web / native / headless / bare のどれかに依存した transport object ではない。`plan_row_count` は std layer row tile RLE present-frame owner が tile count を再導出する authority であり、tile 自身の `row_count` と混ぜない。

`gui_rgba8888_row_tile_rle_packet_prepare` は次の順で検査する。

```text
encoded_byte_count > 0
total_run_count > 0
total_run_count * 12 == encoded_byte_count
cursor pixel count > 0
cursor next pixel index == cursor pixel count
payload descriptor is recomputed from its plan
descriptor byte count == cursor pixel count * 4
width > 0
height > 0
width * 4 == stride_bytes
descriptor row count * stride_bytes == descriptor byte count
descriptor row_start + row_count <= height
tile index is in derived tile count
derived tile count == stored plan tile count
```

payload descriptor authority failure is `PayloadDescriptorInvalid %GuiRgba8888RowTilePayloadAuthorityErrorKind` で表す。prepare failure は original sealed encoded owner を owner-bearing `GuiRgba8888RowTileRlePacketPrepareError` に保持し、fake packet owner を作らない。success path だけが sealed owner を packet owner へ move する。

この layer は formal tile / bitmap transport の descriptor sealing までで止まる。byte reader、raw storage、`Vec`、host present、video memory host call、Canvas / DOM / minifb、platform surface、fallback、silent no-op には進まない。actual host ABI、queueing、scheduler、Web/native/headless presenter は後続 phase の責務である。

### std row tile RLE present-frame owner boundary

F5cn は F5cm の packet owner と `SurfaceId` / `FrameId` を束ね、host import 直前の std layer row tile RLE present-frame owner に昇格する phase である。`GuiRgba8888RowTileRlePresentFrameOwner` は packet owner を保持し、`GuiRgba8888RowTileRlePresentDescriptor` は surface id、frame id、packet descriptor copy を保持する。descriptor は Copy metadata だが、actual packet owner は linear resource なので success owner と error は Clone / Copy を実装しない。

prepare は次を順に検査する。

```text
surface_id_raw > 0
frame_id_raw > 0
packet.frame_id == frame_id_raw
width / height / plan_row_count / row_count / stride / tile rows / tile count / pixel count / run count / encoded bytes are positive
plan row extent is inside height
tile row extent is inside height and plan row extent
width * 4 == stride_bytes
derived tile count from plan_row_count and tile_rows == tile_count
tile_index < tile_count
row_count * width == pixel_count
total_run_count * 12 == encoded_byte_count
```

すべての加算と乗算は checked arithmetic を使う。failure は `GuiRgba8888RowTileRlePresentFramePrepareError` に original packet owner を保持し、success path だけが packet owner を `GuiRgba8888RowTileRlePresentFrameOwner` へ move する。

F5cn は `GuiSurfacePresentCommand` を拡張しない。`PresentPixelFrame` や `GuiPixelBufferDescriptor` は既存 pixel-frame boundary であり、row tile RLE host import ではない。actual Web/native/headless presenter は F5cn owner を後続 phase で消費する。host import、byte reader、raw storage、video memory host call、platform API、fallback、silent no-op は F5cn には入れない。

### Supported font containers

標準設計は次を対象にする。

- TTF
- OTF
- TTC
- OTC
- variable font を含む OpenType variation tables
- WOFF / WOFF2 は後続 phase の decode container とする

初期実装で decode できない container は `Unsupported` として返す。別 container へ推測変換しない。

### Writing mode

組方向には次の 4 種類がある。現在の `measure` と `rasterize` は `HorizontalLtr` と `VerticalRl` を扱う。

```text
GuiWritingMode:
    HorizontalLtr
    HorizontalRtl
    VerticalRl
    VerticalLr
```

今後の対象には右から左への横書き、双方向の文字列、左から右へ列を進める縦書き、ルビの配置がある。

### Metrics

Layout engine が使う metrics は rendering engine と同じ font face、size、variation、writing mode、feature set から生成する。

```text
GuiFontMetrics:
    ascent i32
    descent i32
    line_gap i32
    em_size i32

GuiGlyphMetrics:
    advance_x i32
    advance_y i32
    ink_bounds GuiRect
    allocation_bounds GuiRect

GuiRenderedTextMetrics:
    logical_bounds GuiRect
    ink_bounds GuiRect
    allocation_bounds GuiRect
    baseline i32
```

測定だけ host API、描画だけ別 engine という分離は禁止する。Host-provided mock measurer は explicit test utility であり、formal font renderer の代替ではない。

### Ruby, vertical text, math

Furigana / ruby は通常 text と同じ glyph pipeline を通る inline object とする。Ruby text だけを browser ruby layout や DOM に逃がさない。

数式描画は将来の math layout library が `GuiMathInlineBox` 相当の inline object を返し、font renderer と 2D renderer は glyph metrics、path、mask、baseline、ink bounds を共有する。

### Paint integration

Text は fill-only、stroke-only、fill+stroke、shadow をサポートする。Paint / stroke / shadow / blend mode は 2D renderer と共有し、text 専用 color model は作らない。

```text
GuiGlyphPaint:
    fill Option GuiPaint
    stroke Option GuiStroke
    shadows GuiShadowRef
    blend GuiBlendMode
```

fill と stroke が両方 `None` の描画 command は invalid である。透明 fallback や no-op にはしない。

`GuiShadowRef` は no_alloc core と alloc-backed multi-shadow の接点である。

```text
GuiShadowRef:
    NoShadow
    SingleShadow GuiShadow
    ShadowRun GuiShadowRunId

GuiShadowRunId:
    raw i32
```

`core/gui` の F1 実装は `NoShadow` と `SingleShadow` を O(1) value として扱う。複数 shadow は `alloc/gui/render2d` が owns する `Vec GuiShadow` を `GuiShadowRunId` で参照する。したがって high-level design の `shadows Vec Shadow` と no_alloc core の `GuiShadowRef` は矛盾しない。

## Current GUI transport checkpoint

Font renderer と 2D renderer の出力は、最終的に Web / native / bare / headless の共通 presentation contract へ流れる必要がある。現 checkpoint の row tile RLE packet typed record reader は、この接続点の最小 typed read boundary である。

`alloc/gui/render2d/row_tile_rle_packet_record` は `GuiRgba8888RowTileRlePacketRecordReadErrorKind` を返す quarantined typed record reader とし、12 byte RLE record だけを `GuiRgba8888RowTileRleRun` に戻す。raw storage、raw pointer、byte slice は public API に出さない。`std/gui/tile_present_run_cursor` は `GuiRgba8888RowTileRlePresentRunCursorOwner` を持ち、`RunReady` と `Completed` を enum で明示する。font glyph mask や text fill / stroke / shadow の tile 出力は、将来この typed cursor と同じ Result / enum contract へ接続する。

`std/gui/tile_present_command_cursor` は std layer row tile RLE present command cursor であり、`GuiRgba8888RowTileRlePresentCommandCursorOwner` が F5co の lower run cursor owner、descriptor copy、phase を保持する。command stream は `GuiRgba8888RowTileRlePresentCommand::BeginFrame`、`Run`、`GuiRgba8888RowTileRlePresentCommand::EndFrame` からなり、one typed output per public step を contract とする。lower run cursor が `Completed` を返した step は silent transition にせず、同じ public step で EndFrame を返して terminal phase に進む。この layer does not bypass F5co。raw packet storage、byte reader、host import、platform API、fallback は後続 presenter にも持ち込まない。

`std/gui/tile_present_host_command` は std layer row tile RLE present host-command record であり、F5cp の public step descriptor accessor と step result accessor だけから `GuiRgba8888RowTileRlePresentHostCommandRecord` を作る。`GuiRgba8888RowTileRlePresentHostCommandStepResult` は `Record` と `Completed` を enum で分け、record 側は `BeginFrame descriptor`、`RunRecord run_record`、`EndFrame descriptor` のみを持つ。`run_record` は descriptor と `GuiRgba8888RowTileRleRun` の両方を保持する。この shape は does not flatten to kind plus optional run。不正な Run-without-run や run payload 付き EndFrame を表現できない形にするためである。この layer does not bypass F5cp。packet record reader、raw storage、host import、platform API、fallback は使わず、actual Web / native / bare / headless presenter ABI は後続 phase に置く。

`std/gui/tile_present_run_span` は std layer row tile RLE present run-span boundary であり、F5cq の `GuiRgba8888RowTileRlePresentHostCommandRunRecord` に含まれる tile-local linear pixel offset を 1 行以内の `GuiRgba8888RowTileRlePresentRunRowSpan` stream へ分解する。run-span は platform rect ではなく x、y、width、color を持つ専用 value で、高さは常に 1 として accessor から読む。start は descriptor の width / height / row_start / row_count / tile_rows / pixel_count と run offset / count / end を Result enum で検査し、invalid cursor を作らない。step は `local_row = offset / width`、`x = offset % width`、`y = row_start + local_row` を使い、row crossing run を行単位に分割する。remaining が 0 の場合は explicit Completed を返し、empty span、silent no-op、fallback は返さない。この boundary は does not call platform import。F5da-F5de action / driver、F5cs virtual drain、F5cp / F5co lower cursor、packet record reader、raw storage、queue、scheduler、DOM / Canvas / minifb、video memory、DrawTarget / RenderTarget、fallback は使わない。

`std/gui/tile_present_host_import` は std layer row tile RLE present host import request であり、F5cq の `GuiRgba8888RowTileRlePresentHostCommandRecord` を `GuiRgba8888RowTileRlePresentHostImportRequest` に包む。target は `GuiRgba8888RowTileRlePresentHostImportTarget` の `Window WindowId`、`Offscreen`、`Device` だけである。Headless is not a presentation target。headless / text grid は host-command record を test drain で検査する対象であり、presentation request construction では `GuiError::Unsupported` を返す。RGBA8888 row tile RLE 専用 request なので `GuiCapabilities.color_format` が `ColorFormat::FormatRgba8888` でない場合も `GuiError::Unsupported` とする。Window target は `SurfaceKind::WindowPixel`、windowing capability、`default_window = Some` を同時に要求し、unsupported host から Offscreen / Device へ fallback しない。

`std/gui/tile_present_virtual_drain` は std layer row tile RLE present virtual drain であり、headless / test が F5cq host-command record を deterministic に検査するための target-free drain である。`GuiRgba8888RowTileRlePresentVirtualDrain` は phase、surface / frame の `Option`、expected / seen run count、expected / seen pixel count を保持する。これは presentation request ではなく、does not consume F5cr。Begin は expected run / pixel count を std layer descriptor accessor から読み、Run は `run_pixel_offset == seen_pixel_count`、positive run pixel count、checked run end、expected bounds を検査する。End は seen run count と seen pixel count が expected に一致した場合だけ `Ended` へ進む。順序違反、descriptor mismatch、gap / overlap / reorder、incomplete count は `GuiRgba8888RowTileRlePresentVirtualDrainErrorKind` と直前 drain state を持つ error で返す。

`std/gui/tile_present_schedule` は std layer row tile RLE present schedule boundary であり、F5cq host-command record stream を platform host へ渡す前に deterministic な slice budget で区切る。`GuiRgba8888RowTileRlePresentScheduleState` は F5cs virtual drain state と slice-local command / pixel counters だけを保持する。Begin / Run / End の順序、descriptor consistency、`run_pixel_offset == seen_pixel_count` は F5cs virtual drain の single authority に委譲し、schedule layer は重複 validation を持たない。`Yield means exact slice budget` であり、valid record を消費した後に command budget または pixel budget へちょうど到達したことだけを表す。over-budget is a typed error であり、budget を超えた record、または single RunRecord の pixel count が `max_pixels_per_slice` を超える場合は `GuiRgba8888RowTileRlePresentScheduleStepErrorKind` と previous schedule state を返す。timer、queue、host import、F5cr request、platform API、Canvas / DOM / minifb、video memory、fallback、silent no-op はこの boundary に入れない。

`std/gui/tile_present_dispatch` は std layer row tile RLE present scheduled dispatch boundary であり、F5ct schedule decision と F5cr host import request construction を host import execution の手前で接続する。`GuiRgba8888RowTileRlePresentDispatchState` は `GuiRgba8888RowTileRlePresentScheduleState` だけを wrap し、queue、timer、platform handle、video memory、raw packet storage を持たない。step は F5ct before F5cr の順序を守り、まず `gui_rgba8888_row_tile_rle_present_schedule_step_record` で record stream validation と budget decision を確定する。次に F5cr request constructor を呼び、success path では `RequestReady request plus post phase` を返す。post phase は `Continue` / `Yield` / `Completed` の enum であり、exact-budget record の request と Yield、EndFrame の request と Completed を同時に保持する。F5ct / F5cr のどちらで失敗しても previous dispatch state を返し、F5cr failure では更新済み schedule state を採用しない。host import call、platform presenter、DOM / Canvas / minifb、video memory、fallback、silent no-op はこの boundary に入れない。

`std/gui/tile_present_dispatch_loop` は std layer row tile RLE present dispatch loop outcome boundary であり、F5cu の scheduled request と platform executor の host outcome を one-shot pending value で接続する。`GuiRgba8888RowTileRlePresentDispatchLoopPendingRequest` は previous state、next state、`GuiRgba8888RowTileRlePresentHostImportRequest`、post phase を保持するが、Clone / Copy を持たない。`complete_request consumes pending` ため、executor outcome は一回だけ loop state へ反映される。Err outcome は previous state を持つ `HostImportExecutionFailed` error に戻り、Ok outcome は post phase に従って Continue / Yield / Completed の completion に next state を入れる。この boundary は actual host import execution ではなく、Web / native / bare / offscreen presenter が従う std contract である。F5ct / F5cr / F5cs direct call、raw packet storage、queue、timer、scheduler、platform API、DOM / Canvas / minifb、video memory、fallback、silent no-op はここへ入れない。

`std/gui/tile_present_host_execution` は std layer row tile RLE present host execution action boundary であり、F5cr の `GuiRgba8888RowTileRlePresentHostImportRequest` を executor-facing action に写す。`GuiRgba8888RowTileRlePresentHostExecutionAction` は flat target x record action で、WindowBegin、WindowRun、WindowEnd、OffscreenBegin、OffscreenRun、OffscreenEnd、DeviceBegin、DeviceRun、DeviceEnd を持つ。Window variant は `WindowId` と descriptor / run record を payload struct に保持する。Offscreen / Device variant は target が variant 名に含まれるので descriptor または run record を直接保持する。F5cw は F5cr request accessor と F5cq record shape だけを authority とし、does not execute host imports。actual executor の outcome は引き続き `Result unit GuiError` として F5cv `complete_request` へ渡す。F5cv / F5cu / F5ct / F5cs direct call、queue、timer、scheduler、raw packet storage、host execution API、platform API、DOM / Canvas / minifb、video memory、fallback、silent no-op はここへ入れない。

`std/gui/tile_present_host_span_operation` は std layer row tile RLE present host span operation boundary であり、F5cw action を target-qualified operation stream に写す。`GuiRgba8888RowTileRlePresentHostSpanOperationCursor` は `SinglePending operation`、`RunPending target run_span_cursor`、`Completed` の phase だけを持つ。Begin / End は SinglePending operation として 1 step で OperationReady になり、次の step は Completed になる。Run は start で F5df run-span cursor を作り、public step では F5df `run_span_step` を最大 1 回だけ呼ぶ。SpanReady は WindowRunSpan / OffscreenRunSpan / DeviceRunSpan に target を保持したまま写し、F5df start / step error は action または cursor context を保持した Result error に包む。この boundary は actual host import execution、F5da-F5de action driver、F5cs virtual drain、F5cp / F5co lower cursor、raw storage、platform API、DOM / Canvas / minifb、video memory、DrawTarget / RenderTarget、queue、scheduler、fallback、silent no-op へ進まない。

`std/gui/tile_present_scheduled_span_operation` は std layer row tile RLE present scheduled span operation boundary であり、F5dg operation stream を deterministic slice budget で区切る。これは F5ct record scheduler の fallback や再利用ではない。F5ct は F5cq record stream を authority とし、F5dh は F5dg / F5df で検査済みの operation stream を authority とする。`GuiRgba8888RowTileRlePresentScheduledSpanOperationState` は F5dg cursor、slice operation count、slice pixel count を保持する。`OperationReady` は operation、post phase、next state を同時に保持し、exact budget 到達で `Yield` になった operation も caller が必ず実行できる。Begin / End は pixel cost 0、RunSpan は `span.width * span.height` を checked arithmetic で計算する。single span が pixel budget を超える場合、counter overflow、policy invalid、lower F5dg step failure は typed error として返す。`resume_slice` は cursor を保持し、counter だけ reset する。この boundary は host import、platform API、DOM / Canvas / minifb、video memory、queue、timer、record scheduler、fallback、silent no-op を持たない。

`std/gui/tile_present_host_span_operation_attempt` は std layer row tile RLE present host span operation attempt boundary であり、F5dh の `OperationReady` と actual Web / native / bare / headless presenter が返した caller supplied outcome を同じ typed value に対応づける。`GuiRgba8888RowTileRlePresentHostSpanOperationAttempt` は attempted operation と `Result unit GuiError` を保持し、std layer では success / failure outcome を作らない。`attempt_step` は support before equality の順序を守り、F5cy support enum を target support set としてだけ使う。F5cy action validation、F5cw action equality、F5da-F5de action driver へは戻らない。operation equality は 9 variants すべてで variant と target を比較し、Window variants は `window_id_raw`、Begin / End は descriptor、RunSpan は x / y / width / height / RGBA channel を比較する。unsupported と mismatch は fallback や silent no-op にせず、scheduled ready と attempt を保持する typed error として返す。Yield phase is data only であり、この boundary は resume、queue、timer、scheduler、platform API、DOM / Canvas / minifb、video memory、raw storage、fallback を呼ばない。

`std/gui/tile_present_host_span_operation_completion` は std layer row tile RLE present host span operation completion boundary であり、F5di の検査済み `GuiRgba8888RowTileRlePresentHostSpanOperationAttemptStep` を AttemptStep only の入力として受ける。`GuiRgba8888RowTileRlePresentHostSpanOperationCompletion` は successful host outcome を ready phase に従って `Continue state` または `Yield state` に写す。F5dh の `Completed` は operation を持たない terminal なので、per-operation completion does not create Completed。host outcome failure does not publish state であり、`Err host_error` は `GuiRgba8888RowTileRlePresentHostSpanOperationCompletionHostFailed` に host error、ready、attempt、category `Some host_error` を保持する。この boundary は F5di association validation、F5dh step / start / resume、F5cs / F5ct / F5cu、F5cy action validation、F5cw action equality、F5da-F5de action driver、resume、queue、timer、scheduler、platform API、DOM / Canvas / minifb、video memory、raw storage、fallback、silent no-op を呼ばない。

`std/gui/tile_present_host_span_operation_presenter_step` は std layer row tile RLE present host span operation presenter step boundary であり、actual presenter loop の直下に置く F5dk checkpoint である。入力は support set、F5dh ready、presenter supplied attempt だけであり、F5di before F5dj の順序で attempt association と completion mapping を 1 回ずつ合成する。`GuiRgba8888RowTileRlePresentHostSpanOperationPresenterStep` は F5dj completion step を保持する。F5di lower error は `AttemptRejected` として support、ready、attempt、lower、category を保持し、F5dj lower error は `CompletionRejected` として attempt step、lower、category を保持する。F5dk does not execute host imports し、host outcome を合成せず、Completed、scheduler、queue、timer、platform API、DOM / Canvas / minifb、video memory、raw storage、fallback、silent no-op を呼ばない。

`std/gui/tile_present_host_span_operation_presenter_loop` は std layer row tile RLE present host span operation presenter loop boundary であり、actual Web / native / bare / headless presenter loop が F5dh step と F5dk presenter step を直接呼ばないための F5dl checkpoint である。`GuiRgba8888RowTileRlePresentHostSpanOperationPresenterLoopState` は LoopState として support、policy、scheduled state を保持する。`start` は F5dh start を 1 回だけ呼んで LoopState を作る。`request` は F5dh step を 1 回だけ呼び、`OperationReady` を request、F5dh `Completed` を loop `Completed` へ写す。`complete` は F5dk presenter step を 1 回だけ呼び、success branch で F5dj completion step から Continue / Yield を取り出し、support / policy / scheduled state を保持した次の LoopState へ再包装する。F5dl does not execute host imports し、F5dh `resume_slice`、F5di / F5dj direct call、platform API、DOM / Canvas / minifb、video memory、raw storage、queue、timer、real scheduler、fallback、silent no-op を呼ばない。

`std/gui/tile_present_host_span_operation_presenter_outcome` は std layer row tile RLE present host span operation presenter outcome boundary であり、actual presenter が F5dl request から operation を読み、caller supplied outcome を F5di attempt constructor へ渡して F5dl complete へ戻すための F5dm checkpoint である。`GuiRgba8888RowTileRlePresentHostSpanOperationPresenterOutcomeRequest` と `GuiRgba8888RowTileRlePresentHostSpanOperationPresenterOutcomeAttempt` は non-Copy bridge であり、request / outcome binding の replay を避ける。`outcome_request` は F5dl request ready と F5dh ready operation accessor だけを読み、`outcome_attempt` は F5di attempt constructor を 1 回だけ呼び、`outcome_complete` は F5dl complete を 1 回だけ呼ぶ。F5dm does not execute host imports し、F5di validation、F5dk presenter step、F5dj completion step、F5dh start / step / resume、platform API、DOM / Canvas / minifb、video memory、raw storage、queue、timer、real scheduler、fallback、silent no-op、loop `Completed` creation を呼ばない。

`std/gui/tile_present_host_span_operation_presenter_driver` は std layer row tile RLE present host span operation presenter driver boundary であり、actual presenter loop が F5dl start / request と F5dm outcome request / attempt / complete を安全な順序で使うための F5dn checkpoint である。`GuiRgba8888RowTileRlePresentHostSpanOperationPresenterDriverState`、DriverRequestResult、DriverCompletion は non-Copy value であり、同じ state や request の replay を避ける。`start` は F5dl start を 1 回だけ呼び、`request` は DriverState を value として消費して F5dl request を 1 回だけ呼ぶ。F5dm outcome request は F5dl `Request` branch でだけ作られ、F5dl terminal `Completed` と F5dl request error では作られない。`complete` は F5dm outcome attempt と F5dm outcome complete だけを呼び、F5dl Continue / Yield を次の DriverState へ再包装する。F5dn does not execute host imports し、F5dl complete direct call、F5di direct constructor / validation、F5dh direct start / step / resume、platform API、DOM / Canvas / minifb、video memory、raw storage、queue、timer、real scheduler、fallback、silent no-op、synthetic `Result::Ok unit` / `GuiError` creation を呼ばない。

`std/gui/tile_present_host_span_operation_presenter_executor` は std layer row tile RLE present host span operation presenter executor boundary であり、actual Web / native / bare / headless presenter executor が F5dn OutcomeRequest から executor request を作り、executor supplied attempt を F5dn complete へ戻す前の F5do checkpoint である。`GuiRgba8888RowTileRlePresentHostSpanOperationPresenterExecutorRequest` は OutcomeRequest、OutcomeRequest に保持された F5dl request 由来の support、expected span operation を保持する non-Copy value である。`GuiRgba8888RowTileRlePresentHostSpanOperationPresenterExecutorAttempt` は executor が実行した span operation と caller supplied outcome を保持する。request creation は support を caller 引数から受けず、OutcomeRequest から読む。unsupported operation は合成 `Err Unsupported` を F5dn complete へ渡さず、request owner を保持した typed error として返す。complete は support を通過した request と attempt の span operation payload identity を比較し、一致した場合だけ F5dn complete を 1 回だけ呼ぶ。F5do does not execute host imports し、F5dl complete direct call、F5dm outcome attempt / complete direct call、F5di constructor / validation direct call、F5cw action mapping、platform API、DOM / Canvas / minifb、video memory、raw storage、queue、timer、real scheduler、fallback、silent no-op、synthetic `Result::Ok unit` / `GuiError` outcome creation を呼ばない。

`std/gui/tile_present_host_span_operation_presenter_executor_loop` は std layer row tile RLE present host span operation presenter executor loop boundary であり、actual presenter loop が F5dn request と F5do executor request / complete を手動で interleave しないための F5dp checkpoint である。`GuiRgba8888RowTileRlePresentHostSpanOperationPresenterExecutorLoopState` は F5dn DriverState を保持する non-Copy loop state である。`start` は F5dn start を 1 回だけ呼び、`request` は LoopState を value として消費して F5dn request を 1 回だけ呼ぶ。F5dn `Completed` branch では F5do を呼ばず、F5dn `Operation` branch でだけ F5do executor request を作る。`complete` は F5do executor complete を 1 回だけ呼び、F5dn DriverCompletion を Continue / Yield の LoopCompletion へ再包装する。F5dp is not actual Web / native / bare / headless execution であり、F5dn complete direct call、F5dm / F5dl / F5di / F5dh / F5dk / F5dj direct call、F5cw action mapping、platform API、DOM / Canvas / minifb、video memory、raw storage、queue、timer、real scheduler、fallback、silent no-op、synthetic `Result::Ok unit` / `GuiError` outcome creation を呼ばない。

`std/gui/tile_present_host_span_operation_presenter_executor_attempt_driver` は std layer row tile RLE present host span operation presenter executor attempt driver boundary であり、actual Web / native / bare / headless presenter executor が返した executor supplied attempt を F5dp executor loop completion へ戻す F5dq checkpoint である。`GuiRgba8888RowTileRlePresentHostSpanOperationPresenterExecutorAttemptDriverStep` は completion-only の success value とし、F5dp complete に value として消費された request / attempt を保持し直さない。failure は `GuiRgba8888RowTileRlePresentHostSpanOperationPresenterExecutorAttemptDriverCompleteRejected` が category と lower F5dp error だけを保持し、lower F5dp error を recovery authority とする。F5dq は F5dp complete wrapper であり、executor supplied attempt から新しい outcome を作らない。F5do direct complete / request、F5dn / F5dm / F5dl / F5di / F5dh / F5dk / F5dj direct call、old action path、virtual executor、virtual drain、platform API、DOM / Canvas / minifb、video memory、raw storage、queue、timer、scheduler、fallback、silent no-op、synthetic `Result::Ok unit` / `Result::Err GuiError` outcome creation を呼ばない。

`std/gui/tile_present_host_span_operation_presenter_executor_session` は std layer row tile RLE present host span operation presenter executor session boundary であり、actual Web / native / bare / headless presenter loop が ready state、executor pending request、completion result を sentinel / null なしで保持するための F5dr checkpoint である。`GuiRgba8888RowTileRlePresentHostSpanOperationPresenterExecutorSessionState` は `Ready` または `Completed` であり、`Completed` state への request は terminal `Completed` result を返す明示 terminal behavior である。`Ready` state だけが F5dp request を 1 回だけ呼び、operation request は `GuiRgba8888RowTileRlePresentHostSpanOperationPresenterExecutorSessionPending` に移される。`session_complete` は pending request と executor attempt を value として消費し、F5dq attempt driver step だけを 1 回呼ぶ。Continue / Yield は Ready session state へ写す。F5dr は actual execution や real scheduler policy ではなく、F5dp complete / F5do / F5dn / F5dm / F5dl / F5di / F5dh / F5dk / F5dj direct call、old action path、virtual executor、virtual drain、platform API、DOM / Canvas / minifb、video memory、raw storage、queue、timer、scheduler、fallback、silent no-op、synthetic `Result::Ok unit` / `Result::Err GuiError` outcome creation を呼ばない。

`std/gui/tile_present_host_execution_report` は std layer row tile RLE present host execution report boundary であり、F5cw の `GuiRgba8888RowTileRlePresentHostExecutionAction` と executor outcome を action context and executor outcome を失わない report に束ねる。`GuiRgba8888RowTileRlePresentHostExecutionReport` は action と `GuiRgba8888RowTileRlePresentHostExecutionReportKind` を持ち、kind は `Succeeded` または `Failed GuiError` である。F5cx は not actual execution and not pending completion であり、actual Web / native / bare executor、F5cv pending completion、scheduler、queue、timer、platform API、DOM / Canvas / minifb、video memory、fallback、silent no-op には進まない。caller は `report_outcome` で元の `Result unit GuiError` を取り出し、F5cv `complete_request` へ渡せる。

`std/gui/tile_present_host_executor` は std layer row tile RLE present host executor boundary であり、actual Web / native / bare executor の手前で support contract と report/action association を検査する。`GuiRgba8888RowTileRlePresentHostExecutorSupport` は Window、Offscreen、Device とその非空の組み合わせだけを表す enum であり、supports-nothing state を表現しない。`GuiRgba8888RowTileRlePresentHostExecutorError` は `UnsupportedAction` または `ReportActionMismatch` と、category、expected action、reported action option を持つ typed error である。`validate_report_for_action` はまず support を検査し、次に report が保持する action と expected action の full action identity を比較する。full action identity は variant だけでなく window、surface、frame、packet metadata、run offset、run count、RGBA channel を含む。matching action の failed report は valid association として通し、execution outcome の解釈は F5cx `report_outcome` と F5cv completion に残す。この boundary は actual host import execution、F5cv pending completion、F5cu / F5ct / F5cs / F5cp / F5co、F5cr request construction、raw storage、host API、platform API、queue、timer、scheduler、DOM / Canvas / minifb、video memory、fallback、silent no-op を提供しない。

`std/gui/tile_present_host_report_loop_bridge` は std layer row tile RLE present host report loop bridge boundary であり、F5cv pending request、F5cw action decoding、F5cx report outcome、F5cy executor validation を loop completion の手前で束ねる。`GuiRgba8888RowTileRlePresentHostReportLoopBridgeError` は validation failure または loop completion failure を enum payload として保持し、category と loop state を同時に返す。contract は validation before completion である。まず pending request accessor から request を読み、F5cw action を作り、F5cy `validate_report_for_action` で support と full action identity を検査する。validation failure では F5cv `complete_request` を呼ばず、pending の previous state を保持した error を返す。validation success の場合だけ F5cx `report_outcome` で `Result unit GuiError` を取り出し、F5cv `complete_request` に pending value を消費させる。matching action の failed report は F5cv の `HostImportExecutionFailed` へ進み、wrong action report は completion 前に `ExecutorValidationFailed` で止まる。この boundary も actual host import execution、F5cu / F5ct / F5cs / F5cp / F5co、F5cr request construction、raw storage、host API、platform API、queue、timer、scheduler、DOM / Canvas / minifb、video memory、fallback、silent no-op を提供しない。

`std/gui/tile_present_host_execution_driver` は std layer row tile RLE present host execution driver boundary であり、F5cv の one-shot pending request を actual Web / native / bare / headless executor が読む action と completion 用 pending value の組に束ねる。`GuiRgba8888RowTileRlePresentHostExecutionDriverPending` は `GuiRgba8888RowTileRlePresentDispatchLoopPendingRequest` と `GuiRgba8888RowTileRlePresentHostExecutionAction` を保持し、pending を所有するため Clone / Copy を持たない。`prepare` は pending request accessor から request を読み、F5cw action を 1 回だけ導出して original pending value と一緒に保持する。executor は `pending_action` で action を読み、実行結果は `Result unit GuiError` として `complete_outcome` に返す。`complete_outcome` は stored action と outcome から F5cx report を作り、F5cz bridge に validation before completion と loop completion を委譲する。F5da は F5cv `complete_request`、F5cy validation、F5cr request construction を直接呼ばず、actual platform API、DOM / Canvas / minifb、video memory、queue、timer、scheduler、F5cu / F5ct / F5cs / F5cp / F5co、raw storage、fallback、silent no-op を提供しない。

`std/gui/tile_present_virtual_executor` は std layer row tile RLE present virtual host executor boundary であり、F5da の one-shot driver pending を deterministic headless / test executor で消費する。`GuiRgba8888RowTileRlePresentVirtualExecutor` は F5cy support と F5cs virtual drain を保持し、F5cw action を F5cq host-command record へ total mapping して virtual drain に流す。support preflight は drain mutation より前に行うため、`SupportRejected` では recovery executor が unchanged のまま返る。`DrainFailed` でも F5da `complete_outcome` に Err outcome を渡して pending を one-shot cleanup し、recovery executor は失敗前の original executor とする。driver completion が想定と矛盾して Ok を返す場合は `InconsistentCompletion` として typed error にする。F5db は actual Web / native / bare presenter ではなく fallback でもない。F5cv direct completion、F5cz direct bridge、F5cr request construction、actual platform API、DOM / Canvas / minifb、video memory、queue、timer、scheduler、F5cu / F5ct / F5cp / F5co、raw storage、fallback、silent no-op を提供しない。

`std/gui/tile_present_host_action_sink` は std layer row tile RLE present host action sink boundary であり、actual Web / native / bare presenter が返した executor-supplied outcome を `GuiRgba8888RowTileRlePresentHostActionSinkStep` に包む。F5dc は F5cy `require_supported` を step construction より前に呼び、unsupported target は `UnsupportedAction` として返す。F5dc does not manufacture success。`Result::Ok unit` や fallback success は作らず、caller から渡された `Result unit GuiError` を保持するだけである。この boundary は actual platform execution、F5da driver pending ownership、F5da completion、F5cx report construction、F5cz bridge、F5cr request construction、queue、timer、scheduler、raw storage、DOM / Canvas / minifb、video memory、fallback、silent no-op を提供しない。

`std/gui/tile_present_host_action_sink_driver` は std layer row tile RLE present host action sink driver boundary であり、F5dc の support preflight / executor-supplied outcome packaging と F5da の one-shot driver completion を接続する。`GuiRgba8888RowTileRlePresentHostActionSinkDriverStep` は F5dc sink step と dispatch loop completion を保持する。F5dd はまず F5da driver pending から action を借用で読み、F5dc `gui_rgba8888_row_tile_rle_present_host_action_sink_step` に caller-supplied outcome を渡す。F5dc が `SinkRejected` になる場合は F5da completion を呼ばず、original driver pending を owner-bearing error に入れて返す。F5dc が成功した場合だけ、同じ outcome で F5da `complete_outcome` を呼ぶ。F5dd does not manufacture executor outcome。`Result::Ok unit` や synthetic `Result::Err` を作らず、actual executor が返した `Result unit GuiError` だけを渡す。この boundary は F5cv direct completion、F5cz bridge direct call、F5cx report construction、F5cr request construction、F5db virtual executor、F5cu / F5ct / F5cs / F5cp / F5co、queue、timer、scheduler、raw storage、DOM / Canvas / minifb、video memory、fallback、silent no-op を提供しない。

`std/gui/tile_present_host_action_attempt_driver` は std layer row tile RLE present host action attempt driver boundary であり、actual executor の action attempt と F5da driver pending の action identity を F5dd の前で固定する。`GuiRgba8888RowTileRlePresentHostActionAttempt` は attempted action と executor-supplied outcome を保持する。F5de は driver pending から expected action を借用で読み、attempted action と F5cy full action equality で比較する。mismatch では F5dd を呼ばず、`AttemptActionMismatch` owner-bearing error に expected action、attempted action、`GuiError::InvalidCommand` category、original driver pending を保持する。match した場合だけ、attempt outcome を F5dd action sink driver に委譲する。F5de does not manufacture executor outcome。`Result::Ok unit` や synthetic `Result::Err` を作らず、attempt が持つ `Result unit GuiError` だけを渡す。この boundary は F5dc direct call、F5cv direct completion、F5cz bridge direct call、F5cx report construction、F5cr request construction、F5db virtual executor、queue、timer、scheduler、raw storage、DOM / Canvas / minifb、video memory、fallback、silent no-op を提供しない。

`std/gui/tile_present_host_span_operation_presenter_executor_session_turn` は std layer row tile RLE present host span operation presenter executor session turn boundary であり、actual Web / native / bare / headless scheduler の手前で F5dr session state と pending executor request のどちらを所有しているかを 1 turn 分の typed state として表す F5ds checkpoint である。`GuiRgba8888RowTileRlePresentHostSpanOperationPresenterExecutorSessionTurnState` は `Session` または `Pending` だけを持ち、no separate Completed turn state とする。terminal completion の authority は F5dr `GuiRgba8888RowTileRlePresentHostSpanOperationPresenterExecutorSessionState` と F5dr session request に残す。`turn_poll` は `Pending` を value として消費して executor へ渡し、`Session` の場合だけ F5dr session request を 1 回だけ呼ぶ。`turn_complete` は F5dr session complete だけを 1 回呼び、Continue / Yield を `Session` turn state へ戻す。F5ds は real scheduler policy、queue、timer、platform API、DOM / Canvas / minifb、video memory、raw storage、fallback、silent no-op、synthetic outcome creation を提供しない。

`std/gui/tile_present_host_span_operation_presenter_executor_session_turn_step` は std layer row tile RLE present host span operation presenter executor session turn step boundary であり、F5ds poll / complete の戻り値を future Web / native / bare / headless driver が同じ shape で扱えるようにする F5dt checkpoint である。`GuiRgba8888RowTileRlePresentHostSpanOperationPresenterExecutorSessionTurnStepResult` は `Execute`、`Continue`、`Yield`、`Completed` を持つ。`Completed` は transient Completed result であり、persistent state ではない。start is setup authority なので `turn_step_start` は F5ds `turn_start` を 1 回だけ呼び、step result ではなく F5ds turn state をそのまま返す。`turn_step_poll` は F5ds `turn_poll` だけを 1 回呼び、`Execute` / `Completed` を step result へ写す。`turn_step_complete` は F5ds `turn_complete` だけを 1 回呼び、`Continue` / `Yield` を step result へ写す。F5dt は lower F5dr / F5dp / F5dq、old action path、raw storage、platform API、DOM / Canvas / minifb、video memory、queue、timer、real scheduler、fallback、silent no-op を提供しない。

`std/gui/tile_present_host_span_operation_presenter_executor_session_turn_driver` は std layer row tile RLE present host span operation presenter executor session turn driver boundary であり、F5dt `Execute` result を actual executor が扱える owner-bearing pending value に包む F5du checkpoint である。`GuiRgba8888RowTileRlePresentHostSpanOperationPresenterExecutorSessionTurnDriverPending` は F5dr session pending request を所有する。executor は caller supplied outcome だけを返し、operation identity は `turn_driver_pending_operation` が F5ds borrowed request accessor と F5do `executor_request_operation` から読む borrowed expected operation によって決まる。`turn_driver_complete` は borrowed expected operation と caller supplied outcome から F5do `executor_attempt` を 1 回だけ作り、F5dt `turn_step_complete` を 1 回だけ呼ぶ。これにより prevents operation mismatch がこの boundary の契約になる。F5du は F5do complete / request、F5dr / F5dp / F5dq direct completion、old action path、raw storage、platform API、DOM / Canvas / minifb、video memory、queue、timer、real scheduler、fallback、silent no-op、synthetic `Result::Ok unit`、synthetic `Result::Err GuiError::` を提供しない。

`std/gui/tile_present_host_span_operation_presenter_executor_session_turn_scheduler` は std layer row tile RLE present host span operation presenter executor session turn scheduler decision boundary であり、F5du driver step result を target-neutral scheduler decision に写す F5dv checkpoint である。`GuiRgba8888RowTileRlePresentHostSpanOperationPresenterExecutorSessionTurnSchedulerDecision` は `Execute`、`ContinueNow`、`ScheduleOneShot`、`Completed` を持つ。`ScheduleOneShot` は timer registration ではなく、validated delay と turn state を持つ scheduled state である。policy constructor と `scheduler_decide` はどちらも `yield_delay_ms >= 0` を検査する。decide 時に invalid policy が見つかった場合は owner-bearing policy error として original step owner、`PolicyInvalid` kind、`GuiError::InvalidCommand` category を保持する。F5dv は F5du start / poll / complete / pending operation helper、timer API、queue、real scheduler backend、platform API、DOM / Canvas / minifb、video memory、raw storage、DrawTarget / RenderTarget、fallback、silent no-op、synthetic `Result::Ok unit`、synthetic `Result::Err GuiError::` を提供しない。

`std/gui/tile_present_host_span_operation_presenter_executor_session_turn_timer` は std layer row tile RLE present host span operation presenter executor session turn timer request boundary であり、F5dv scheduler decision を target-neutral timer request value に写す F5dw checkpoint である。`GuiRgba8888RowTileRlePresentHostSpanOperationPresenterExecutorSessionTurnTimerReady` は `Execute`、`ContinueNow`、`ScheduleTimer`、`Completed` を持つ。`ScheduleTimer` は owner-bearing timer pending を持ち、pending は F5dv scheduled state と std `TimerRequest` を所有する。timer policy は `WindowId` と `TimerId` を持ち、policy constructor と interpret はどちらも `timer_id_raw > 0` を検査する。`TimerRequest` は policy と scheduled delay の検査後にだけ作り、one-shot contract として `repeating false` を固定する。invalid policy と invalid scheduled delay は original scheduler decision を保持する owner-bearing interpret error になる。timer completion は pending request timer id、incoming `TimerEvent` timer id、tick を検査し、成功時だけ scheduled turn state を回収して F5dv `ContinueNow` decision を返す。F5dw は timer backend registration、queue、real scheduler backend、platform API、DOM / Canvas / minifb、video memory、raw storage、DrawTarget / RenderTarget、fallback、silent no-op、synthetic `Result::Ok unit`、synthetic `Result::Err GuiError::` を提供しない。

`std/gui/tile_present_host_span_operation_presenter_executor_session_turn_virtual_timer` は std layer row tile RLE present host span operation presenter executor session turn virtual timer bridge であり、F5dw timer pending と F5dy virtual timer を deterministic headless / offscreen test 用に接続する F5dz checkpoint である。`GuiRgba8888RowTileRlePresentHostSpanOperationPresenterExecutorSessionTurnVirtualTimerPending` は F5dw pending と `GuiVirtualTimerState` を所有する。schedule は F5dw pending から `TimerRequest` を borrowed で読み、`gui_virtual_timer_schedule` を 1 回だけ呼ぶ。advance は `gui_virtual_timer_advance` を 1 回だけ呼び、`Option::None` なら next pending を返し、`GuiEvent::Timer` なら F5dw `turn_timer_complete` を 1 回だけ呼ぶ。schedule failure は original pending と original virtual state、advance failure は original combined pending、unexpected event は pending と advance-after virtual timer state と event、timer complete failure は F5dw complete error と advance-after virtual timer state を保持する。F5dz は scheduler loop、actual timer backend、queue、platform API、DOM / Canvas / minifb、video memory、DrawTarget / RenderTarget、fallback、silent no-op、loop drain を提供しない。

`std/gui/tile_present_host_span_operation_presenter_executor_session_turn_virtual_scheduler` は std layer row tile RLE present host span operation presenter executor session turn virtual scheduler state boundary であり、F5ea checkpoint である。`GuiRgba8888RowTileRlePresentHostSpanOperationPresenterExecutorSessionTurnVirtualSchedulerState` は `Turn`、`WaitingTimer`、`Execute`、`Completed` を持つ。`GuiVirtualTimerState` は policy に入れず、`Turn`、`Execute`、`Completed` の phase payload または F5dz `WaitingTimer` pending に dynamic state として保持する。`ContinueNow` は reusable scheduler decision へ戻さず、次に driver poll できる `Turn` phase へ写す。`ScheduleTimer` だけが F5dz schedule を呼ぶ。timer advance で F5dz `Ready` decision が返った場合、F5dw / F5dy / F5dz の one-shot contract により timer は完了済みなので、F5ea は `gui_virtual_timer_empty` を明示的な dynamic state として decision boundary へ戻す。F5ea は actual scheduler loop、timeslice policy、event queue、drain、platform timer backend、DOM / Canvas / minifb、video memory、fallback、silent no-op を提供しない。

`std/gui/tile_present_host_span_operation_presenter_executor_session_turn_virtual_scheduler_step` は std layer row tile RLE present host span operation presenter executor session turn virtual scheduler single step boundary であり、F5eb checkpoint である。`GuiRgba8888RowTileRlePresentHostSpanOperationPresenterExecutorSessionTurnVirtualSchedulerStepResult` は `Advanced`、`BlockedWaitingTimer`、`BlockedExecute`、`Completed` を持つ。Turn path は F5du driver poll、F5dv scheduler decision、F5ea timer decision をこの順序で 1 回ずつ呼ぶ。poll failure と scheduler decision failure は current `GuiVirtualTimerState` と lower error を保持する。F5ea timer decision failure は F5ea owner-bearing lower error をそのまま保持する。`WaitingTimer`、`Execute`、`Completed` phase は scheduler loop 側の外部 authority を必要とするため、成功でも no-progress `Ok same state` にはせず `BlockedWaitingTimer`、`BlockedExecute`、`Completed` として明示的に返す。F5eb は loop drain、timeslice policy、event queue、timer backend、platform API、fallback、silent no-op を提供しない。

`std/gui/tile_present_host_span_operation_presenter_executor_session_turn_virtual_scheduler_drain` は std layer row tile RLE present host span operation presenter executor session turn virtual scheduler bounded drain boundary であり、F5ec checkpoint である。`GuiRgba8888RowTileRlePresentHostSpanOperationPresenterExecutorSessionTurnVirtualSchedulerDrainPolicy` は F5eb step policy と `max_advance_count` だけを保持し、dynamic `GuiVirtualTimerState`、backend handle、queue state を保持しない。`GuiRgba8888RowTileRlePresentHostSpanOperationPresenterExecutorSessionTurnVirtualSchedulerDrainResult` は `BudgetExhausted`、`BlockedWaitingTimer`、`BlockedExecute`、`Completed` を持つ。`max_advance_count < 0` は policy construction と drain entry の両方で `PolicyInvalid` になり、`max_advance_count == 0` は F5eb step を呼ばず `BudgetExhausted` として original state と `remaining_count` を返す。F5eb `Advanced` だけが budget を 1 消費して再帰的に継続し、`BlockedWaitingTimer`、`BlockedExecute`、`Completed` は budget を消費せず typed terminal として返る。F5eb step failure は lower error だけを `StepFailed` に保持し、original scheduler state を重複保持しない。F5ec は timer advance、executor completion、real scheduler loop、platform timer backend、fallback、silent no-op を提供しない。

`std/gui/tile_present_host_span_operation_presenter_executor_session_turn_virtual_scheduler_transition` は std layer row tile RLE present host span operation presenter executor session turn virtual scheduler transition boundary であり、F5ed checkpoint である。`GuiRgba8888RowTileRlePresentHostSpanOperationPresenterExecutorSessionTurnVirtualSchedulerTransition` は `YieldSlice`、`AwaitTimer`、`ExecuteHostAction`、`Done` を持つ。F5ed は F5ec `BudgetExhausted` を `YieldSlice`、`BlockedWaitingTimer` を `AwaitTimer`、`BlockedExecute` を `ExecuteHostAction`、`Completed` を `Done` へ写す。Transition payload は F5ec drain payload struct を保持せず、state / pending / execute / completed と `remaining_count` を transition-owned payload として保持する。`remaining_count` は F5ec terminal から読んだ値を正規化、減算、再計算せず保持する。F5ed は timer advance、executor completion、F5ec drain 再実行、F5eb step、real scheduler loop、platform timer backend、queue、fallback、silent no-op を提供しない。

`std/gui/tile_present_host_span_operation_presenter_executor_session_turn_virtual_scheduler_slice` は std layer row tile RLE present host span operation presenter executor session turn virtual scheduler slice boundary であり、F5ee checkpoint である。F5ee は F5ec bounded drain と F5ed transition を 1 work slice として接続する。Policy は F5ec drain policy と `yield_delay_ms` だけを保持し、`yield_delay_ms` は policy construction と slice entry の両方で 0 以上に検査する。`GuiRgba8888RowTileRlePresentHostSpanOperationPresenterExecutorSessionTurnVirtualSchedulerSliceResult` は `YieldSlice`、`AwaitTimer`、`ExecuteHostAction`、`Done` を持つ。`YieldSlice` は state、`remaining_count`、`yield_delay_ms` を保持し、`AwaitTimer`、`ExecuteHostAction`、`Done` はそれぞれ pending / execute / completed authority と `remaining_count` を保持する。F5ee public entry は F5ec drain を 1 回だけ呼び、成功時だけ F5ed transition mapping を 1 回だけ呼ぶ。Slice payload は F5ec / F5ed payload struct を保持せず、slice-owned payload として詰め替える。Drain failure は lower F5ec error だけを保持する。F5ee は F5eb step 直接呼び出し、timer advance、executor completion、real scheduler loop、platform timer backend、queue、fallback、silent no-op を提供しない。

`std/gui/tile_present_host_span_operation_presenter_executor_session_turn_virtual_scheduler_loop` は std layer row tile RLE present host span operation presenter executor session turn virtual scheduler loop boundary であり、F5ef checkpoint である。F5ef は F5ee `virtual_scheduler_slice` の result を real scheduler loop / headless app-loop が扱える loop-owned result へ詰め替える。Policy は F5ee slice policy だけを保持する。`GuiRgba8888RowTileRlePresentHostSpanOperationPresenterExecutorSessionTurnVirtualSchedulerLoopResult` は `Yield`、`AwaitTimer`、`ExecuteHostAction`、`Done` を持つ。`Yield` は state、`remaining_count`、`yield_delay_ms` を保持し、`AwaitTimer`、`ExecuteHostAction`、`Done` は pending / execute / completed authority と `remaining_count` を保持する。F5ef public step は F5ee `virtual_scheduler_slice` を 1 回だけ呼び、F5ee payload struct を loop payload として保持しない。Failure は lower-only slice error として F5ee slice error だけを保持する。F5ef は F5ec / F5ed / F5eb / F5ea を直接呼ばず、timer advance、executor completion、actual while loop、platform timer backend、queue、fallback、silent no-op を提供しない。

`std/gui/tile_present_host_span_operation_presenter_executor_session_turn_virtual_scheduler_loop_action` は std layer row tile RLE present host span operation presenter executor session turn virtual scheduler loop action boundary であり、F5eg checkpoint である。F5eg は F5ef `GuiRgba8888RowTileRlePresentHostSpanOperationPresenterExecutorSessionTurnVirtualSchedulerLoopResult` を `GuiRgba8888RowTileRlePresentHostSpanOperationPresenterExecutorSessionTurnVirtualSchedulerLoopAction` へ total mapping で写す。`loop_action_from_result` は `Yield` を `YieldToClock`、`AwaitTimer` を `AwaitTimerAdvance`、`ExecuteHostAction` を `ExecuteHostAction`、`Done` を `Complete` へ explicit match で詰め替える。F5eg action payload は F5ef payload struct を保持せず、state / pending / execute / completed authority、`remaining_count`、`yield_delay_ms` を action-owned payload として保持する。F5eg は timer advance、executor completion、real scheduler loop、native / bare / headless real backend、queue、fallback、silent no-op を提供しない。次の slice はこの action を consumed authority として扱い、timer / executor の実処理では `Result` を返す。

`std/gui/tile_present_host_span_operation_presenter_executor_session_turn_virtual_scheduler_loop_timer_advance` は std layer row tile RLE present host span operation presenter executor session turn virtual scheduler loop timer advance boundary であり、F5eh checkpoint である。F5eh は F5eg `AwaitTimerAdvance` payload を consumed authority として受け、F5ea `virtual_scheduler_advance_timer` を 1 回だけ呼ぶ。`loop_timer_advance` は `GuiRgba8888RowTileRlePresentHostSpanOperationPresenterExecutorSessionTurnVirtualSchedulerLoopActionAwaitTimerAdvance`、`TurnTimerPolicy`、`delta_ms` だけを受け取り、general `LoopAction` や `loop_action_from_result` を扱わない。`remaining_count` は pending owner を消費する前に保持され、成功時は `GuiRgba8888RowTileRlePresentHostSpanOperationPresenterExecutorSessionTurnVirtualSchedulerLoopTimerAdvanceCompleted` として次 state と original `remaining_count` を返す。失敗時は lower F5ea `GuiRgba8888RowTileRlePresentHostSpanOperationPresenterExecutorSessionTurnVirtualSchedulerAdvanceError` と original `remaining_count` を `AdvanceFailed` に保持する。F5eh は executor completion、yield-to-clock handling、real scheduler loop、native / bare / headless backend、queue、fallback、silent no-op を提供しない。

`std/gui/tile_present_host_span_operation_presenter_executor_session_turn_virtual_scheduler_loop_executor_complete` は std layer row tile RLE present host span operation presenter executor session turn virtual scheduler loop executor complete boundary であり、F5ei checkpoint である。F5ei は F5eg `ExecuteHostAction` payload を consumed authority として受け、caller supplied `Result unit GuiError` を F5du `turn_driver_complete` へ 1 回だけ戻す。driver complete が成功した場合だけ F5dv `scheduler_decide` を 1 回呼び、その decision を F5ea `virtual_scheduler_decide` へ 1 回だけ渡す。`loop_executor_complete` は `GuiRgba8888RowTileRlePresentHostSpanOperationPresenterExecutorSessionTurnVirtualSchedulerLoopExecutorCompletePolicy`、`GuiRgba8888RowTileRlePresentHostSpanOperationPresenterExecutorSessionTurnVirtualSchedulerLoopActionExecuteHostAction`、caller supplied outcome だけを受け取る。policy は scheduler policy と timer policy だけを保持する。`remaining_count` と `timer_state` は pending owner を消費する前に保持され、成功時は `GuiRgba8888RowTileRlePresentHostSpanOperationPresenterExecutorSessionTurnVirtualSchedulerLoopExecutorCompleteCompleted` として次 state と original `remaining_count` を返す。失敗時は lower F5du / F5dv / F5ea error と original `remaining_count` を保持し、F5du / F5dv 由来の失敗では `category` と `timer_state` も保持する。F5ei は executor outcome を合成せず、yield-to-clock handling、complete handling、real scheduler loop、native / bare / headless backend、queue、fallback、silent no-op を提供しない。

`std/gui/tile_present_host_span_operation_presenter_executor_session_turn_virtual_scheduler_loop_yield_complete` は std layer row tile RLE present host span operation presenter executor session turn virtual scheduler loop yield complete boundary であり、F5ej checkpoint である。F5ej は F5eg `YieldToClock` payload と caller supplied `delta_ms` を受ける deterministic clock-delta authority であり、actual real scheduler loop、timer backend、executor backend、headless app-loop integration ではない。`loop_yield_complete_yield_advance` は `remaining_count` と `yield_delay_ms` を state owner consumption 前に読み、`delta_ms < 0` を `DeltaInvalid`、`yield_delay_ms < 0` を `YieldDelayInvalid` として `Option::Some GuiError::InvalidCommand` category を持つ owner-bearing error にする。`0 <= delta_ms < yield_delay_ms` の場合だけ remaining delay を計算し、`GuiRgba8888RowTileRlePresentHostSpanOperationPresenterExecutorSessionTurnVirtualSchedulerLoopYieldCompleteYieldAdvanceResult` の `YieldPending` として reduced `YieldToClock` payload を返す。十分に clock delta が経過した場合は `YieldReady` として state owner と original `remaining_count` を返す。`loop_yield_complete_complete_ack` は F5eg `Complete` payload の `remaining_count` を completed owner consumption 前に読み、terminal completed payload へ変換する。F5ej は timer advance、executor completion、scheduler decision、queue drain、platform API、DOM / Canvas / minifb、video memory、fallback、silent no-op を提供しない。

`platforms/gui/web/timer` は Web formal one-shot timer request backend boundary の F5dx checkpoint である。F5dx は F5dw が作る `repeating false` の `TimerRequest` を Web platform backend で受け、`nepl_gui_web.request_timer` の scalar status を typed `Result unit GuiError` へ写す。`window_id` と `timer_id` は positive integer、`interval_ms < 0` は invalid、`interval_ms == 0` は same window / timer id の clear request である。`repeating true` は `setInterval`、`repeating false` は `setTimeout` へ接続し、one-shot timer は clear-before-enqueue として `GuiEvent::Timer` を input queue へ enqueue する前に active timer entry を clear する。idempotent registration は interval と repeating mode の両方を比較する。F5dx は Web platform boundary だけを実装し、std / core / alloc へ DOM、Canvas、browser handle、stdout fallback、polling fallback、scheduler loop、native / bare / headless backend を入れない。

## Error contract

F1/F2 は既存の `GuiError` を返すが、font-specific error category を public enum として同時に定義する。

```text
GuiFontErrorKind:
    InvalidFontSize
    InvalidFaceIndex
    FaceIndexRequired
    MissingFontResource
    UnsupportedFontContainer
    MissingGlyph
    InvalidGlyphPaint
```

最小 slice では `GuiFontErrorKind` を diagnostic/display に使うための data value とし、関数の戻り値は既存 `Result T GuiError` に揃える。詳細 error payload を `GuiError` へ接続する phase までは、対応は次で固定する。

- invalid request shape: `GuiError::InvalidCommand`
- invalid geometry or metrics bounds: `GuiError::InvalidGeometry`
- unsupported container / writing mode / feature: `GuiError::Unsupported`
- missing resource or missing glyph: `GuiError::Unsupported`
- capacity exhaustion: `GuiError::ResourceExhausted`

この対応は error display ではない。表示文言は `std/gui/error_display` または後続の font error display layer に置く。

## Current implementation

`MockTextMeasurer` と `HostTextMeasurer` は、固定幅での試験や端末の文字格子に用いる。Web プレビューの文字列の寸法は [`alloc/gui/font/measure`](../../stdlib/alloc/gui/font/measure.nepl) で求める。

Formal font renderer は `core/gui/font` と `std/gui/font_resource` を通る。F1/F2 以降の font renderer 実装は `MockTextMeasurer`、`host_text_measurer`、`host_text_measurer_fixed` を fallback として import または呼び出してはならない。Fixed-cell 測定を使う場合は test utility または terminal backend として明示する。

F1 と F2 では書体や描画条件を表す型と書体データの取得方法を定めた。現在の [`alloc/gui/font/raster`](../../stdlib/alloc/gui/font/raster.nepl) は登録済みの書体を借用し、単純グリフの輪郭から画素を生成する。

## 非 goal

- Browser の `CanvasRenderingContext2D.fillText` を正式 renderer にすること。
- DOM / SVG text layout を標準 API に露出すること。
- OS font fallback を暗黙使用すること。
- Headless で fixed-cell fallback に暗黙切替すること。
- Missing glyph を別 glyph や tofu に暗黙置換すること。
## F5ek std layer row tile RLE present host span operation presenter executor session turn virtual scheduler real loop step boundary

F5ek は、F5eg `LoopAction` と caller supplied explicit input を照合し、F5ej / F5eh / F5ei の typed authority へ 1 段だけ進める std layer boundary である。GUI font rendering と 2D renderer は、この scheduler boundary の外側に backend queue や platform API を持ち込まない。

`GuiRgba8888RowTileRlePresentHostSpanOperationPresenterExecutorSessionTurnVirtualSchedulerRealLoopStepPolicy` は `scheduler_policy` と `timer_policy` だけを保持する。`LoopExecutorCompletePolicy` は保持しない。Execute branch は F5ei の `loop_executor_complete_with_policy_refs` を使い、timer branch と同じ timer policy authority を借用する。

`RealLoopStepInput` は `ClockDelta`、`ExecutorOutcome`、`CompleteAck` を明示する。`YieldToClock` と `AwaitTimerAdvance` は `ClockDelta`、`ExecuteHostAction` は caller supplied `ExecutorOutcome`、`Complete` は `CompleteAck` だけを受ける。入力種別不一致は action owner と input owner を保持する mismatch error で返し、fallback と silent no-op は行わない。
### Registered simple glyph stroke side-edge projection boundary

F5nxn は F5nxm の completed metric count と一件ずつの Copy offset geometry だけを authority とし、各 geometry から Left、Right の順で二件の directed side edge を生成する。Left は source-forward、Right は source-reverse とし、line と quadratic の座標・normal・provenance は F5ky の中立 Copy projectionを再利用する。quadratic offset control pointは生成しない。

storage は開始時に `metric_count * 2` のoverflowを検査してexact capacityで一度だけ確保する。1 budgetは1 edge pushだけを許し、lower projection成功後のgeometryはpush前にpending ownerへ保存する。push失敗はreturned storage、pending geometry、pre-push side phaseとcountを回収可能にする。completed ownerはside-edge authorityであり、closure、coverage、raster、platform表示の完成を意味しない。

### Registered simple glyph stroke edge closure projection boundary

F5nxo は completed F5nxn side-edge owner を唯一のdirect authorityとして消費し、registered stroke join closure record ownerを作る。byte-backed glyph lookup、scalar storage、F5nxm offset geometry drain、F5nxn side-edge drainを再実行しない。start成功時はF5nxnからside-edge Vecと検証済みcountsをcompact source authorityへ一度だけ移譲し、lower offset/metric/checkpoint ownerを解放する。開始時に`side_edge_count` exact capacityを一度だけ確保する。1 budgetは移譲済みside-edge storage順のjoin record 1件のpushだけを許し、completed時はjoin count、Left/Right count、Vec len/capがsource side-edge countと一致しなければならない。

successorは同一contour・同一sideから`edge_index` orderで選ぶ。Leftは現在よりstrictに大きい最小index、なければ最小indexへwrapする。Rightは現在よりstrictに小さい最大index、なければ最大indexへwrapする。座標一致から隣接性を推測しない。recordはfrom/to storage index、metric/edge/contour provenance、directed `from_end -> to_start`、source edge gap count、`DirectNeighbor` / `SkippedNoSegmentRange` / `ContourWrap` / 単一drawable edgeの`SelfTarget` evidenceを保持する。

join/cap/miter policyはcaller defaultから捏造しない。callerはpaint-bound strokeを消費する前に公開paint projection helperでtyped Copy closure style projectionを固定し、completed F5nxn ownerと同時にF5nxo startへ渡す。raw cap/join/miter constructorはmodule-privateとする。F5nxo ownerは受領したprojectionを保持し、後段からnested `GuiStroke` resourceへ再進入しない。closed contourではcap geometryを生成せず、requested cap policyと`ClosedContourNoCap` evidenceを保持する。F5nxoはjoin geometry、coverage、raster、packed mask、render command、native/Web表示を生成しない。

budget 0はownerを変更せず、completion判定はbudgetを消費しない。step resultは`Progress`と`CompletedValue`を排他的variantで表す。start failureはF5nxn completed owner、step/invariant/read/successor/record failureはF5nxo owner全体、push failureはreturned Vecとrejected recordを回収可能にする。completed/error/freeの全経路でnested ownerとjoin Vecは一度だけ解放する。

F5nxp は completed F5nxo compact owner を唯一のdirect authorityとして消費し、registered coverage scan が読める bevel / miter / round join geometry ownerを作る。F5kz/F5lc owner、paint、glyph lookup、F5nxm/F5nxn/F5nxo drainへ再進入しない。F5lcとregistered経路はowner非依存の共通数値projectionを使い、stroke widthは各side-edgeのoffset normal evidenceから取得してfrom/toのpositive/equal invariantを検査する。

bevelはclosure chordを保持する。line-only miterは両side edgeの交点を使い、parallelまたは`stroke_width * miter_limit`超過では`miter_clipped`付きbevelへ落とす。line-only roundは一致するdirected source centerと半径から二分chordを作る。quadraticを含むmiter/roundは`quadratic_bevel`付きbevelとし、line geometryを捏造しない。非finite座標、width/side/center/radius/policy不整合はtyped errorとしてfail closedにする。

F5nxp ownerは移譲済みside-edge/join storage、exact-capacity geometry Vec、cursor、bevel/miter/round countを所有する。budget 0は不変、1 budgetは1 source joinのread/project/pushだけ、terminal probeはbudget非消費、push成功後だけcursor/countをcommitする。start/step/push failureは元owner、returned Vec、rejected geometryを回収可能にする。coverage、packed mask、raster、runtime bridge、native/Web表示は後続phaseである。

F5nxqはcompleted F5nxp owner全体を唯一のdirect authorityとして消費し、registered stroke coverage scan用cell writer ownerを作る。shared coverage configから検証済みshapeを導出し、F5nxp source invariant、geometry Vec exact len/cap、join countとbevel/miter/round count合計をallocation前に再検査する。cell Vecはshape cell countのexact capacityで一度だけ確保する。

F5nxrはF5nxq writer ownerを唯一のdirect authorityとして消費するregistered stroke coverage scan converterである。nested registered side-edge projectionとjoin geometryを直接borrowし、legacy stroke scan ownerを再構築しない。Line、bounded Quadratic、Bevel、Miter、Roundのcrossing parityから1 cellずつcoverageを計算し、F5nxq pushだけをmutation境界とする。一cellのworkは`sample_scale^2 * (edge_count * quadratic_segment_count + join_count * 2 + 1) <= 1,048,576`、edge/join countは各4096以下とし、超過はowner-bearing errorにする。scan ownerはwriter、config、Copy cursorを保持し、pollはterminalを先に判定してbudget 0を不変で返し、budget 1で1 micro-stepだけを進める。budget 1超はowner-bearing errorとし、旧recursive drainは持たない。整数sample座標はf32で厳密表現できる±2^24内、幾何と中間値はfiniteかつ同範囲だけを受理する。exact completionはraw coverage cell ownerを返し、packed mask以降は後続phaseに残す。

F5nxq pushはwriter count、Vec len/cap、full、`0 <= coverage <= coverage_max`を検査し、成功後だけ1 cellをcommitする。storage failureではreturned Vecとpre-push countを持つwriter ownerを回収する。completionはexact fullだけをcompleted ownerへ進め、不足時はwriter ownerを返す。coverage scan computation、quadratic flattening、packed mask、paint composition、raster、runtime bridge、native/Web表示は後続phaseである。

### Registered simple glyph stroke packed mask owner boundary

F5nxsはF5nxrが返すcompleted `GuiFontRegisteredFaceSimpleGlyphIndexedStrokeCoverageCellOwner`全体を唯一のdirect authorityとして消費し、raw coverageをnormalized alpha cellへ変換する。legacy F5lf/F5bf owner、F5nxp join geometry owner、または別のauthority shellへ詰め替えない。pack ownerとcompleted packed ownerはraw coverage owner全体をnestedに保持し、shapeとcell countはnested ownerへforwardする。このsliceではauthority再構築を避けるためraw cell storageをcompletion時に早期解放せず、packed owner freeまで保持する。

configはvalue-onlyのpositive `alpha_max`である。startはshape、raw count/len/cap、`coverage_max * alpha_max`、alpha Vecのexact capacityをallocation/readより前に検査する。各stepは`0 <= coverage <= coverage_max`を要求し、`floor((coverage * alpha_max) / coverage_max)`で1 cellだけnormalizeする。push成功後だけindexをcommitし、failureはraw owner、config、returned Vec、pre-push progressを回収可能にする。

pollはterminalをbudgetより先に判定する。budget 0は不変、budget 1は最大1 cell、budget 1超はowner-bearing errorで拒否し、再帰drainを持たない。F5nxsはpaint composition、mask resource、render command、pixel target、runtime bridge、native/Web/headless表示、fallback、shadow、compositorへ進まない。

### Registered stroke packed alpha-mask resource reservation boundary

F5nxtはcompleted F5nxs packed mask owner全体を唯一のstorage/geometry authorityとして、positive `AlphaMaskId`、caller supplied origin/paint、SourceOver blendと同じowner-bearing reservationへ束ねる。rectはcaller入力にせず、originとF5nxs shapeから導出する。legacy fill/shadow reservation ownerを再構築しない。

この境界はmask idがnonzeroでownerと結び付いていることだけを証明する。一意性、resource table登録、host upload、renderability、prepared command、pixel write、platform表示は後続phaseの責務である。

### Registered stroke packed alpha-mask metadata-only resource table boundary

F5nxuはF5nxt reservation ownerを消費し、registered stroke packed mask idと描画metadataをprivate metadata-only tableへ登録する。tableの`Vec`が保持するのはCopy recordだけであり、F5nxs packed storage authorityを含むreservation ownerはseparate registered resource ownerに保持する。登録結果はupdated table ownerとregistered resource ownerを同時に所有するpairとして返し、片側だけを取り出す専用consuming accessorは公開しない。

recordはmask id、rect、paint、width、height、cell count、alpha maxを保持する。lookupはCopy recordだけを返し、storage borrow、host upload、renderability、backend availabilityを証明しない。registrationはpositive id、F5nxs invariant、shapeと一致するrect width/height、既存id重複をpush前に検査する。SourceOverはF5nxt reservation型の構築済みevidenceであり、blendを保持しないF5nxuが再検証したとは主張しない。duplicateはtableを変更せず拒否し、push failureはreturned table storageとoriginal reservation ownerをpairで回収可能にする。success/errorとも片側だけを取り出すconsuming accessorを公開しない。

F5nxuはprepared `RenderCommand::AlphaMaskRect`、command stream emission、resource upload、software pixel drain、DrawTarget/RenderTarget、platform/backend API、fallback、shadow、compositorへ進まない。一意性はこのprivate table内のrecord idについてだけ証明する。

### Registered stroke packed alpha-mask sealed prepared command boundary

F5nxvはF5nxuのregistered resource ownerを唯一のlifetime/metadata authorityとして消費し、stored recordとnested reservationから再導出したexpected recordを照合した後だけ`render_command_alpha_mask_rect`を呼ぶ。作られた`RenderCommand`とregistered resource ownerはClone/Copyでないsealed prepared ownerに同時に閉じ込める。

prepareはpositive mask id、nested F5nxs shape/storage invariant、rectとshapeのwidth/height、mask id、rect、paint、width、height、cell count、alpha maxのstored/expected equalityをcommand構築前に検査する。SourceOverはF5nxt reservation型が保持する先行evidenceであり、F5nxvがblend値を再検査したとは主張しない。error pathはcommandを作らずregistered resource ownerを回収可能にする。

prepared ownerはraw `RenderCommand`、borrow、raw commandを渡すarbitrary callback、ownerとcommandを分離するconsuming accessorを公開しない。F5nxvはcommand stream emission、table lookup/register/push、host upload、renderability、software pixel drain、DrawTarget/RenderTarget、platform/backend API、fallback、shadow、compositorへ進まない。後続F5nxwがprepared owner全体を消費し、resource lifetimeとcommand lifetimeを分断しないdrain/transport境界を作る。

### Registered stroke packed alpha-mask software drain-start boundary

F5nxwはF5nxv sealed prepared owner全体とgeneric RGBA8888 software surface ownerを同時に消費し、prepared resource/command、surface、cell indexを分離不能に保持するsoftware drain ownerを開始する。このphaseはtransportではなく、completed drainでもない。

startはF5nxv stored/expected metadataとnested F5nxs shape/storage、internal commandがmetadataと一致する`AlphaMaskRect`であること、surface width/height/stride/byte length/storage、checked rect right/bottomとsurface containment、rectに対するexact alpha cell countの順で検査する。すべて成功した場合だけcell index 0のownerを返す。SourceOverはF5nxt由来の先行evidenceであり、F5nxwでblend値を再構築しない。

failureはoriginal prepared ownerとsurface ownerをpairのまま保持する。片側だけを取り出すconsuming recoveryは公開せず、pair continuationまたはpair freeだけを許可する。raw command、alpha storage、registered resource、surface ownerを外へ出さず、全終了経路でnested resourceとsurfaceを一度だけ閉じる。

F5nxwはpixel read/write、SourceOver合成、cell index進行、dirty region更新、tile/bitmap transport、command stream emission、host upload/present、platform/backend API、fallback、shadow、compositor drainへ進まない。F5nxxがbounded SourceOver software drain step、F5nxyがcompleted dirty-region owner boundaryである。

### Registered stroke packed alpha-mask bounded SourceOver software drain step

F5nxxはF5nxw drain owner全体を消費する。cursor invariantとterminal判定はbudget検査より先に行い、budget 0はresource/surfaceの再検証やpixel readを行わずownerを不変で返し、budget 1は最大1 cellだけを処理し、それ以外はtyped owner-bearing errorにする。成功結果は唯一のdrain ownerとCopy status `Completed` / `StepBudgetExhausted`を保持する。

current cell indexと検証済みrectからchecked arithmeticでtarget pixelを導出し、packed alphaとsurfaceのexisting RGBA8888 pixelを読み、F5nxt由来のpaintをSourceOver合成して書く。cell indexはwrite成功後だけ進む。failureはprepared resource、surface、進行前indexを同じownerに保持する。

F5nxxはdirty-region owner、tile/bitmap transport、command emission、host upload/present、platform/backend API、fallback、shadow、compositor drainへ進まない。completed authorityからdirty-region ownerを作るはF5nxyだけである。

### Registered stroke packed alpha-mask dirty-region completion boundary

F5nxyはF5nxx poll result全体を消費し、Copy statusが`Completed`の場合だけchecked dirty completion ownerを作る。`StepBudgetExhausted`はsole drain ownerを保持したtyped rejectionにする。cached index/countとnested registered resource record/rectを再検証し、exact record rectから`dirty_region_rect_checked`でDirtyRegionを作る。

successはprepared resource、software surface、DirtyRegionを一つのaffine completed ownerに保持する。failureはdrain authority全体を保持し、Full/Empty fallback、unchecked rect、silent no-opを使わない。dirtyのCopy accessorとwhole-owner free以外にprepared/surfaceのsplit consuming accessorを公開しない。

F5nxyはgeneric render2d surface+dirty owner、DirtyRegionSet aggregation、tile/bitmap transport、command emission、host upload/present、platform/backend API、fallback、shadow、compositor drainへ進まない。

### Registered stroke dirty-owner bridge boundary

F5nxzはF5nxy completed ownerのchecked DirtyRegionを読み、`dirty_regions_empty`に`dirty_regions_push_region_checked`する。aggregationはprepared/surfaceのmoveより前に完了し、failureはGuiErrorとoriginal completed ownerを保持する。

successのみprivate terminal finish helperでprepared lifetimeを閉じ、surfaceとchecked DirtyRegionSetを`GuiRgba8888SoftwareSurfaceDirtyOwner`にする。private helperをpublic split accessorとして公開しない。F5nxzはcompositor frame、bitmap/row/tile/RLE、transport、host/platform、fallbackへ進まない。

### Registered stroke compositor frame-entry bridge boundary

F5nyaはF5nxy completed ownerと既存F5lz configを受け、F5nxz `completed_owner_into_dirty_owner`、F5lz `gui_rgba8888_compositor_frame_entry_prepare`を各1回、この順で呼ぶ。wrapperでdirty set、bitmap frame、row batch plan、cursor startを再構築しない。

failureは`DirtyOwnerBridgeFailed`または`FrameEntryPrepareFailed`としてlower owner-bearing error全体を保持する。前者はoriginal completed owner、後者はgeneric dirty ownerを保持し、error格納時には共通ownerへflattenしない。diagnosticを読んだ後のconsuming recoveryだけがstage-tagged `Completed` / `DirtyOwner` unionを返す。configは既存F5lz型をそのまま使い、ownerless事前validationを行わない。

successだけが既存compositor frame-entry ownerを返す。F5nyaはbatch drain/range、row byte、tile/RLE、present、transport、host/platform/backend、fallbackへ進まない。

### Registered stroke bounded compositor batch-drain bridge boundary

F5nybはregistered completed owner、既存F5lz config、batch budgetを受け、F5nya entry bridge、既存F5ma bounded batch drainを各1回、この順で呼ぶ。successは既存F5ma terminalをそのまま返し、status、emitted count、metadata、entry continuationを再定義しない。

entry bridge failureとbatch drain failureはlower owner-bearing error全体を段階別variantに保持する。diagnostic読取後のconsuming recoveryだけがF5nya recoveryまたはF5maから再構成したentry ownerを返す。budget 0 terminalはentryへ戻して再試行できる。

F5nybはF5mb以降のrange/row byte/tile/RLE、scheduler loop、present、transport、host/platform/backend、fallbackへ進まない。

### F5nyc registered stroke direct compositor batch-range bridge

F5nycはregistered completed ownerと既存F5lz configを受け、F5nya frame-entry bridge、既存F5mb `gui_rgba8888_compositor_batch_range_prepare`を各1回、この順で呼ぶ。成功時は既存range ownerを返し、最初のrangeはbatch index 0とframe/row metadataを保持する。

frame-entry failureとbatch-range prepare failureはlower owner-bearing errorを段階別variantに保持し、consuming recoveryはcompleted/dirty/entry authorityを返す。F5ma/F5nybを先に通すとcursor進行によりdescriptorを失うため、このpayload経路では経由してはならない。F5nycはF5mc row byte storage、tile/RLE、present、transport、host/platform/backend、fallbackへ進まない。

### F5nyd registered stroke direct compositor byte-storage bridge

F5nydはregistered completed ownerと既存F5lz configを受け、public F5nyc batch-range bridge、既存F5mc `gui_rgba8888_compositor_byte_storage_prepare`を各1回、この順で呼ぶ。successは既存byte-storage ownerをそのまま返し、batch 0由来のrow bytesとframe/row metadataを保持する。

batch-range bridge failureとbyte-storage prepare failureはlower owner-bearing error全体を段階別variantに保持する。consuming recoveryはcompleted/dirty/entryまたはrange authorityを返す。F5nya/F5mbを再実装せず、F5ma/F5nybを経由せず、raw storageやlower row-byte APIを公開しない。F5nydはF5md tile plan、tile/RLE、present、transport、host/platform/backend、fallbackへ進まない。

### F5nye registered stroke direct compositor tile-plan bridge

F5nyeはregistered completed owner、既存F5lz config、caller supplied row-tile configを受け、public F5nyd byte-storage bridge、既存F5md `gui_rgba8888_compositor_tile_plan_prepare`を各1回、この順で呼ぶ。successは既存tile-plan ownerをそのまま返し、batch 0のframe/row metadataとstorage-relative descriptor authorityを保持する。

byte-storage bridge failureとtile-plan prepare failureはlower owner-bearing error全体を段階別variantに保持する。consuming recoveryはcompleted/dirty/entry/rangeまたはstorage authorityを返す。F5nyd以前を再実装せず、lower tile-plan API、byte payload/raw storageを公開しない。F5nyeはF5me tile payload、RLE、present、transport、host/platform/backend、fallbackへ進まない。

### F5nyf registered stroke direct compositor tile-payload bridge

F5nyfはregistered completed owner、既存F5lz config、row-tile config、caller tile indexを受け、public F5nye tile-plan bridge、既存F5me `gui_rgba8888_compositor_tile_payload_prepare`を各1回、この順で呼ぶ。successは既存tile-payload ownerをそのまま返し、frame-absolute row metadata、payload-relative offset、checked tile byte viewを保持する。

tile-plan bridge failureとtile-payload prepare failureはlower owner-bearing error全体を段階別variantに保持する。consuming recoveryはcompleted/dirty/entry/range/storageまたはplan authorityを返す。F5nye以前を再実装せず、lower row-tile/raw storage APIを公開しない。F5nyfはF5mf RLE count、encode、present、transport、host/platform/backend、fallbackへ進まない。

### F5nyg registered stroke direct compositor RLE count-start bridge

F5nygは専用extension `stdlib/alloc/gui/font/registered_face/simple_glyph/indexed/stroke_compositor_tile_rle_count_start.nepl` に置き、巨大なstroke moduleへF5mf namespaceを流入させない。registered completed owner、既存entry/tile config、tile indexを受け、public F5nyf tile-payload bridge、既存F5mf `gui_rgba8888_compositor_tile_rle_count_start`を各1回、この順で呼ぶ。successは既存RLE count ownerをそのまま返し、frame/row metadata、initial run count 0、next pixel index 0、Ready cursor authorityを保持する。

tile-payload bridge failureとRLE count-start failureはlower owner-bearing error全体を段階別variantに保持する。consuming recoveryはcompleted/dirty/entry/range/storage/planまたはpayload authorityを返す。有効payloadから自然到達不能なF5mf failureを偽造せず、lower cursor/count startを再実装しない。F5nygはF5mg count step、completed count、encode、present、transport、host/platform/backend、fallbackへ進まない。

### F5nyh registered stroke direct compositor bounded RLE count-step bridge

F5nyhは専用extension `stroke_compositor_tile_rle_count_step.nepl` に置き、public F5nyg count-startを1回、そのsuccess ownerだけを既存F5mg bounded count-stepへ1回渡す。outer `Result`のErrはF5nyg start error、outer Ok内のinner `Result`はF5mg step errorまたは既存stepを加工せず保持する。start failure時はF5mgを呼ばず、step failureはfake count ownerを作らず既存F5mg errorのpayload authorityを保持する。completed count、encode、presentへは進まず、F5mh completed evidenceは後続phaseに残す。

### F5nyi registered stroke compositor RLE completed-count bridge

F5nyiは専用extension `stroke_compositor_tile_rle_count_completed.nepl` に置き、public F5nyhを1回呼び、そのstep success ownerだけをfinishして既存F5mh completed prepareへ1回渡す。triple nested `Result`はF5nyg start error、F5mg step error、F5mh completed errorをそれぞれ加工せず保持する。zero budgetのPendingはF5mhの`CountNotCompleted`と元count ownerを返し、十分なbudgetだけがmetadata付きcompleted count evidenceを返す。F5nyiはF5mi encode seed、writer、packet、presentへ進まない。

### F5nyj registered stroke compositor RLE encode-seed bridge

F5nyjは専用extension `stroke_compositor_tile_rle_encode_seed.nepl` に置き、public F5nyiを1回呼び、そのcompleted success ownerだけを既存F5mi encode-seed prepareへ1回渡す。quadruple nested `Result`はstart、step、completed、seed errorを加工せず保持する。有効completed evidenceから自然到達不能なseed errorを偽造せず、successはmetadataとexact run countを保つ。F5nyjはF5mj cursor restart、writer、storage、packet、presentへ進まない。

### F5nyk registered stroke compositor RLE encode-cursor bridge

F5nykは専用extension `stroke_compositor_tile_rle_encode_cursor.nepl` に置き、public F5nyjを1回呼び、そのseed success ownerだけを既存F5mj encode-cursor startへ1回渡す。五層nested `Result`はstart、step、completed、seed、cursor errorを加工せず保持する。有効seedから自然到達不能なcursor errorを偽造せず、successはmetadata、run count、ready cursor範囲を保つ。F5nykはF5mk writer plan、storage、packet、presentへ進まない。

### F5nyl registered stroke compositor RLE writer-plan bridge

F5nyl は public F5nyk を 1 回だけ呼び、ready cursor success だけを既存 F5mk `gui_rgba8888_compositor_tile_rle_writer_plan_prepare` へ 1 回渡す。start、step、completed、seed、cursor、writer-plan の六層 owner-bearing error を nested `Result` の同じ段に保持し、checked total run count から exact encoded byte capacity を得る。有効F5nyk successのrun countからwriter-plan errorは自然到達不能なので偽造せず、error/recovery検証は既存F5mk回帰へ委譲する。F5ml storage、write、encoded seal、packet、native/GUI present には進まない。

### F5nym registered stroke compositor RLE storage bridge

F5nymはpublic F5nylを1回だけ呼び、writer-plan successだけを既存F5ml `gui_rgba8888_compositor_tile_rle_storage_prepare`へ1回渡す。start、step、completed、seed、cursor、writer-plan、storageの七層owner-bearing errorをnested `Result`で保持する。production-derived planはrun count 1、exact capacity 12 bytesで、successはmetadataとcursor 0/16を保ったallocated storage ownerとなる。有効なsmall capacityからallocation failureは自然到達不能なのでfixtureで偽造せず、error/recovery検証は既存F5ml回帰へ委譲する。F5mm write cursor、encoded seal、packet、native/GUI presentには進まない。

### F5nyn registered stroke compositor RLE write-cursor bridge

F5nynはpublic F5nymを1回だけ呼び、storage successだけを既存F5mm `gui_rgba8888_compositor_tile_rle_write_cursor_start`へ1回渡す。start、step、completed、seed、cursor、writer-plan、storage、write-cursorの八層owner-bearing errorをnested `Result`で保持する。production-derived storageはrun count 1、capacity 12 bytes、cursor 0/16を保ち、write cursor start直後のwritten run / byte countは0である。有効なF5ml storageからstart failureは自然到達不能なのでfixtureで偽造せず、error/recovery検証は既存F5mm回帰へ委譲する。F5mn write step、encoded seal、packet、native/GUI presentには進まない。

### F5nyo registered stroke compositor first RLE write-step bridge

F5nyoはpublic F5nynを1回だけ呼び、write-cursor successだけを既存F5mn `gui_rgba8888_compositor_tile_rle_write_step_one`へ1回渡す。startからwrite-stepまでの九層owner-bearing errorをnested `Result`で保持する。production-derived 1-run fixtureのfirst stepは`WroteRun`となり、written run / byte count 1/12、cursor 16/16、metadataを保持する。F5mn error/recoveryは既存回帰へ委譲する。completion probe、encoded seal、packet、native/GUI presentには進まない。

### F5nyp registered stroke compositor RLE write completion bridge

F5nypはpublic F5nyoを1回だけ呼び、first write-step successからnext writer authorityを回収して既存F5mn `gui_rgba8888_compositor_tile_rle_write_step_one`へ1回だけ再度渡す。既存九層とsecond write-stepの十層目をlossless nested `Result`として保持する。production-derived 1-run fixtureではsecond stepが`Completed`となり、metadata、total run count 1、encoded byte count 12、written run/byte 1/12、cursor 16/16を保持する。F5mo encoded seal、packet、native/GUI presentには進まない。

### F5nyq registered stroke compositor RLE encoded seal bridge

F5nyqはpublic F5nypを1回だけ呼び、terminal write-step successからwrite cursor authorityを回収して既存F5mo `gui_rgba8888_compositor_tile_rle_encoded_seal`へ1回だけ渡す。startからterminal write completionまでの十層とencoded sealの第十一層をlossless nested `Result`として保持する。production-derived 1-run fixtureはsealed metadata、total run count 1、encoded byte count 12、cursor 16/16、owner freeをevidence 31で検証する。F5mp packet、native/GUI present、transportには進まない。

### F5nyr registered stroke compositor RLE packet bridge

F5nyrはpublic F5nyqを1回だけ呼び、sealed encoded successだけを既存F5mp `gui_rgba8888_compositor_tile_rle_packet_prepare`へ1回だけ渡す。既存十一層とpacket prepareの第十二層をlossless nested `Result`として保持し、packet validation、descriptor construction、prepare error recoveryを再実装しない。production-derived fixtureはmetadataとpacket descriptorのframe/batch/tile、plan/tile range、shape/tiling、pixel/run/encoded-byte counts、owner freeをevidence 255で検証する。自然到達不能なpacket prepare errorは既存F5mp回帰へ委譲し、F5mq present-frame、packet record、native/GUI transportには進まない。

### F5nys registered stroke compositor RLE present-frame bridge

F5nysはpublic F5nyrを1回だけ呼び、packet successとcaller supplied typed `SurfaceId`だけを既存F5mq `gui_rgba8888_compositor_tile_rle_present_frame_prepare`へ1回だけ渡す。既存十二層とpresent-frame prepareの第十三層をlossless nested `Result`として保持する。SurfaceIdやFrameIdをregistered側で再構築せず、frame照合、lower present owner construction、packet recoveryをF5mqへ委譲する。production-derived fixtureはmetadata、surface 7、frame 263、expected run count 1、pixel count 16、owner freeをevidence 31で検証する。自然到達不能なprepare errorは既存F5mq回帰へ委譲し、F5mr run cursor、packet record、host executionには進まない。

### F5nyt registered stroke compositor RLE present run-cursor bridge

F5nytはpublic F5nysを1回だけ呼び、present-frame successだけを既存F5mr `gui_rgba8888_compositor_tile_rle_present_run_cursor_start`へ1回だけ渡す。既存十三層とrun-cursor startの第十四層をlossless nested `Result`として保持する。metadata-before-owner-move、lower F5co start、F5mq rewrapを含むstart failure recoveryをF5mrへ委譲する。production-derived fixtureはmetadata、initial record index 0、total run count 1、owner freeをevidence 7で検証する。自然到達不能なstart errorは既存F5mr回帰へ委譲し、F5ms run step、command cursor、packet record、host executionには進まない。

### F5nyu registered stroke compositor RLE first run-step bridge

F5nyuはpublic F5nytを1回だけ呼び、run-cursor successだけを既存F5ms `gui_rgba8888_compositor_tile_rle_present_run_step_one`へ1回だけ渡す。既存十四層とrun-stepの第十五層をlossless nested `Result`として保持する。metadata-before-owner-move、lower F5co step、result/next-owner recoveryをF5msへ委譲する。production-derived fixtureはfirst result `RunReady`、metadata 263/16/3/1、next record index 1、total run count 1、step freeをevidence 7で検証する。自然到達不能なstep errorは既存F5ms回帰へ委譲し、second step、command cursor、packet record、host executionには進まない。

### F5nyv registered stroke compositor RLE completed-step bridge

F5nyvはpublic F5nyuを1回だけ呼び、first-step successを`gui_rgba8888_compositor_tile_rle_present_run_step_finish_owner`で1回だけnext ownerへ戻してから、既存F5ms `gui_rgba8888_compositor_tile_rle_present_run_step_one`へ1回だけ渡す。既存十五層とsecond run-stepの第十六層をlossless nested `Result`として保持する。production-derived one-run fixtureはexplicit `Completed`、metadata 263/16/3/1、next record index 1、total run count 1、step freeをevidence 7で検証する。third stepは実行しない。次のF5nywはcompleted stepを既存`gui_rgba8888_compositor_tile_rle_present_run_step_finish_present_frame`へexactly once渡し、present-frame rewrap errorを第十七層に保持して停止する。続くF5nyxはF5mt command cursorを開始し、packet recordとhost executionはさらに後続phaseとする。

### F5nyw registered stroke compositor RLE present-frame recovery bridge

F5nywはpublic F5nyvを1回だけ呼び、completed-step successだけを既存F5ms `gui_rgba8888_compositor_tile_rle_present_run_step_finish_present_frame`へ1回だけ渡す。既存十六層とpresent-frame rewrapの第十七層をlossless nested `Result`として保持し、F5mr/F5mqのmetadata-before-owner-moveとrewrap recoveryを再実装しない。production-derived fixtureはmetadata 263/16/3/1、surface 7、frame 263、expected run count 1、pixel count 16、owner freeをevidence 31で検証する。third step、direct rewrap、F5mt command cursor、packet record、host executionへは進まない。続くF5nyxがrecovered present ownerをF5mtへexactly once渡す。

### F5nyx registered stroke compositor RLE command-cursor start bridge

F5nyxはpublic F5nywを1回だけ呼び、recovered present-frame successだけを既存F5mt `gui_rgba8888_compositor_tile_rle_present_command_cursor_start`へ1回だけ渡す。既存十七層とcommand-cursor startの第十八層をlossless nested `Result`として保持し、F5mtが所有するdescriptor-before-start、F5mr restart、start-error recoveryを再実装しない。successは`BeginPending` command-cursor ownerまでであり、production graphはfixture-freeでF5mt step、`BeginFrame`、Run、EndFrame、packet record、host executionより前で停止する。次のF5nyyが既存F5mt stepを1回だけ呼び、最初の`BeginFrame` commandを保持する。

### F5nyy registered stroke compositor RLE BeginFrame step bridge

F5nyyはpublic F5nyxを1回だけ呼び、`BeginPending` command-cursor successだけを既存F5mt `gui_rgba8888_compositor_tile_rle_present_command_cursor_step`へ1回だけ渡す。既存十八層とcommand-cursor first-stepの第十九層をlossless nested `Result`として保持し、F5mtが所有するphase遷移、descriptor projection、command constructionを再実装しない。production-derived fixtureは最初のresultがcanonical descriptorと同じmetadata 263/16/3/1、surface 7、frame 263、expected run count 1、pixel count 16を持つ`BeginFrame`であり、next ownerが`RunPending`であることとowner freeをevidence 127で検証する。production graphはfixture-freeで、次のF5nyzによる`Run` step、EndFrame、F5mu record、host executionより前で停止する。

### F5nyz registered stroke compositor RLE Run step bridge

F5nyzはpublic F5nyyを1回だけ呼び、BeginFrame step successからcontinuation ownerを既存F5mt finish-ownerで1回だけ回収し、そのownerを既存F5mt stepへ1回だけ渡す。既存十九層とsecond command stepの第二十層をlossless nested `Result`として保持し、productionはfirst-step resultやsecond-step `Run` commandを解釈しない。production-derived fixtureはcanonical descriptorのmetadata 263/16/3/1、surface 7、frame 263、expected run count 1、pixel count 16、typed runのoffset 0/count 16/color 11/22/33/44をevidence 511、next `RunPending` phaseをevidence 512として検証し、owner free後の合計を1023とする。production graphはfixture-freeで、次のF5nzaによる`EndFrame` step、F5mu record、host executionより前で停止する。

### F5nza registered stroke compositor RLE EndFrame step bridge

F5nzaはpublic F5nyzを1回だけ呼び、Run step successからcontinuation ownerを既存F5mt finish-ownerで1回だけ回収し、そのownerを既存F5mt stepへ1回だけ渡す。既存二十層とthird command stepの第二十一層をlossless nested `Result`として保持し、productionはRun result、EndFrame result、descriptor、phaseを解釈しない。production-derived fixtureはEndFrame payloadとcanonical descriptor双方のmetadata 263/16/3/1、surface 7、frame 263、expected run count 1、pixel count 16をevidence 63、next `Completed` phaseを64として検証し、owner free後の合計を127とする。production graphはfixture-freeで、次のF5nzbによるterminal `Completed` step、F5mu record、host executionより前で停止する。

### F5nzb registered stroke compositor RLE terminal Completed bridge

F5nzbはpublic F5nzaを1回だけ呼び、EndFrame step successからcontinuation ownerを既存F5mt finish-ownerで1回だけ回収し、そのownerを既存F5mt stepへ1回だけ渡す。既存二十一層とterminal command stepの第二十二層をlossless nested `Result`として保持し、productionはterminal result、descriptor、phaseを解釈しない。production-derived fixtureだけがresultを`Completed`へ絞り、canonical descriptorのmetadata 263/16/3/1、surface 7、frame 263、expected run count 1、pixel count 16をevidence 63、owner phase `Completed`を64として検証し、owner free後の合計を127とする。production graphはfixture-freeで、次のF5nzcによるF5mu record projection、host executionより前で停止する。

### F5nzc registered terminal F5mu projection owner

F5nzcはpublic F5nzbを1回だけ呼び、第二十二層terminal stepをborrowしたまま既存F5mu host-command projectionへ1回だけ渡す。projection resultは再構築せず、元のmove-only terminal stepとF5muのCopy resultを新しいownerに同居させて第二十三層authorityとする。productionはprojection result、step result、descriptor、phaseを解釈せず、host execution、virtual drain、schedulerへ進まない。production-derived fixtureだけがF5mu resultをterminal `Completed`へ絞り、ownerからstepを1回だけ回収してcanonical descriptorと`Completed` phaseを検証し、command-cursor ownerを閉じる。次のF5nzdはBeginFrame command stepをF5mu record projectionへ接続し、actual typed recordをvirtual drainより前で保持する。

### F5nzd registered BeginFrame F5mu record owner

F5nzdはpublic F5nyyを1回だけ呼び、第十九層BeginFrame stepをborrowしたまま既存F5mu host-command projectionへ1回だけ渡す。十九層Resultをlosslessに保持し、元のmove-only stepとCopy `Record(BeginFrame)` projectionを第二十authority ownerへ同居させる。productionはrecord、step result、descriptor、phaseを解釈または再構築せず、F5mv virtual drain、host execution、schedulerより前で停止する。fixtureだけがactual typed BeginFrame record、canonical descriptor、stepのBeginFrame、continuation `RunPending`、cleanupを検証する。次のF5nzeは文書化された依存順にF5mvへ接続する。

### F5nze registered BeginFrame F5mv virtual drain owner

F5nze production bridgeは単一のF5nzd ownerを受け、actual typed `Record(BeginFrame)`をempty F5mv target-free virtual drainへ1回だけ渡す。success ownerは元command stepを含むF5nzd ownerとF5mv next drain stateを同居させる。projection variant不一致またはF5mv failureはtyped error ownerとなり、error kind、optional F5mv error、元F5nzd ownerをlosslessに保持する。success/errorはいずれもconsuming recovery/freeを備え、Copy/Cloneにしない。runtime fixtureはpublic F5nzd pipelineの十九層failure authorityを同じ順序で閉じ、最深success ownerだけをproduction bridgeへ渡す。現行resource checkerが証明できない第二十層nested move-only Resultは公開しない。productionはF5mw schedule、host execution、transport、platform presenterへ進まず、fixtureだけがdrain後のtyped BeginFrame stateと元step recoveryを検証する。次のphaseはF5mw deterministic slice schedule接続である。

### F5nzf registered BeginFrame F5mw deterministic schedule owner

F5nzfはF5nzeで既にBeginFrameを消費したF5mv drainをF5mwへ再投入せず引き継ぐ。F5mwのBegin専用adoption APIはpolicyを検査し、drainが`InFrame`かつseen run/pixel count 0/0である場合だけ、同じdrainを持つcommand count 1、pixel count 0のschedule stateを作る。command budget 1では`Yield`、それ以外は`Continue`となる。genericなdrain/counter constructorは公開しない。F5nzf success/error ownerはF5nze owner全体を保持し、recovery/freeをF5nzeへ委譲する。F5mu record replay、F5mv再step、F5mx host continuation、dispatch、host execution、platform presenterへは進まない。

### F5nzg registered BeginFrame F5mx host continuation request owner

F5nzgはF5nzf ownerに保持されたactual F5mu projectionをborrow-copy accessorで読み、typed `Record(BeginFrame)`だけを既存F5mx request constructorへ一度渡す。success ownerはF5nzf authorityとF5mx requestを、failure ownerはprojection kindまたはF5mx `GuiError`とF5nzf authority全体を保持する。unsupported hostでもauthorityを失わない。adopt済みBeginFrameをF5mwへ再投入する既存F5myは使わず、record再構築、F5mv/F5mw再step、host execution、platform presentationへ進まない。

### F5nzh registered BeginFrame F5my scheduled dispatch owner

F5nzhは同じF5nzg authority内のsuccessful F5mw stepとF5mx requestを既存F5my adopterへ一度渡し、`RequestReady` dispatch stepと元F5nzg ownerを同居させる。adopterはschedule phase/stateをpost phase/dispatch stateへ写してrequestを保持するだけで、F5mv/F5mw/F5mxを再実行しない。新規failureやprevious-state rollbackを作らず、F5nc loop pending、F5mz action、host execution、platform presentationへ進まない。

### F5nzi registered BeginFrame F5nc one-shot loop owner

F5nziはF5nzhが保持するsuccessful F5my stepをinitial BeginFrame専用のF5nc trusted adopterへ一度渡し、WaitingBegin/0/0のrollback state、InFrame/1/0のnext state、Offscreen BeginFrame request、Yield post phaseを一つのnon-Copy pendingへ包む。元F5nzh command continuation authorityとpendingを同居させ、pending単独で分離せず、lower replay、F5nc completion、F5mz action、host execution、platform presentationへ進まない。

### F5nzj registered BeginFrame F5ne host execution driver owner

F5nzjはF5nzi ownerが持つF5nzh command continuationとF5nc pendingを同一transitionで各1回moveし、pendingを既存F5ne prepareへ一度渡す。F5neがF5mz actionを導出し、new ownerはcontinuationとdriver pendingを同居させる。driver pending単独で分離せず、completion、actual host execution、platform presentationへ進まない。

### F5nzk registered BeginFrame F5nh executor session request owner

F5nzkはF5nzj ownerのcommand continuationとF5ne driver pendingを同一transitionで各1回moveし、driver pendingを既存F5nh session start/requestへ各一度渡す。`Action`ではcontinuationとexecutor-session pendingを同居させ、expected actionはF5nh borrowed accessorだけで観測する。start直後に型上現れる`Completed`はsynthetic driverやoutcomeを作らず、continuationを保持するowner-bearing `UnexpectedCompleted`へ写す。session pending単独で分離せず、outcome生成、F5nh complete、F5ng/F5nf、actual host execution、platform presentationへ進まない。

### F5nzl registered BeginFrame F5nh outcome completion owner

F5nzlはF5nzk ownerのcommand continuationとF5nh session pendingを同一transitionで各1回moveし、caller-supplied support/outcomeだけを既存F5nh completeへ一度渡す。successはcontinuationとF5nh completion、failureはcontinuationとtyped category/lower errorを同居させる。productionはoutcomeを生成・変換せず、F5ng/F5nf/F5neを直接呼ばず、actual platform executionや次commandへの自動stepへ進まない。

### F5nzm registered BeginFrame Yield scheduler resume owner

F5nzmはF5nzl success completionをContinue/Yield/Completedのtyped ownerへ全域分類し、各phaseでregistered continuationとF5nc stateを同居させる。Yield ownerだけがscheduler-visible unresumed authorityとなり、別entryで既存F5nc `state_resume_slice`へ一度渡される。resume後ownerもcontinuationとreset済みstateを保持し、F5mw direct resume、次command step、actual scheduler/platform executionへ進まない。

### F5nzn registered resumed next command owner

F5nznはF5nzm resumed ownerを単一parts authorityへ移し、dispatch、host request、schedule、virtual drain、recordのformal take APIとF5mt finish-ownerだけでRunPending cursorを回収する。F5mt command cursor stepは一度だけ実行し、successはreset済F5nc stateとRun step、failureは同じstateとowner-bearing lower errorを同居させる。Run record、再schedule/dispatch、次々command、actual scheduler/platform executionへ進まない。

### F5nzo registered resumed Run record owner

F5nzoはF5nzn success ownerをformal partsへ一度だけ移し、既存F5mu projectionをRun stepのborrowで一度だけ読む。reset済F5nc state、move-only Run step、Copy record resultを同居させ、Run virtual drain、再schedule/dispatch、次command、host/platform executionへ進まない。後続はempty drainを作らずstate内の既存InFrame authorityを使う。

### F5nzp registered resumed Run schedule-only owner

F5nzpはF5nc schedule-only adapterを通じ、reset済loop state内の既存F5mw/F5mv authorityへRunRecordを一度だけ反映する。F5myのtrusted schedule-step adopterで更新stateを再包装し、successはcursor stepとupdated loop step、failureはcursor stepとrollback/lower diagnosticsを同居させる。host request、次command、platform executionへ進まない。

### F5nzq registered resumed EndFrame command owner

F5nzqはF5nzpのupdated InFrame stateとRun cursor stepを分解し、schedule phaseがContinueの場合だけ既存F5mt finish-ownerとstepを各一度呼ぶ。successはtyped EndFrame descriptor、continuation step、updated stateを同居させる。Yield/Completed、F5mt failure、unexpected resultはcursor/lower authorityをtyped recoveryへ保持する。F5mu EndFrame record、schedule、host request、host/platform executionへ進まない。

### F5nzr registered resumed EndFrame record owner

F5nzrはF5nzqをformal partsで一度だけ消費し、EndFrame stepを既存F5muへ一度だけborrow projectionする。updated state、step、Copy EndFrame recordを同居させ、schedule、host request、platform executionへ進まない。

### F5nzs registered resumed EndFrame schedule-only owner

F5nzsはF5nzrをformal partsで一度だけ消費し、EndFrame recordだけを既存F5nc dispatch-loop schedule-only入口へ一度だけ渡す。successはcursor stepとupdated loop state、Completed schedule phaseを同居させる。failureはouter kindとseparate lower-kind Option、step、rollback state、categoryを保持する。borrow APIはouter enumを返さずpredicateだけを公開し、typed kindはconsuming partsに限定する。actual fixtureはcommand budget failureでrollback counters、InFrame、ResourceExhausted、cursor cleanupを検証する。terminal command、host request、platform executionへ進まない。

### F5nzt registered resumed terminal command owner

F5nztはF5nzs schedule phaseをconsume前に検査し、Completedだけがformal partsを一度移送して既存F5mt finish-ownerとstepを各一度呼ぶ。successはupdated loop stateとopaque terminal stepを同居させる。非Completedは元stepとstateをPhaseExpectedへ回収し、F5mt failureはstateとlower owner-bearing errorを保持する。borrow診断はbool predicateと委譲したCopy lower diagnosticsだけを返し、public consuming recovery enumが両variantのowner authorityを返す。natural F5nzs fixtureからerrorへ到達できないためruntime errorを捏造せずsource-policyで回収graphを検査する。productionはterminal result、descriptor、cursor phase、F5mu、host request、platform executionを読まない。

### F5nzu registered resumed terminal F5mu borrowed projection boundary

F5nzuは呼び出し側がF5nzt successをformal partsで一度だけ消費した後、その同じopaque terminal stepを既存F5muへborrow projectionする。新しいownerやcleanupを作らず、step authorityは呼び出し側が既存F5mt cleanupまで保持する。F5nztがterminal invariantを確立済みなのでproductionでphase/resultを再gateせず、error authorityも人工生成しない。`Completed`はhost-command recordではなく、F5mv drain、schedule、host request、platform executionへ進まない。

### F5nzv registered resumed terminal no-request completion boundary

F5nzvはF5nzt formal partsを一度だけ消費し、retained updated loop stateを読む前後で新しいownerを作らず、同じterminal stepを既存F5mt cleanupへexactly once渡す。cleanup成功後だけ`GuiRgba8888CompositorTileRlePresentDispatchLoopCompletion::Completed state`を返す。cleanup failureはretained stateとlower `GuiRgba8888CompositorTileRleEncodedFinishErrorKind`をtyped errorへ保持する。normal `complete_request`、pending/request/outcome、F5mv/F5mx、executor、host/platform executionを生成しない。

### F5nzw registered BeginFrame host action failure recovery boundary

F5nzwはF5nzl completion errorを一度だけ消費し、registered dispatch continuationとlower recovery authorityを分断せず全域分類する。AttemptActionMismatchとSinkRejectedは回収driverからexpected actionを再導出したF5nh session pendingを持つ`RetryPending`へ、DriverCompletionFailedはF5ne errorが保持するloop stateを持つ`RecoveredState`へ写す。categoryとlower failure kindを保持し、各ownerは後続へauthorityを渡せるconsuming parts handoffを公開する。outcome生成、complete再実行、actual executor、scheduler、next command、platform presentationへ進まない。F5nzv terminal no-request completionとは独立であり、terminal pathからF5nzl errorを生成しない。

### F5nzx registered BeginFrame recovered-state scheduler decision boundary

F5nzxはF5nzw `RecoveredState`だけを一度消費し、caller-supplied `ResumeSlice | Abort` decisionで`ResumePending | AbortReady`へ分類する。decision段階ではstateを変更せず、ResumePending専用entryだけがF5nc slice resume helperをexactly once呼ぶ。registered continuation、category、DriverCompletionFailed詳細diagnostic、stateを全handoffで保持し、RetryPending、outcome、completion、host request、actual scheduler/executor、next command、platform workへ進まない。

### F5nzy registered BeginFrame finite retry policy boundary

F5nzyはF5nzw `RetryPending`を一度だけ消費し、`Exhausted | OneRemaining` budgetとcaller decisionをmove-only `RetryReady | AbortReady`へ分類する。retryはactual `SinkRejected(UnsupportedAction)`が保持するexpected actionをcandidate supportが既存validatorで受理する場合だけ許可し、RetryReadyは消費済み`Exhausted` budgetを必ず保持する。mismatch、budget exhausted、明示abort、unsupported candidateは元category、exact diagnostic、session pending、registered continuationを保持したtyped abortとなる。F5nzyはactual executor、outcome、completion、request、scheduler、state resume、platform workを実行しない。一般N回retryは偽造不能budget tokenをcompletion/recovery全体へ通す別設計を必要とする。

### F5nzz Web registered BeginFrame retry executor

F5nzzはplatform/Web composition boundaryとしてF5nzy RetryReadyを一度消費し、保持session pendingのexpected actionを既存Web executorへexactly once渡す。actual outcomeは保持dispatch ownerとpendingから再結合したregistered F5nzl session ownerへexactly once渡す。successは旧category/diagnostic/spent budgetとcompletion ownerを保持する。failureはF5nzw recovery後、RetryPendingをcarried Exhausted budgetでBudgetExhausted abortへ、RecoveredStateをF5nzx Abortへ閉じる。raw host importは既存Web executorだけに残し、budget再発行、state resume、scheduler loop、next command、fallbackは行わない。

### F5oaa Web registered retry success phase handoff

F5oaaはF5nzz successだけを一度消費し、旧category、exact diagnostic、spent budgetを保持したままregistered completion ownerを既存F5nzm phase classifierへexactly once渡す。F5nzmの既存Continue/Yield/Completed owner authorityは全域match直後に対応するconcrete Web provenance wrapperへ移し、lower phase owner自体を再構築しない。actual Web status 0はhost import境界でだけ注入し、BeginFrame successが未resume Yieldとslice counters 1/0を返すことを検証する。F5oaaはF5nzz実行、completion replay、resume、next command、scheduler loop、追加platform workを行わない。

### F5oab Web retry Yield scheduler handoff

F5oaa が保持する concrete Yield authority は、caller-supplied `ResumeSlice` または `Abort` の値決定へ一度だけ渡す。`ResumeSlice` だけが既存 F5nzm resume helper と F5nzn next-command helper を順に一度ずつ呼び、旧 category、exact failure diagnostic、spent retry budget と次 command owner または完全な lower error を同じ provenance wrapper に保持する。`Abort` は未resume Yieldをそのまま回収可能に保つ。この境界はqueue、timer、actual scheduler loop、Run host execution、二つ目のcommandを実行しない。

### F5oac Web resumed Run execution and completion rejoin

F5nc schedule-only authorityはpre-state、updated state、phase、exact recordを一つのmove-only stepに保持する。host-request adopterはそのstepを一度消費し、同じrecordからrequestを一度だけ作ってrollback付きpendingへ移す。失敗はschedule authorityと`GuiError`を同居保持し、request生成後に元authorityを参照し直さない。

Web adapterはF5oabのRun ownerをF5nzo record、F5nzp schedule、request adopter、F5ne/F5nh sessionの順に一度ずつ渡し、既存Web executorのactual Run outcomeをcompletionへ再結合する。actual fixtureは成功時のBegin 1 / Run 1 / End 0とContinue state 1/16、失敗時のUnsupportedとpre-Run rollback 0/0を検証する。CompletionFailedはcursorとowner-bearing F5nh lower errorをconsuming partsで返す。複数command loop、EndFrame実行、retry budget再発行、native executionは後続境界である。

### F5oad Web Run completion to EndFrame command

Web adapterはF5oac successを一度だけ分解し、F5nh completionがContinueの場合だけpost-Run stateと保持中Run cursorをmodule-private遷移へ渡す。遷移はF5nzqと同じcursor finish/next-step契約をWeb module内で閉じて実行し、既存EndFrame ownerを返す。Yield/Completedはprovenance、spent budget、state、cursorを保持するtyped errorであり、消費済schedule authorityを再構築しない。EndFrame record、schedule、request、Web import execution、terminal completionは後続である。

### F5oae Web EndFrame schedule/request execution

F5oad ownerをformal partsで一度だけ消費し、exact lowerをF5nzr record、F5nzs schedule、EndFrame same-record host request、F5nh session、既存Web executorへ順に渡す。successはprovenance、spent budget、EndFrame cursor、actual completionを同居保持する。schedule/request/execution failureはowner-bearing lowerを保持し、authority再構築、spent budget再発行、terminal cursor advanceを行わない。terminal completionはF5oafの責務である。

### F5oaf Web terminal completion

F5oae successを一度だけ分解し、actual completionがCompletedの場合だけ同居するexact EndFrame stepをF5nzt共通transitionへ渡す。得たterminal ownerをF5nzvへ渡してterminal Completedへ閉じる。Continue/Yield、terminal transition failure、cleanup failureはprovenanceとspent budgetを保持するtyped errorであり、schedule、request、session、budgetを再構築しない。

### F5oag Web resumed frame loop

`font_registered_resumed_web_loop` はF5oaa concrete Yield ownerだけを入力とし、ResumeSlice、Run、EndFrame、terminal completionを順に各一度実行する。errorは各段のlower ownerをそのまま保持し、Run executorを含む全段にconsuming cleanupを要求する。固定Begin/Run/End frameの検証境界であり、任意長command列、queue/timer、failure resumeは提供しない。

### F5oah Web unified frame entry

`font_registered_unified_web_frame` はRetryReadyをactual Begin retryへ渡し、Continue/Completed/Yieldを全域分類する。Continue/Completedは正常ownerを返し、Yieldだけが固定resumed frameを実行する。retry failureを再retryせず、後続supportをBegin retry authorityへ混入させない。

### F5oai Web Run success phase classifier

F5oac successはContinue/Yield/Completedのいずれも正常なtyped phaseである。各ownerは旧failure provenance、spent budget、exact Run cursor step、actual session completionを保持し、stateはcompletionから導出する。分類時にEndFrame期待errorへ変換せず、全variantをconsuming cleanupできる。

### F5oaj bounded Web Run phase driver

driver outcomeはTerminal、opaque Suspended、Completed typed stopである。Suspendedはphase ownerと残action/yield budgetを同居保持し、public partsを持たない。resumeはSuspendedだけを消費し、Begin/Runを再実行せず既存EndFrame/terminal chainへ進む。
### F5oak Web Run next command connector

ContinueとYieldを別のconsuming APIで受け、provenance、spent budget、continuation state、未分類のnext cursor stepを同じownerに保持する。
### F5oal Web next command phase classifier

F5oak neutral next stepをBeginFrame、Run、EndFrame、Completedへ全域分類し、exact step authorityをvariant ownerへ移す。
### F5oam Web Run phase handoff

typed Run phaseを後続executorへexact authorityのままconsumeできる。
