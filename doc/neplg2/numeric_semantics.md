# 整数演算と浮動小数点数の丸めおよび変換

NEPL の標準ライブラリは、整数演算と数値変換の境界で [WebAssembly の数値演算規則](https://webassembly.github.io/spec/core/exec/numerics.html)に従う。同じ式を LLVM で実行した場合にも、正常時の値とトラップの発生条件を一致させる。ここでいうトラップは、その演算で実行を停止することを指す。

## 整数リテラルの基数と引数の境界

接頭辞 `0b`、`0o`、`0x` はそれぞれ 2、8、16 進数を表す。接頭辞の英字は大文字でもよい。接頭辞を省略すると 10 進数として扱う。符号を含めた値の範囲は `i32` の最小値 −2,147,483,648 から最大値 2,147,483,647 までである。`-0x80000000` は最小値を表す。

接頭辞に続く ASCII 英数字と下線を一つのトークンにまとめ、各桁が基数に適合するか検査する。例えば `add 0b102` では、末尾の `2` は 2 進数の桁として使用できない。`type.literal.int_invalid` はこの位置を示す。`add 0b10 2` は二つの引数を受け取り、4 を返す。

[式とパターンの検査](../../tests/compiler/integer_radix.n.md)は接頭辞の直後に桁がない場合、不正な桁、上下限と範囲外の値を含む。Rust 版では型検査と LLVM の定数評価に[共通の整数変換](../../nepl-core/src/integer_literal.rs)を使用する。

## 整数の幅は引数型から決定する

[`u8` の算術](../../stdlib/core/math/u8/arith.nepl)と[比較](../../stdlib/core/math/u8/compare.nepl)は `i32` と同じ名前を用いる。例えば `x |> add y` の両引数が `u8` なら `255 + 1` は 0 になる。両引数が `i32` なら同じ和は 256 になる。型の異なる値を加算するときは、演算に使用する型を選択し、必要な値を `cast` で変換する。関数値を取得する場合は `let combine %fn u8 fn u8 u8 @add` と記述できる。

型だけで符号の解釈が決まらない演算は `div_s` と `div_u` のように区別する。`u8` には符号なしの商、剰余、大小比較がある。[Wasm と LLVM の検査](../../tests/stdlib/u8_overload.n.md)では全 65,536 組の結果を `i32` の演算と照合する。[Wasm の独立した検査](../../nodesrc/test_u8_overload.cts)では JavaScript で期待値を計算し、除数が 0 の全 256 組について商と剰余の両方でトラップを確認する。

## 最小値と最大値

[`core/math`](../../stdlib/core/math.nepl) の `min a b` と `max a b` は、同じ型の 2 値から小さい方と大きい方をそれぞれ選び、引数と同じ型で返す。`i32`、`i64`、`i128` は符号付き、`u8`、`u32`、`u64`、`u128` は符号なしの順序に従う。整数の差を取らないため、最大値と最小値を比較しても桁あふれは生じない。128 ビット整数では上位 64 ビットが等しい場合に下位 64 ビットを符号なしで比較する。

`i32` の −1 を [`cast`](../../stdlib/core/cast/signedness.nepl) で `u32` に変換すると、全ビットが保持され、値は 4,294,967,295 になる。同じ幅でも符号の有無が異なる 2 値には、呼び出し側で比較に用いる型を指定する。[引数型と関数値の検査](../../tests/stdlib/math_extrema.n.md)では、境界値を両方の引数の位置に置き、`Ord` の順序とも照合する。

## 等値、同順位、比較不能の区別

等値の判定には [`eq` と `ne`](../../stdlib/core/traits/eq.nepl)、大小の判定には [`lt`、`le`、`gt`、`ge`](../../stdlib/core/traits/ord.nepl) を用いる。基本型と利用者定義型で同じ関数名を使用する。例えば `a |> lt b` は、`a` と `b` が `i32` なら整数を比較し、型パラメータ `.T: Ord` の値なら `Ord::lt` を呼ぶ。`u8` の `Ord` 実装は符号なしで比較する。

`Ord` の実装には `lt` と `le` の両方が必要である。`gt a b` は `lt b a`、`ge a b` は `le b a` に対応する。各演算は 2 つの引数をそれぞれ 1 回だけ使用するため、比較自体に `Copy` は不要である。[利用者定義型の例](../../tests/stdlib/traits_order.n.md)では、`Priority` の `rank` が大きい値ほど先に並ぶように、`lt` と `le` を整数の `gt` と `ge` で定義する。

[`f32`](../../stdlib/core/math/f32/compare.nepl) と [`f64`](../../stdlib/core/math/f64/compare.nepl) では、いずれかの引数が NaN なら 2 値を比較できない。`lt b a` は同順位の場合にも比較不能の場合にも偽を返す。このため、`le a b` を `not lt b a` と定義すると、NaN と通常の数値が同順位と判定される。

| `a` と `b` の関係 | `eq a b` | `ne a b` | `lt a b` | `le a b` | `gt a b` | `ge a b` |
|---|---|---|---|---|---|---|
| `a` が `b` より小さい | 偽 | 真 | 真 | 真 | 偽 | 偽 |
| 同じ数値（`-0.0` と `+0.0` を含む） | 真 | 偽 | 偽 | 真 | 偽 | 真 |
| `a` が `b` より大きい | 偽 | 真 | 偽 | 偽 | 真 | 真 |
| 少なくとも一方が NaN | 偽 | 真 | 偽 | 偽 | 偽 | 偽 |

[整列と二分探索](stdlib_collection_mem_string_static_safety_design.md)では、`le a b` と `le b a` がともに真なら同順位である。利用者定義型では、順位の判定に使用するフィールドと `Eq` が比較するフィールドを個別に選択できる。

## 下位 32 ビットが一致しても、符号付きの大小関係は変わり得る

[i32 の加減算と乗算](../../stdlib/core/math/i32/arith.nepl)は結果の下位 32 ビットを返す。[WebAssembly の整数乗算](https://webassembly.github.io/spec/core/exec/numerics.html#op-imul)と、`nsw` や `nuw` を指定しない [LLVM の mul](https://releases.llvm.org/21.1.0/docs/LangRef.html#mul-instruction)はこの結果を与える。例えば 4 バイトの要素を並べると、次の境界で必要なバイト数と乗算結果が異なる。

| 要素数 | 必要なバイト数 | `i32` で 4 を掛けた結果 |
| ---: | ---: | ---: |
| 536870911 | 2147483644 | 2147483644 |
| 536870912 | 2147483648 | −2147483648 |
| 1073741824 | 4294967296 | 0 |
| 1073741825 | 4294967300 | 4 |

[アドレスのオフセットを求める処理](../../nepl-core/src/resource/lower_raw_address.rs)は、実引数と関数の戻り式のどちらでも、各演算の結果を `i32` として評価する。例えば `add base mul 1073741825 4` のオフセットは 4 バイトである。`add base add 2147483647 1` の内側の和は −2147483648 になるため、非負のオフセットを確定できない。[両経路の検査](../../nepl-core/tests/resource_ir/definition_identity.rs)では Wasm と LLVM で選択した定義から同じ結果を得ることを確認する。

[Resource IR の値域の検査](../../nepl-core/src/resource/initialized_alias_i32_bounds.rs)は、既知の定数、符号、直接の比較から、各経路で取り得る最小値と最大値の範囲を求める。正の定数倍がこの範囲全体で `i32` に収まる場合に、元の値の符号を積に引き継ぐ。奇数を掛ける場合には、積が 0 になる条件と元の値が 0 になる条件が一致する。偶数を掛ける場合には、表の 3 行目のように正の数の積が 0 になり得る。[コピーの検査](../../nepl-core/src/resource/i32_extent_proof.rs)では、要素数が非負で、バイト数が表現範囲に収まる場合に、乗算の関係からコピーした要素数を復元する。

[二つの値の差による比較](../../nepl-core/src/resource/initialized_alias_i32_offset.rs)では、`y − x` の下位 32 ビットを符号なし整数 r として扱う。r が 0 なら x と y は等しい。r が 0 より大きい場合、数学的な差は r または r − 2³² である。x と y の値域から一方の候補を除外できる場合に限り、大小関係を確定する。例えば `y = x + 1` のとき、`x < 2147483647` の経路では `x < y` が成立する。上限が不明なら `x ≠ y` まで確定する。

[コマンドライン引数の取得](../../stdlib/std/env/cliarg/raw.nepl)では、引数の個数を読むだけならポインタ配列を必要としない。引数を取得する際には、個数が 536870911 以下であることを調べてから 4 を掛ける。[WASI の引数](https://docs.wasmtime.dev/api/src/wasmtime_wasi/p1.rs.html#1191-1231)はそれぞれ末尾に NUL を含むため、文字列の総バイト数が個数を下回る通知は両方の処理で拒否する。[ホストの応答を指定するテスト](../../nodesrc/test_cliarg_sizes.cts)は、個数、総バイト数、添字、取得先のアドレスを個別に変え、呼び出し回数と結果を照合する。

## シフトするビット数を整数の幅で割った余りにそろえる

`shl`、`shr_s`、`shr_u` は、`i32` のシフト幅に下位 5 ビット、`i64` のシフト幅に下位 6 ビットを用いる。`i32` で `shl 1 32` は 1、`shl 1 33` は 2 になる。負のシフト幅にも同じ規則を適用する。例えば `i32` の −1 は下位 5 ビットがすべて 1 なので、31 ビット移動する。

[LLVM のシフト命令](https://releases.llvm.org/21.1.0/docs/LangRef.html#shl-instruction)は型の幅以上のシフト幅に対して poison を生成する。[i32](../../stdlib/core/math/i32/bitwise/shift.nepl) と [i64](../../stdlib/core/math/i64/bitwise/shift.nepl) の実装は、命令を実行する前にシフト幅と 31 または 63 のビット積を取る。

## 符号付き最小値を −1 で割ると、商は表現範囲を超え、剰余は 0 になる

`div_s` は商の小数部を切り捨てて 0 に近い整数を返す。`rem_s` で得た余りは、0 の場合を除き被除数と同符号になる。`div_u` と `rem_u` は両方のオペランドを符号なし整数として解釈する。

| 入力 | 商 | 剰余 |
|---|---|---|
| 符号付きの −7 と 3 | −2 | −1 |
| 符号付きの最小値と −1 | トラップ | 0 |
| 除数が 0 | トラップ | トラップ |

[LLVM の `srem`](https://releases.llvm.org/21.1.0/docs/LangRef.html#srem-instruction) は商が表現範囲を超える場合にも未定義動作を生じる。除数が −1 なら、すべての被除数で余りは 0 になる。このため [i32](../../stdlib/core/math/i32/arith.nepl) と [i64](../../stdlib/core/math/i64/arith.nepl) の `rem_s` は、この場合だけ除数を 1 に置き換えてから `srem` を実行する。ゼロ除算は [u8](../../stdlib/core/math/u8/arith.nepl) を含めて演算の前に検査する。

## 変換元と変換先の型でオーバーロードを選択する

[`cast`](../../stdlib/core/cast.nepl) は値の型と期待する戻り値の型から変換を選択する。例えば `let exact %f64 cast 16777217` は値を正確に保持する。`let rounded %f32 cast 16777217` は `16777216` に丸める。変換先が一意に決まらない場合は、変数または式に型を明記する。

`i128` と `u128` の間でも `cast` は全ビットを保持する。例えば `i128` の −1 を `u128` に変換すると 2^128 − 1 になる。[符号変換の検査](../../tests/stdlib/cast_shared_paths.n.md)では上位と下位の各 64 ビットを照合する。[`i128` の解析](../../stdlib/core/str/integer/parse.nepl)では変換に先立って絶対値と符号を検査し、負号を伴う場合に限り絶対値 2^127 を許容する。

同じ入出力型に複数の演算がある場合、[`core/math/convert`](../../stdlib/core/math/convert.nepl) は符号や飽和の規則を名前で区別する。整数のビット幅と浮動小数点数の精度は型で指定する。

| 操作 | 関数 | 例 |
|---|---|---|
| 符号拡張とゼロ拡張 | `extend_s`、`extend_u` | `-1` を `i32` から `i64` に拡張すると、それぞれ −1 と 4294967295 になる。 |
| 下位ビットの抽出 | `wrap` | `i64` の 4294967295 の下位 32 ビットを `i32` として読むと −1 になる。 |
| 整数から浮動小数点数への変換 | `convert_s`、`convert_u` | `let x %f64 convert_u -1` は 4294967295 を返す。 |
| 浮動小数点数の精度の変更 | `promote`、`demote` | `promote 1.25` は `f64` の 1.25 を返す。 |
| ビット列の再解釈 | `bitcast` | `bitcast 1065353216` は `f32` の 1.0 を返す。 |

[`core/math/int128`](../../stdlib/core/math/int128.nepl) を併用すると、`i64` から `i128` への符号拡張と `u128` へのゼロ拡張にも、それぞれ `extend_s` と `extend_u` を使用できる。[変換の検査](../../tests/compiler/numeric_conversion.n.md)では、直接呼び出し、パイプ、型を指定した関数値の選択を比較する。

## 整数の表現範囲に収まるかどうかは小数部を除いた値で決まる

通常変換 `trunc_s` と `trunc_u` は、有限の入力を 0 方向に丸めた整数が変換先で表現できる場合にその整数を返す。NaN、無限大、表現範囲外の値ではトラップが発生する。飽和変換 `trunc_sat_s` と `trunc_sat_u` は NaN を 0 に変換し、範囲を超える入力を最小値または最大値に制限する。

| 変換先 | 通常変換が受理する実数 x の範囲 | 境界付近で受理する例 |
|---|---|---|
| n ビット符号付き整数 | −2<sup>n−1</sup> − 1 < x < 2<sup>n−1</sup> | `f64` の −2147483648.75 を `i32` の −2147483648 に変換する |
| n ビット符号なし整数 | −1 < x < 2<sup>n</sup> | −0.75 を 0 に変換する |

[LLVM の `fptosi`](https://releases.llvm.org/21.1.0/docs/LangRef.html#fptosi-to-instruction) が受け取れる入力に限って命令を実行するため、下限と上限を浮動小数点数のまま比較する。順序付き比較を用いると、NaN はこの条件を満たさない。`f32` から `i32` への変換では、−2147483649 と −2147483648 の間に表現可能な `f32` がない。この場合は下限を「−2147483648 以上」として比較できる。`f64` から `i32` への変換には「−2147483649 より大きい」という条件が必要になる。

[32 ビットへの変換](../../stdlib/core/math/convert/float/float_to_i32.nepl)のうち `f32` から `i32` への `trunc_s` と [`cast`](../../stdlib/core/cast.nepl) は、組み込み命令 `f32_to_i32` の[同じ検査](../../nepl-core/src/codegen_llvm/scalar_intrinsic.rs)を通る。[64 ビットへの変換](../../stdlib/core/math/convert/float/float_to_i64.nepl)も入力の精度に応じて下限を比較する。

## 型検査で選んだ演算を LLVM に引き渡す

`shl` のシフト幅は、左辺が `i32` なら下位 5 ビット、`i64` なら下位 6 ビットを使う。`1` を 33 ビット左へ移動した値は、前者が 2、後者が 8589934592 となる。[両方を同じプログラムで呼ぶ例](../../tests/compiler/llvm_overload.n.md)で、宣言順による取り違えを検出する。

[LLVM 出力](../../nepl-core/src/codegen_llvm.rs)は、関数内の `#llvmir` に記した定義とその関数自身への参照に、型検査と単相化で確定した関数名を使う。例えば `i32` と `bool` は LLVM IR 上で同じ `i32` に変換される。このため、[同じ ABI を持つオーバーロード](../../nepl-core/src/codegen_llvm/raw_tests.rs)の選択には NEPL の型情報が必要である。

LLVM は `llvm.floor.f64` を libm の `floor` 呼び出しに変換する場合がある。NEPL の内部関数を `floor` の名前でも公開すると、libm を呼ぶはずの箇所から自身に再帰する。起動関数を持つモジュールで、NEPL の関数に元の名前の転送関数を生成するのは、明示した入口または LLVM IR がその名前を参照する場合に限る。

## 偶数丸めとゼロの符号

`nearest` は最も近い整数を浮動小数点数として返す。中間値では偶数を選ぶため、`2.5` は `2.0`、`3.5` は `4.0` になる。[llvm.nearbyint](https://llvm.org/docs/LangRef.html#llvm-nearbyint-intrinsic) は LLVM が前提とする既定の浮動小数点環境でこの規則に従う。Windows の Clang 21.1.0 では、`llvm.roundeven` の呼び出しを含む例は `roundeven` と `roundevenf` を解決できずリンクに失敗した。

`f32` と `f64` の `min` と `max` はいずれかの引数が NaN なら NaN を返す。`-0.0` と `+0.0` の比較では、[llvm.minimum](https://llvm.org/docs/LangRef.html#llvm-minimum-intrinsic) は `-0.0`、[llvm.maximum](https://llvm.org/docs/LangRef.html#llvm-maximum-intrinsic) は `+0.0` を選ぶ。両者は等値比較で一致するため、試験では `copysign` で符号を 1 に転写して区別する。

## 正常終了とトラップを区別する

[整数演算](../../tests/compiler/numeric_integer.n.md)と[数値変換](../../tests/compiler/numeric_conversion.n.md)の各例は、戻り値か `should_panic` のいずれかを指定する。例えば `main` が 1 を返す例は正常終了に分類する。[テスト実行器](../../nodesrc/tests.js)は、LLVM の実行ファイルが数値を返した場合と、[トラップ命令](https://releases.llvm.org/21.1.0/docs/LangRef.html#llvm-trap-intrinsic)に対応するシグナルや [Windows の例外コード](https://learn.microsoft.com/en-us/openspecs/windows_protocols/ms-erref/596a1078-e883-4972-9bbc-49e60bebca55)で停止した場合を区別する。コンパイル失敗やタイムアウトはトラップに含めない。
