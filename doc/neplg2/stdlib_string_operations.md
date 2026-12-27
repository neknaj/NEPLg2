# 文字列の読み出しと出力で分ける依存関係

`str` を読む操作は [core/str](../../stdlib/core/str.nepl) に置く。たとえば `eq` は長さが違えば直ちに `false` を返し、長さが等しければ先頭から順にバイトを比較する。[Eq の実装](../../stdlib/core/traits/eq.nepl) も同じ操作を呼び出す。長い共通接頭部を比較するときも、呼び出しスタックの使用量は一定である。

[実装方針](https://github.com/neknaj/NEPLg2/wiki/implementation_policy_neplg2_1) に従い、条件付き import を含め、コメント内の用例を除いて `core/traits/eq` の依存先を調べた。自身を含むモジュールの数は 100 から 45 へ、そのうち `alloc` に属するものは 42 から 0 へ減った。さらに数値演算の import を比較とアドレス計算に必要な範囲に限定した。`StdErrorKind` の [等値比較](../../nodesrc/test_std_error_eq.cts) を含む現在の構成では計 13 モジュールを読み込む。[依存関係の検査](../../nodesrc/test_stdlib_layers.cts) は、文字列の比較にヒープ確保やホストの入出力が必要になる変更を検出する。[実行検査](../../nodesrc/test_core_str.cts) はホスト関数を渡さずに Wasm を実行し、整数と文字列の比較、49,999 バイトの入力、UTF-8 の文字境界と検索位置を照合する。

## 数値の解析と書式化で使うモジュール

数値を読む処理は入力の `str` をそのまま参照する。[NumberText](../../stdlib/core/str/number.nepl) は入力、バイト単位の半開区間、先頭から分離した符号を保持する。[整数の解析](../../stdlib/core/str/integer/parse.nepl)と[浮動小数点数の解析](../../stdlib/core/str/float/parse.nepl)は、同じ `parse` に対する結果型の指定から実装を選ぶ。`alloc/string` 経由の呼び出しも同じ定義を参照する。

| 必要な操作 | import 先 | 契約 |
|---|---|---|
| 整数の桁の検査 | `core/str/number` と `core/str/integer/parse` | `IntegerParseError` が不正な桁の位置と桁あふれを区別する |
| 浮動小数点数の解析 | `core/str/number` と `core/str/float/parse` | 目的の `f32` または `f64` へ直接丸める |
| `deserialize` | `core/traits/deserialize` と `core/result` | 復元できない場合は `StdErrorKind::ParseError` を返す |
| 文字列と真偽値の `stringify`、`serialize` | `core/traits/stringify`、`core/traits/serialize` | 入力の文字列または真偽値に対応する定数を返す |
| 真偽値と独自型の `debug_string` | `core/traits/debug` | 独自型は `Debug` を実装する |
| 数値の書式化、診断用の引用符付き文字列 | `alloc/traits/stringify`、`alloc/traits/serialize`、`alloc/traits/debug` | 対応する `core` の定義を再公開し、出力領域を必要とする実装を追加する |

数値を文字列に変換する場合は、必要な trait の import 先を `core/traits/` から `alloc/traits/` に変更する。浮動小数点数の標準書式は小数部を最大 6 桁で打ち切るため、`deserialize (serialize value)` で元の値を常に復元できるとは限らない。

### 整数の区間と型

`parse digits` は十進数を、`parse radix digits` は指定した基数の整数を解析する。どちらの形式も `u8`、`i32`、`i64`、`u128`、`i128` の戻り値に対応する。戻り値の型だけで候補を区別するため、呼び出し結果を使わない場合やエラーだけを検査する場合は、`let result %Result i64 IntegerParseError parse digits` のように整数型を指定する。

符号なし整数に負号を指定すると、絶対値が 0 の場合も `IntegerParseError::NegativeUnsigned` を返す。負号だけで本体が空なら `SignWithoutDigits` を返す。符号付き整数は負の最小値を含めて受理する。不正な桁の区間は `NumberText` の元の文字列に対する UTF-8 バイト位置を保持する。[各型の境界例](../../nodesrc/test_core_integer_parse.cts)では多バイト文字の位置と 4 基数の上限・下限を検査する。従来の `to_i32`、`to_i64`、`to_u128`、`to_i128` と基数・区間の指定版は公開関数の境界でエラーを `Result::Err 1` に変換する。

### 数値と真偽値の書式化

`alloc/string` の `format value` は引数の型に応じて、真偽値、`u8`、`i32`、`i64`、`u128`、`i128`、`f32`、`f64` の実装を選択する。関数値を渡す場合も、たとえば `let render %fn i32 str @format` と型を指定できる。真偽値の書式化は `core/str/integer/common/bool` から単独で利用できる。

[整数](../../stdlib/alloc/string/integer/format.nepl)の `format_radix value radix` は 2、8、10、16 進数に対応し、小文字の英字を用いる。負数の場合は絶対値の先頭に負号を付ける。戻り値は `Result str IntegerFormatError` である。`InvalidRadix radix` は指定された基数を保持し、`OutOfMemory` は出力領域の確保失敗を示す。基数の妥当性は 0 の書式化より先に検査する。0 には文字列定数を用い、それ以外の整数では符号を含む必要な長さを計算し、[一度の確保](../../nodesrc/test_integer_format.cts)で書き込む。時間計算量は桁数に比例する。

十進整数の `format` は確保失敗時に `"0"` を返す。失敗と値 0 を区別する場合は `format_radix value 10` を用いる。浮動小数点数では [`try_format value`](../../stdlib/alloc/string/float/format.nepl) が確保失敗を `StdErrorKind::OutOfMemory` で報告する。

浮動小数点数の正負のゼロは `"0"`、正負の無限大は `"inf"`、`"-inf"`、NaN は `"nan"` と表示する。負の有限値を小数第 6 位で打ち切った結果が 0 になる場合は `"-0"` と表示する。`parse` は無限大と NaN の記号名を受理しない。

絶対値が 2^63 以上の有限値は仮数と指数から整数部を計算する。出力の領域を作業用にも用い、2^59 以下の因数を順に乗じる。十進の各桁の積と繰り上がりの和は `i64` の範囲内に収まる。領域は指数から求めた上限で確保し、先頭に余った 1 バイトがある場合は文字列を左へ詰める。[整数表記の検査](../../nodesrc/test_float_format.cts)は、この範囲のすべての指数で仮数の最小値と最大値、途中の 2 点を `BigInt` と照合する。

## コレクションのキーと文字列のハッシュ

[Hash](../../stdlib/core/traits/hash.nepl) の `hash32 key` は型ごとの実装を呼び出す。コレクションは [HashKey](../../stdlib/core/traits/hash_key.nepl) の `HashKey::eq` でキーを比較し、`HashKey::hash32` で既定の配置を決定する。等しいキーには同じハッシュ値が必要である。

整数と文字列の標準実装は [core/hash/hash32](../../stdlib/core/hash/hash32.nepl) に集約した。文字列は終端まで UTF-8 の各バイトを [FNV-1a](../../stdlib/core/hash/fnv1a32.nepl) の状態に加え、最終値のビットを混合する。`ByteBuf` への借用を受け取る [update](../../stdlib/alloc/hash/fnv1a32.nepl) は文字列への変換を要しない。いずれもバイト数に比例する時間で処理する。

## 型で選ぶ操作と単位を指定する操作

`eq` と `ne` は引数型で整数、真偽値、文字列、GUI の描画状態などを区別する。`len` と `find` の単位はバイトである。`"あい" |> find "い"` の結果は `Some 3` になる。文字の個数を数える操作と単位が異なるため、文字を指定する操作では名前に `char` を残す。

| 旧来の呼び出し | 移行後 | 結果 |
| --- | --- | --- |
| `str_eq a b` | `eq a b` | UTF-8 のバイト列が等しいか |
| `str_byte_len s` | `s \|> len` | バイト数 |
| `str_starts_with s p` | `s \|> starts_with p` | 接頭辞の一致 |
| `str_match_at s p i n` | `s \|> starts_with_at i p` | バイト位置 i からの一致。パターン長は p から取得する |
| `str_ends_with s p` | `s \|> ends_with p` | 接尾辞の一致 |
| `str_range_eq s i j p` | `s \|> range_eq i j p` | 半開区間 [i, j) の一致 |
| `str_utf8_is_boundary s i` | `s \|> is_char_boundary i` | 文字境界か |

[ByteBuf の変換](../../stdlib/alloc/io/bytebuf.nepl)は型と引数の個数で所有権の扱いが決まる。`std/text` と `std/streamio` は必要な定義を再公開する。

| 呼び出し | 結果 | 入力の扱い |
|---|---|---|
| `from_str text` | `Result ByteBuf StdErrorKind` | 文字列を複製する。確保失敗は `OutOfMemory` である。 |
| `from_str_range text start end` | `Result ByteBuf StdErrorKind` | 文字境界を検査し、バイト位置の半開区間を複製する。 |
| `from_utf8 buf` | `Result str StdErrorKind` | バッファの所有権を受け取り、変換に失敗した場合も領域を解放する。 |
| `from_utf8 &buf start end` | `Result str StdErrorKind` | 指定したバイト区間を借用する。成功時も失敗時も所有権は呼び出し元に残る。 |

UTF-8 として不正なバイト列は `InvalidUtf8`、範囲外の添字は `IndexOutOfBounds` である。[文字列の回帰テスト](../../nepl-core/tests/string.rs)は元のバッファを解放してから返り値を読む。[確保と解放の検査](../../nodesrc/test_bytebuf_range.cts)は変換に使う領域の確保に失敗した場合も扱う。

## JSON と HTML は置換規則を分け、UTF-8 の走査を共有する

[append_escaped](../../stdlib/alloc/string/escape.nepl) は、置換する ASCII 文字の前後で入力を分割する。ASCII 文字の境界は UTF-8 の文字境界に一致するため、未変換の区間をまとめて追記できる。1 バイトずつ部分文字列を作ると、たとえば 3 バイトの「┌」はすべての切り出しが文字の途中にかかり、テスト報告から消えていた。[罫線の検査](../../tests/stdlib/features_tui.n.md) は期待値と実際の値の両方に罫線を含める。

[JSON の変換](../../stdlib/alloc/encoding/json/escape.nepl) は [RFC 8259 第 7 節](https://www.rfc-editor.org/rfc/rfc8259.html#section-7) に従う。`escape` は本文を変換し、`quote` は引用符も出力する。`text |> json::quote` は文字列を返し、`out |> json::quote text` は受け取ったビルダーに追記する。`try_escape` と `try_quote` は失敗を `Result` で返す。簡易関数は失敗時に実行を中断する。

[nm の HTML 変換](../../stdlib/nm/html_escape.nepl) は本文と引用符で囲んだ属性値で使用する。数式の区切りは残し、式に含まれる `<` と `&` も文字参照に置き換える。URL の妥当性の判定は呼び出し側が担う。[出力の検査](../../nodesrc/test_text_escape.cts) は標準ライブラリ、nm、セルフホスト版の診断、テスト報告を実際に出力し、JSON を JavaScript で復号する。

## JSON の配列とオブジェクトを組み立てる

[ビルダー](../../stdlib/alloc/encoding/json/builders.nepl)は未確定の出力バッファを一つ持つ。`json_array_new` は `JsonArrayBuilder`、`json_object_new` は `JsonObjectBuilder` を `Result` で返す。追記のたびに所有権が移る。`push` が成功したらその返り値を次の追記に使う。確定するには `finish` を、中止するには `free` を一度呼ぶ。

```neplg2
#import "core/result" as *
#import "alloc/encoding/json" as *

fn example %fn void str \void:
    let items:
        json_array_new |> unwrap_ok
        |> push (json_number 7) |> unwrap_ok
        |> push (json_bool true) |> unwrap_ok
        |> finish |> unwrap_ok
    let record:
        json_object_new |> unwrap_ok
        |> push (json_member "値" (json_array items)) |> unwrap_ok
        |> finish |> unwrap_ok
    serialize record
```

返り値は `{"値":[7,true]}` になる。旧 `json_array_push` は `push`、旧 `json_object_push` は `push` と `json_member` に置き換える。確定後の `JsonArray` と `JsonObject` は括弧を含む永続文字列を持つ。`serialize` で O(1) で取得でき、入れ子にするときは `json_array` や `json_object` で `JsonValue` に包む。旧 `json_serialize` に相当する `serialize` は `JsonValue` を受け取るときに `Result str StdErrorKind` を返す。数値と文字列の変換では確保が必要になる。

この例は失敗時に `unwrap_ok` で停止する。失敗を処理するときは `match` で `Result::Err` を受け取る。`push` と `finish` が失敗した場合、ビルダーは内部のバッファを解放済みであり、呼び出し側は再使用や解放を行わない。`try_append_slice` は文字境界と範囲を区別して検査し、`try_append` は十進整数を一時文字列を作らずに書き込む。

[確保と解放の検査](../../nodesrc/test_json_builder.cts)は、ビルダーと出力文字列の確保を順番に失敗させ、`OutOfMemory` と解放したアドレス・長さを照合する。コンパイラが集成型の表現のために確保する領域は、この失敗処理の対象外である。[連続追加の測定](performance_comparison.md#json-の連続追加で要求した容量)では両者を区別した。
