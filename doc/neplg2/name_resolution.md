# インポートと参照先の決定

`a/nested/use.nepl` が `#import "../types" as data` を指定すると、`data::value` は `a/types.nepl` が公開する `value` を参照する。他のモジュールが `b/types.nepl` を読み込んでも、この候補集合は変化しない。

[ローダー](../../nepl-core/src/loader.rs)の `resolve_dependency` は、読み込み済みのファイルを再利用する場合も、参照元とインポート指定から解決したパスを [SourceMap](../../nepl-core/src/source_map.rs) に記録する。[ImportResolution](../../nepl-core/src/resolve.rs) は、この対応を起点に `@merge` と公開インポートを展開する。ローダーを経由しない入力でも、参照元の親ディレクトリを基準に相対パスを解決する。

`#import "dep" as { name as value }` は、呼び出し元のスコープに `value` を導入する。`#import "dep" as data` は `data::name` から参照できる関数を、修飾なしの `name` の候補に加えない。[check_shadow](../../nepl-core/src/typecheck/binding_rules.rs) はこの可視範囲で `noshadow` と外側の宣言を隠す束縛を検査する。関数間ではシグネチャと型制約の一致も検査する。

## エディタが示す候補と型検査の結果

[NameResolutionTrace](../../nepl-core/src/name_trace.rs) は、型検査前に参照できる定義を記録する。同じブロックで `let x 1` に続けて `let x x` を記述すると、初期化式の `x` は最初の定義を参照する。`_` に定義や参照を割り当てない。

[build_token_semantics](../../nepl-core/src/semantic_trace.rs) は HIR の `Call`、`FnValue`、`MemoizedFunctionValue` の `DefId` を候補に対応付ける。エディタと Web 版は、定義への移動とホバーにこの結果を使う。型検査で確定できない場合は `selected_resolved_def_id` を空にして名前解決時の候補を保持する。

[Web 版の回帰テスト](../../tests/compiler/tree/22_typed_definition.js) は、真偽値を受け取る `pick` と整数を受け取る `pick` を同時に宣言する。`pick true` は前者を指し、`pick 1`、`2 |> pick`、整数関数を引数に取る `run @pick` は後者を指す。4 箇所とも候補は 2 件のままで、改行は参照に含まれない。
