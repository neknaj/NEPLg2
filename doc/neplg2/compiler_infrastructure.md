# NEPLg2.1 製のコンパイラ基盤

**コンパイラ自身を、OS の有無にかかわらず実行できるようにする。** 構文の処理、共通 IR の検証、最適化とコード生成を NEPLg2.1 で記述し、ファイル、端末、実行メモリの管理は利用環境に委ねる。PC とブラウザに加えて、RP2350 単体でソースを読み、機械語を生成して実行することも目標とする。

複数の入力言語で型検査後の処理を共有する。[一つの式に複数の言語が含まれる例](language_composition.md)では、親が引数ごとの文脈を指定する。共通 IR への変換後は同じ検証器とコード生成器を使う。単一関数の合成で現在扱うのは、0〜4 個の `i32` を受け取り `i32` を返す純粋関数である。NEPL の前置式 `add mul x 3 1` と逆ポーランド記法の `x 3 * 1 +` はどちらも `3x + 1` を表す。入力 8 に対する期待値は 25 である。

[作業進捗](implementation_progress.md)の I01〜I12 は共通処理、J01〜J06 は[差分検査と実行準備](live_execution.md)、K01〜K06 は出力先別の AOT と JIT、L01〜L12 は[高階関数を含む NEPL の言語機能](compiler_language_coverage.md)、E08 は言語間の照合を扱う。設計は[実装方針](https://github.com/neknaj/NEPLg2/wiki/implementation_policy_neplg2_1)と[ソフトウェアの設計指針](https://zenn.dev/bem130/articles/1b352797de94e7)に従う。

## ディレクトリ構成

`stdlib/compiler/` には入力言語に共通の `syntax/`、`ir/`、`backend/` を置く。各言語の構文解析と型検査はその言語のコンパイラが担当し、共通 IR を構築する。共通 IR は入力言語と出力先のどちらにも依存しない。

| ディレクトリ・モジュール | 実装 |
|---|---|
| `syntax/` | [引数ごとの文脈と前置式の境界](../../stdlib/compiler/syntax/prefix.nepl) |
| `ir/` | [命令とソース位置](../../stdlib/compiler/ir/model.nepl)、[検証済み関数](../../stdlib/compiler/ir/verify.nepl)、[参照実行器](../../stdlib/compiler/ir/interpreter.nepl) |
| `ir/compose/` | [検証済みの関数の合成](../../stdlib/compiler/ir/compose.nepl)と[引数の照合](../../stdlib/compiler/ir/compose/check.nepl) |
| `ir/binary/` | [NIR の符号化と復号](../../stdlib/compiler/ir/binary.nepl) |
| `backend/common/` | [スタックの配置](../../stdlib/compiler/backend/common/frame.nepl)と[出力バッファ](../../stdlib/compiler/backend/common/output.nepl) |
| `backend/wasm/` | [WebAssembly のモジュール](../../stdlib/compiler/backend/wasm.nepl) |
| `backend/x86/` | [IA-32 と AMD64](../../stdlib/compiler/backend/x86.nepl)の機械語と呼び出し規約 |
| `backend/arm/` | [Thumb](../../stdlib/compiler/backend/arm/thumb.nepl) と [AArch64](../../stdlib/compiler/backend/arm/aarch64.nepl) の機械語と呼び出し規約 |
| `backend/riscv/` | [RV32 と RV64](../../stdlib/compiler/backend/riscv.nepl) の機械語と M 拡張の判定 |
| `backend/object/` | [ELF32・ELF64](../../stdlib/compiler/backend/object/elf.nepl) と [COFF](../../stdlib/compiler/backend/object/coff.nepl) のヘッダ、節、シンボル表 |

[NEPL 固有の変換](../../stdlib/neplg2/core/lower/ir.nepl)はセルフホスト版、[逆ポーランド記法の変換](../../examples/compiler/rpn/frontend.nepl)は `examples/compiler/rpn/` に置く。後者は別の言語から基盤を利用するための実装例である。[コマンド](../../examples/compiler/rpn/main.nepl)と [AOT の例](../../examples/compiler/aot/emit.nepl)は同じ変換器を使用する。

各出力先の公開モジュールは、例えば `#import "compiler/backend/arm/thumb" as thumb` と指定する。対象固有の型と診断は `types.nepl`、命令生成は `generate.nepl` に置く。[オブジェクト生成器](../../stdlib/compiler/backend/object.nepl)は対象と形式を選択して両者を接続する。

[NEPL の変換処理](../../stdlib/neplg2/core/lower/ir.nepl)は NEPL の構文と型の規則を参照するため、`stdlib/neplg2/core/lower/` に置く。ファイル監視とプロセス間通信は `nodesrc/live/` が担当する。[モジュールの依存検査](../../nodesrc/test_compiler_layers.cts)で、共通 IR と生成器にホストや入力言語への依存が混入した場合に報告する。

## 言語ごとに選択する機能

各言語は、必要な検査を[共通基盤の設計方針](https://github.com/neknaj/NEPLg2/wiki/compiler_ir_design_neplg2_1)に従って選択する。値の表現、参照の有効性、制御フローと呼び出し規約は言語をまたぐ境界でも一致させる。線型型、アフィン型、借用、effect、FBIP による領域の再利用は個別に扱う。これらの機能の利用を全ての入力言語に要求しない。

例えば、整数の演算だけを扱う言語は所有権の情報を用意せずに共通 IR を利用できる。値の一意性を確認できた場合には、言語が要求する観測可能な振る舞いと失敗時の回収方法を保った上で、入力の領域を再利用できる。一意性の情報が欠けている場合は、その情報に依存する最適化を行わない。消費回数や追加確保の禁止を保証すると宣言した関数については、その保証の検証も必要になる。これらの保証を言語間で照合する機能は設計段階である。

## 処理段階と所有権

| 段階 | 入力 | 出力 | 責務 |
|---|---|---|---|
| 各言語のフロントエンド | ソースとファイル ID | 命令列または言語固有の診断 | 構文、名前、型、演算の意味を確定する。NEPL の effect と所有権もここで検査する。 |
| 共通 IR の検証 | `Vec IrInstruction` | `Result IrFunction IrError` | 参照順、オペランドの型、終端を検査する。 |
| 参照実行 | `&IrFunction` と引数 | 整数または実行時エラー | 生成したコードの検査に使う。 |
| コード生成 | `&IrFunction` | バイト列または生成時の診断 | 命令の選択と出力形式への符号化を行う。 |
| 永続化 | 検査済みの関数または保存済みのバイト列 | バイト列または検査済みの関数 | 形式の版、長さ、内容と参照の整合性を検査する。 |

同一プロセスでは構築した命令列の所有権を検証器に渡す。検証器は成功時にその配列を保持し、失敗時に解放する。後段は検証済みの関数を借用する。検証器は参照先の命令から結果型を判定する。参照実行器は値の表を確保し、実行終了時に解放する。IR 全体の複製、文字列化、ファイルを介した段階間の通信は行わない。

ファイルへの保存時には版を明示したバイナリ形式を用いる。メモリアドレス、構造体のパディング、処理系に依存する列挙型の配置を保存形式に含めない。キャッシュの利用者は入力、依存関係、コンパイル条件と版を照合する。復元時にも命令列を検証し、不一致時には元の入力から再計算する。

入出力、キャッシュファイルの管理、端末や Web への診断表示は呼び出し側の責務である。共通処理にはホスト関数を渡さず、エラーの種類と UTF-8 のバイト範囲を保持する。バイト列の読み書きと整数の符号化には標準ライブラリを使用する。

### 共通 IR の保存形式（NIR）

NIR は、検証済みの共通 IR を保存するために定義した[バイナリ形式](../../stdlib/compiler/ir/binary.nepl)である。`NIR` は先頭 3 バイトの識別子である。通常のコンパイルでは `&IrFunction` を渡し、ファイルなどに保存する際だけ符号化する。標準ライブラリの構文木と、実行時に差分を送信するための形式はそれぞれ独立している。

整数はリトルエンディアンの固定長とする。1 引数の関数は従来の第 1 版で保存する。ヘッダは `NIR`、版、命令数と命令列のバイト長の計 12 バイトである。0 引数と 2〜4 引数の関数は第 2 版とし、ヘッダの末尾に引数の個数を 4 バイトで記録する。先頭の引数を読む命令のタグは両版とも 0 であり、第 2 版では残りの引数にタグ 11〜13 を割り当てる。各命令は種類、ファイル番号、ソースの半開区間、種類ごとのオペランドで構成し、長さは 13〜25 バイトになる。末尾の 4 バイトは偶発的な破損を検出する FNV-1a の検査値である。

読み込み時にヘッダ、長さ、検査値を確認し、復元した命令列を[検証器](../../stdlib/compiler/ir/verify.nepl)に渡す。検査値の一致だけでは参照先や型の妥当性は確定しない。[復元の検査](../../nodesrc/test_multilang_cache.cts)では検査値を更新した不正な命令も拒否する。

## 最初の命令集合

単一の基本ブロックで、各命令を記述順に一度ずつ評価する。値の ID は命令列中の位置を表す。オペランドは先行する命令で定義した値に限る。`Input i` は添字 `i` に対応する引数を読む。添字は 0 から始まり、宣言した個数未満に限る。未使用の仮引数も位置を占める。`Return` は末尾の 1 回に限定する。

| 命令 | 入力 | 結果と例外 |
|---|---|---|
| `Input`、`Const` | 引数または定数 | `i32` |
| `Add`、`Sub`、`Mul` | `i32` 2 個 | 下位 32 ビット |
| `DivS`、`RemS` | `i32` 2 個 | ゼロ除算で停止する。最小値と −1 の組では商は範囲外、剰余は 0 となる。 |
| `Eq`、`LtS` | `i32` 2 個 | 等値または符号付きの大小を表す `bool` |
| `Select` | `bool`、`i32`、`i32` | 条件に対応する評価済みの値。両方の式を評価するため、片方しか実行しない条件分岐とは区別する。 |
| `Return` | `i32` | 呼び出し元に値を返す。 |

言語固有の型や関数の識別子はフロントエンドで解決する。同じ名前を持つ利用者の関数を算術命令に置換してはならない。制御フロー、関数呼び出し、メモリ操作には、値の有効範囲、停止経路、配置、呼び出し規約の検査を追加する。未対応の構文は該当位置を付けて拒否する。

## 入力言語と検査方法

[セルフホスト版 CLI](../../stdlib/neplg2/cli/main.nepl)は [`compile_module`](../../stdlib/neplg2/core/lower/ir/module.nepl) で全ての宣言と本体を検査し、検証済みの `IrModule` を [Wasm 生成器](../../stdlib/compiler/backend/wasm/module.nepl)に貸し出す。`#target core` で `#entry` を指定する。モジュール内部では `i32`、`bool`、関数値を引数や戻り値に使える。外部に公開する `main` の引数と戻り値は `i32` と `bool` に限る。間接呼び出しを使う場合に関数表を出力する。

[単一関数の `compile`](../../stdlib/neplg2/core/lower/ir.nepl) は 0〜4 個の `i32` を受け取り `i32` を返す純粋関数を `IrFunction` に変換する。前置式とパイプで `add`、`sub`、`mul`、`div_s`、`rem_s`、`eq`、`lt` の定義を照合する。[逆ポーランド記法の実装例](../../examples/compiler/rpn/frontend.nepl)も同じ形式を返す。`x0` から `x3` の引数、十進整数、算術、比較と `select` を扱い、`x` は `x0` を表す。言語間の関数合成とネイティブコードの生成にはこの形式を使う。

`wasm::emit` は引数の型から `&IrFunction` と `&IrModule` を区別する。単一関数の署名と定義には添字 0 を使い、命令列を複製せずに[共通の手順](../../stdlib/compiler/backend/wasm/code.nepl)で本体を出力する。[両形式の照合](../../tests/compiler/backend_wasm.n.md)では、関数本体の長さが 127 バイトと 132 バイトの場合に、入力を解放した後で出力の全バイトを比較する。

[複数引数の検査](../../nodesrc/test_multilang_arguments.cts)では、引数の順序、未使用の仮引数、境界値と実行時エラーを照合する。例えば 4 引数の式 `add sub d b sub c a` と `x3 x1 - x2 x0 - +` は、引数に順に 1、2、3、42 を渡すと 42 を返す。`IrSignature 4` で引数の個数を指定し、参照実行には `&Vec i32` を渡す。開発用 JIT では引き続き `i32` 1 個を状態として受け渡す。

[言語間の検査](../../nodesrc/test_selfhost_wasm_pipeline.cts)は入力を標準入力から読み込み、標準出力から生成物を取得する。前置式、パイプと逆ポーランド記法で同じ計算を記述した例では、Wasm の全バイトと 0〜255 の入力に対する結果を照合する。整数の両端、除算の範囲外、ゼロ除算を別の例で検査する。

## 出力先と移行条件

| 出力先 | 実装範囲 | 確認した環境 |
|---|---|---|
| [参照実行器](../../stdlib/compiler/ir/interpreter.nepl) | 整数演算、比較、選択、停止理由とソース位置 | [正常値と停止位置](../../tests/compiler/backend_rpn.n.md) |
| [WebAssembly](../../stdlib/compiler/backend/wasm.nepl) | 外部参照のない wasm32 のモジュール | [Wasm の検証と実行](../../nodesrc/test_multilang_wasm.cts) |
| [x86](../../stdlib/compiler/backend/x86.nepl) | IA-32 の i386 System V ABI、AMD64 の System V ABI と Windows x64 | [3 種類の ABI のエミュレーション](../../nodesrc/test_multilang_x86.cts) |
| [Arm Thumb](../../stdlib/compiler/backend/arm/thumb.nepl) | Cortex-M33 の算術命令、スタックと停止位置 | [Cortex-M33 のエミュレーション](../../tests/compiler/backend_thumb.n.md) |
| [Arm AArch64](../../stdlib/compiler/backend/arm/aarch64.nepl) | AAPCS64 のリトルエンディアン | [保存レジスタとスタック](../../nodesrc/test_multilang_aarch64.cts) |
| [RISC-V](../../stdlib/compiler/backend/riscv.nepl) | RV32I、RV32IM、RV64I、RV64IM | [2 種類のレジスタ幅と M 拡張](../../nodesrc/test_multilang_riscv.cts) |

ネイティブの生成器は[一時領域の計算](../../stdlib/compiler/backend/common/frame.nepl)を共有する。定義と最後の参照の距離から、過去の値を保持するために必要な領域の上限を求める。Windows x64 の直線的な関数で距離が 8 を超えるときは、[命令ごとの生存区間](../../stdlib/compiler/backend/x86/home.nepl)を調べる。スタック使用量の検査には固定数のスロットを使い、機械語生成時にだけ割り当て表を確保する。コード生成、オブジェクトファイルの出力、リンク後の実行と JIT の検査は個別に行う。エミュレータの検査では配置を 2 か所に変え、正常値、ゼロ除算、商の範囲外と呼び出し規約を照合する。

### オブジェクトファイル

[オブジェクト生成器](../../stdlib/compiler/backend/object.nepl)は検証済みの関数を参照し、引数の型から出力先を選択する。対象は外部参照のない単独の関数である。外部シンボルの再配置と非リーフ関数のアンワインド情報は未実装である。

| ファイル形式 | 呼び出し規約・命令セット | リンク後の確認 |
|---|---|---|
| ELF32 | i386 System V、Arm Thumb（Cortex-M33）、RV32I、RV32IM | C からの呼び出し、スタックと保存レジスタ |
| ELF64 | AMD64 System V、AAPCS64、RV64I、RV64IM | 上記に加え、RV64 では 32 ビットの戻り値の符号拡張 |
| COFF | Windows x64 | Clang でコンパイルした C から呼び出し、LLD と link.exe で照合 |

[ELF の検査](../../tests/compiler/backend_elf.n.md)では、Clang で生成した C の呼び出し元と各オブジェクトを LLD でリンクした。8 対象についてアドレスを 2 通りに変更し、各 7 入力、計 112 回の結果を Unicorn で照合した。Arm と RISC-V では、属性の出力時にエラーが発生した際の領域の解放と再試行も[検査する](../../nodesrc/test_multilang_elf.cts)。

[AMD64 のネイティブ実行](../../tests/compiler/backend_object.n.md)では `x 3 * 1 +` から ELF 621 バイト、COFF 161 バイトを得た。Linux の GNU ld、Windows の LLD と link.exe の各構成で `i32` の最小値、最大値と −32,768〜32,767 の計 65,538 入力を照合した。i386 でも WSL の GNU ld でリンクして同じ入力範囲を実行した。

### 初期コンパイラからの移行

Cranelift の導入は取りやめた。既存の Rust 版の Wasm 生成器と LLVM 出力は、初期コンパイラの構築と結果の比較に用いる。セルフホスト版でコンパイラ自身を再構築し、配布した初期バイナリから同じ検査結果と生成物を再現できることを、移行の条件とする。

## RP2350 での二つの実行経路

E09 は PC で生成した関数を実機で呼び出す検査である。I07 は Thumb 命令の生成とエミュレータでの照合を扱う。I08 は RP2350 単体での AOT コンパイルと実行を扱う。 SD カードまたは UART からソースを読み込み、外部 Flash の予約領域へ書き込む。生成後に CPU がその領域から命令を直接読み出す方式を XIP と呼ぶ。

SRAM に必要な領域はコンパイラ本体、入力、作業領域、出力、割り込み用の領域を含めて評価する。コンパイラ全体の SRAM 配置と、読み取り専用部分を Flash に配置する構成を分けて測る。エミュレータでの実行結果と Flash 実機での検査結果は別に記録する。
