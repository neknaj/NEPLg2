# インポートと参照先の決定

`a/nested/use.nepl` が `#import "../types" as data` を指定すると、`data::value` は `a/types.nepl` が公開する `value` を参照する。他のモジュールが `b/types.nepl` を読み込んでも、この候補集合は変化しない。

[ローダー](../../nepl-core/src/loader.rs)の `resolve_dependency` は、読み込み済みのファイルを再利用する場合も、参照元とインポート指定から解決したパスを [SourceMap](../../nepl-core/src/source_map.rs) に記録する。[ImportResolution](../../nepl-core/src/resolve.rs) は、この対応を起点に `@merge` と公開インポートを展開する。ローダーを経由しない入力でも、参照元の親ディレクトリを基準に相対パスを解決する。

`#import "dep" as { name as value }` は、呼び出し元のスコープに `value` を導入する。`#import "dep" as data` は `data::name` から参照できる関数を、修飾なしの `name` の候補に加えない。[check_shadow](../../nepl-core/src/typecheck/binding_rules.rs) はこの可視範囲で `noshadow` と外側の宣言を隠す束縛を検査する。関数間ではシグネチャと型制約の一致も検査する。

## 同名関数の公開と再公開

[公開名と定義の対応](../../nepl-core/src/resolve/module_exports.rs)では、同じ名前の関数を定義ごとに識別する。選択的なインポートや改名でも、同じ名前に属するオーバーロードをすべて引き継ぐ。複数の再公開経路を通って同一の定義に到達した場合、候補には一度だけ登録する。

型解決前の比較には、仮引数と戻り値の型、effect、型パラメータに課した trait の制約を用いる。型パラメータは宣言位置で対応付ける。仮引数名、型パラメータ名、ソース上の位置だけが異なる宣言は同じシグネチャを持つ。競合する宣言を別々のモジュールから同時に取り込んだ場合、診断は双方の宣言位置を示す。

## `@merge` によるファイルの結合

`#import "./table" as @merge` と `#import "./ops" as @merge` を同じファイルに記述すると、`ops.nepl` は `table.nepl` の型を、`table.nepl` は `ops.nepl` の関数を参照できる。さらに結合した子ファイルも、この範囲で非公開の宣言を参照できる。外部から通常の import で参照できるのは公開された宣言である。二つのモジュールが同じファイルを取り込んでも、各モジュール固有の非公開関数を相互に参照することはできない。

前置型 `&Table i32` の末尾を決定するには、`Table` が型引数を一つ取ることを構文解析前に知る必要がある。ローダーは `@merge` で到達する各ファイルの宣言を先読みし、型名と型引数の個数を共有する。通常の非公開 import はそのファイルに限って参照する。型引数の個数が変化したときは、本文に変更のないファイルも再解析し、依存する公開宣言の情報を再計算する。

[名前解決の検査](../../nepl-core/tests/resolve/import_boundaries.rs)は読み込み順を反転し、実ファイルと仮想ファイルで結果を照合する。[キャッシュの検査](../../nepl-core/src/loader.rs)は型引数の個数を変えた場合と同じ入力を再度処理する場合を比較する。

## エディタが示す候補と型検査の結果

[NameResolutionTrace](../../nepl-core/src/name_trace.rs) は、型検査前に参照できる定義を記録する。同じブロックで `let x 1` に続けて `let x x` を記述すると、初期化式の `x` は最初の定義を参照する。`_` に定義や参照を割り当てない。

[build_token_semantics](../../nepl-core/src/semantic_trace.rs) は HIR の `Call`、`FnValue`、`MemoizedFunctionValue` の `DefId` を候補に対応付ける。エディタと Web 版は、定義への移動とホバーにこの結果を使う。型検査で確定できない場合は `selected_resolved_def_id` を空にして名前解決時の候補を保持する。

[Web 版の回帰テスト](../../tests/compiler/tree/22_typed_definition.js) は、真偽値を受け取る `pick` と整数を受け取る `pick` を同時に宣言する。`pick true` は前者を指し、`pick 1`、`2 |> pick`、整数関数を引数に取る `run @pick` は後者を指す。4 箇所とも候補は 2 件のままで、改行は参照に含まれない。
