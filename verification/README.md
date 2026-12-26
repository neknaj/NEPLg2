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
