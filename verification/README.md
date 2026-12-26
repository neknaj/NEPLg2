# NEPLg2 の形式検証

## 字句解析器が無効なエスケープから復帰する位置

[字句解析器](../nepl-core/src/lexer.rs)はエスケープの先頭の `\` を読むと、[escape_end](../nepl-core/src/lexer/utf8_cursor.rs) でその直後の 1 文字の終端を求める。`"前\あ後"` の先頭を 0 とすると、`\` のバイト位置は 4、`あ` の直後は 8 である。診断範囲は `4..8`、次に読む文字は `後` となる。末尾の `\` に続く文字がなければ、復帰位置は入力の末尾である。

### 検証する性質

`next_char_boundary(bytes, start)` は有効な UTF-8 のバイト列を受け取る。`start` は先頭から末尾までの文字境界にあると仮定する。戻り値を `end` とすると、次の性質が成立する。

- `start ≤ end ≤ bytes.len()` であり、`end` は文字境界である。
- `start < bytes.len()` であれば `start < end` が成立する。
- `start` と `end` の間に文字境界は存在しない。

`escape_end` は、さらに `bytes[start]` が逆斜線のバイト `0x5c` であると仮定する。逆斜線は ASCII の 1 バイトなので、`start + 1` も文字境界になる。この位置から `next_char_boundary` を呼ぶ。後続の文字があれば、その文字を構成する全バイトを消費し、続く文字を残す。

[検証用クレート](lexer_escape.rs)は字句解析器のソースを直接読み込む。Verus は [vstd の UTF-8 の文字境界](https://verus-lang.github.io/verus/verusdoc/vstd/utf8/fn.is_char_boundary.html)と[継続バイトに関する補題](https://verus-lang.github.io/verus/verusdoc/vstd/utf8/fn.is_char_boundary_iff_not_is_continuation_byte.html)を使い、二つの関数とループを検証する。通常の Cargo ビルドでは検証用の属性と証明を除去する。

### 再現方法

リポジトリのルートで次のコマンドを実行する。検証には Verus `0.2026.11.02.8bf68ee`、Rust `1.99.1` を用いた。

```sh
verus --crate-type=lib --edition=2021 verification/lexer_escape.rs
cargo test --locked -p nepl-core --lib lexer::utf8_cursor
cargo test --locked -p nepl-core --test lexer
```

Verus の検証結果は `3 verified, 0 errors` である。Rust の単体テストは全 Unicode スカラー値の直後に引用符を置き、復帰位置を `char::encode_utf8` が返した長さと照合する。[結合テスト](../nepl-core/tests/lexer.rs)は無効なエスケープ、余分な文字、閉じ引用符の欠落、後続トークンの位置を検査する。

証明の範囲は二つの関数の事前条件から事後条件までである。呼び出し側での事前条件の成立、ファイル内の絶対位置への変換、エスケープから得る値、セルフホスト版の処理は個別の検証を要する。

## 静的文字列の配置とバイト添字

Wasm の[データ領域](../nepl-core/src/codegen_wasm/string_data.rs)では先頭の 8 バイトをヒープの管理に用いる。文字列の先頭アドレスを `b`、UTF-8 のバイト長を `n` とすると、長さを格納する範囲は `[b, b + 4)`、本文は `[b + 4, b + 4 + n)` である。NUL も本文の 1 バイトとして数える。

[検証用クレート](string_layout.rs)は Wasm の生成器が呼ぶ[二つの算術関数](../nepl-core/src/codegen_wasm/string_bounds.rs)を直接検証する。

- `next_string_offset` が返す次の先頭は 4 の倍数であり、直前の本文との間隔は 0〜3 バイトである。符号付き 32 ビットのアドレスでヒープを 8 バイト境界に整列できるよう、上限を `i32::MAX - 7` とする。開始位置が不正な場合と配置が上限を超える場合だけ `None` を返す。
- `pages_for_string_data` は、半開区間 `[0, end)` に必要な 65,536 バイト単位の最小ページ数を返す。末尾がページ境界に一致する場合は次のページを確保しない。

[NEPL の添字検査](../stdlib/alloc/string/byte_index.nepl)に対応するモデルでは、`checked_string_byte_index` の `source` を `b`、`value` を `i` とする。`checked_index_domain` は `0 ≤ i < n` と検査の成功が同値であることを示す。`checked_read` はこの検査で得た組を `string_byte_at_checked` に渡したとき、読み出し位置が元の文字列の `b + 4 + i` と一致し、本文内に収まることを示す。

```sh
verus --crate-type=lib --edition=2021 verification/string_layout.rs
cargo test -p nepl-core --lib codegen_wasm::string_data::tests
```

Verus の結果は `4 verified, 0 errors` である。[実行検査](../tests/stdlib/string_byte_index.n.md)は元の変数の再代入、異なる文字列の同一添字、UTF-8 の継続バイト、空文字列と整数の両端を扱う。NEPL から数理モデルへの対応は手作業で記述した。証明の前提は文字列の長さが実際の本文長に一致し、読み出しまでその領域が保持されることである。NEPL のコード生成全体、動的な領域の生存期間、ホストでの割り当ての成功は証明の対象外である。

## ヒープの終端と空きブロック

[ヒープの算術モデル](heap_layout.rs)は [アロケータ](../stdlib/core/mem/allocator.nepl)と [LLVM 版のページ拡張](../stdlib/core/mem/raw.nepl)で使用する計算を表す。次の六つの関数を `verus --crate-type=lib --edition=2021 verification/heap_layout.rs` で検証する。

| 関数 | 検証する性質 |
|---|---|
| `block_size` | 8 バイトのヘッダーと要求量を収容し、全長を 8 の倍数にする。 |
| `heap_end` | 先頭の管理領域を除き、整列後の開始位置と終端を符号付き 32 ビットで表現できる。 |
| `extra_pages` | 終端までを収容する最小の追加ページ数を求める。ページ境界に一致する場合も過剰に確保しない。 |
| `llvm_grow` | 加算の前に残りページ数を確認し、負数と 1,024 ページの上限を超える拡張を拒否する。 |
| `split_block` | 分割後の長さの和が元の長さに等しい。残りが 8 バイトなら元の長さを維持する。 |
| `coalesce` | 隣接する区間を結合したとき、両端と整列を維持する。間隔のある区間は結合しない。 |

各ブロックのヘッダーが正しく、空きリストの区間がアドレス順に並び、互いに重ならないことを前提とする。モデルと実装の対応は手作業で記述した。リスト全体の不変条件、所有権の移動、ホストによるメモリ拡張の成否はこの算術モデルの対象外である。

[ヒープ境界の実行検査](../nodesrc/test_allocator_bounds.cts)は拡張失敗時の線形メモリを全バイト比較する。[空き領域の再利用](../tests/stdlib/allocator_coalesce.n.md)は先頭側と後続側の解放順、三つのブロックの結合、分割不能な端数、ページ末尾での再確保を Wasm 版と LLVM 版で検査する。

## Wasm の反復間で保持する集成型

[コード生成器](../nepl-core/src/codegen_wasm/aggregate_frame.rs)は、ループに入る直前のヒープ終端を基点とする。反復中に更新した外側の変数について、次の反復で必要な値を基点から順に配置する。変数が複数ある場合、元の領域と次の領域は重なることがある。例えば `a` と `b` の値を交換するとき、`a` の領域から順に上書きすると一方の値を失う。全変数の退避が完了してから転送する。

[バイト列のモデル](aggregate_frame.rs)では、[Wasm の `memory.copy`](https://webassembly.github.io/spec/core/exec/instructions.html#exec-memory-copy) が命令開始時のバイト列を転送すると仮定する。退避時はそれぞれのコピーで直前のメモリを読み、元の領域の保存を帰納的に証明する。各値のバイト数は 0 以上、各格納領域は 4 バイトの倍数とする。領域の重複と転送順序に制限を設けず、次の性質を検証する。

- 各変数の格納領域と転送元・転送先は、呼び出し側が確保した範囲内に収まる。
- 各変数を移動した後の値は、移動前の値と全バイトが一致する。基点に先行するバイトは変化しない。
- 変数が一つで転送元が基点以降にあるときは、退避を省いても値を保持する。基点より前から始まる値は全体が基点以前に収まると仮定する。

対象は、確保が成功し、終端が 32 ビットのアドレスで表せる場合である。[対象プログラムの判定](../nepl-core/src/codegen_wasm/closed_values.rs)、生存する変数の選定、命令列への変換は証明の範囲外である。[Wasm 実行検査](../nodesrc/test_wasm_aggregate_frames.cts)で入れ子のループ、間接呼び出し、外部へ返す値、線形メモリを直接読む例を扱う。

```sh
verus --crate-type=lib --edition=2021 verification/aggregate_frame.rs
node --test nodesrc/test_wasm_aggregate_frames.cts
```

Verus の検証結果は `10 verified, 0 errors` である。
