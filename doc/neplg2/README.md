# NEPLg2 ドキュメント

現行 Rust 実装としての NEPLg2 に関する設計・保守ドキュメントを置く。

2026-05-24 以降の大規模構文移行では、現行 NEPLg2 を NEPLg2.1 へ切り替える。NEPLg2.1 は `nepl-core/` と既存 `stdlib/` / `tests/` を発展させる移行であり、NEPLg3 実装ではない。NEPLg3 文書は今後も十分に変わり得る参考資料として扱う。

| ドキュメント | 内容 |
|---|---|
| [作業進捗](./implementation_progress.md) | 修正と新規実装の分野別集計、完了条件、検証の根拠 |
| [コンパイラ基盤](./compiler_infrastructure.md) | 共通 IR の所有権、参照実行器、Wasm と RP2350 への移行条件 |
| [性能比較](./performance_comparison.md) | コンパイル、Wasm の初回実行と反復実行、画面描画の測定条件と比較表 |
| [文字列の操作](./stdlib_string_operations.md) | core と alloc の境界、比較・検索・エスケープと利用例 |
| [WASI コマンドの終了](./wasi_command.md) | `main` の返り値、`_start` の終了コードとトラップの区別 |
| [線型値の所有権](./linear_types.md) | `linear enum` の宣言、フィールドごとの移動、分岐とループにおける消費の条件 |
| [neplg21_syntax_migration_plan.md](./neplg21_syntax_migration_plan.md) | NEPLg2.1 表層構文移行計画。`%` 型注釈、prefix 型式、`\` 関数リテラル、generic postfix 撤廃の境界 |
| [zero_arg_void_marker_spec.md](./zero_arg_void_marker_spec.md) | NEPLg2.1 の 0 引数関数 marker を `void` に分離し、`unit` 型・値との多義性を解消する仕様と実装計画 |
| [self_host_neplg21_compiler_design.md](./self_host_neplg21_compiler_design.md) | `stdlib/neplg2/` に作成する NEPLg2.1 self-host compiler の正規設計。Rust 実装の pipeline、Resource IR、artifact、compile-time performance、memo_call を反映 |
| [self_host_plan.md](./self_host_plan.md) | NEPLg2.0 時点の self-host compiler 詳細実装計画。現行設計ではなく historical plan として参照する |
| [self_host_execution_plan.md](./self_host_execution_plan.md) | branch、commit、merge、Rust 側修正合流、Issue 提出規則 |
| [pre_selfhost_audit_20260426.md](./pre_selfhost_audit_20260426.md) | self-host 開始前の Rust compiler / stdlib 監査と追加 Issue |
| [pre_selfhost_performance_audit_20260426.md](./pre_selfhost_performance_audit_20260426.md) | self-host 開始前の計算量・メモリ監査と追加 Issue |
| [compiler_performance_cache_design.md](./compiler_performance_cache_design.md) | NEPLg2.1 compile-time performance、Resource IR pruning、stdlib prechecked artifact、CompilerSession / incremental cache 設計 |
| [lazy_iterator_design.md](./lazy_iterator_design.md) | 遅延変換における effect、借用、停止条件と標準ライブラリの構成案 |
| [整数演算と数値変換](./numeric_semantics.md) | Wasm と LLVM に共通する境界値、丸め方、トラップの発生条件 |
| [コード生成時のメモリ確保](./implicit_allocation.md) | 暗黙の確保を必要とする式、確保関数の選択、失敗時の動作 |
| [gui_standard_library_spec.md](./gui_standard_library_spec.md) | GUI / TUI を共通 UI substrate として扱う標準ライブラリ仕様 |
| [gui_cross_platform_design.md](./gui_cross_platform_design.md) | GUI の共通設計と環境別の検証。状態、入力、配置、差分描画の完了条件 |
| [gui_tui_implementation_plan.md](./gui_tui_implementation_plan.md) | `core/gui`、`alloc/gui`、`std/gui`、platform backend、既存 TUI 再設計の実装計画 |
| [static_check_complexity_reduction_plan.md](./static_check_complexity_reduction_plan.md) | 静的検査の不必要な複雑化を Resource IR / owner token / internal effect 境界で解消する仕様と実装計画 |
| [char_stdlib_integration_plan.md](./char_stdlib_integration_plan.md) | char 型と言語 literal 追加後の stdlib API、string / UTF-8 / builder 連携、既存 code 移行計画 |
| [tutorial_rewrite_plan.md](./tutorial_rewrite_plan.md) | 現在の NEPLg2 に合わせて tutorial を章立て・コード例・検証方針から全面改訂する計画 |

NEPLg3 の次世代仕様・実装設計は [../neplg3/](../neplg3/README.md) を参照できる。ただし NEPLg2.1 移行中は、NEPLg3 文書を現在の正仕様として扱わない。
