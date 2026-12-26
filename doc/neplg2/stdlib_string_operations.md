# 文字列の読み出しと出力で分ける依存関係

`str` を読む操作は [core/str](../../stdlib/core/str.nepl) に置く。たとえば `eq` は長さが違えば直ちに `false` を返し、長さが等しければ先頭から順にバイトを比較する。[Eq の実装](../../stdlib/core/traits/eq.nepl) も同じ操作を呼び出す。長い共通接頭部を比較するときも、呼び出しスタックの使用量は一定である。

[実装方針](https://github.com/neknaj/NEPLg2/wiki/implementation_policy_neplg2_1) に従い、条件付き import を含め、コメント内の用例を除いて `core/traits/eq` の依存先を調べた。自身を含むモジュールの数は 100 から 45 へ、そのうち `alloc` に属するものは 42 から 0 へ減った。[依存関係の検査](../../nodesrc/test_stdlib_layers.cts) は、文字列の比較にヒープ確保やホストの入出力が必要になる変更を検出する。[実行検査](../../nodesrc/test_core_str.cts) はホスト関数を渡さずに Wasm を実行し、整数と文字列の比較、49,999 バイトの入力、UTF-8 の文字境界と検索位置を照合する。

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

[ByteBuf の from_utf8](../../stdlib/alloc/io/bytebuf.nepl) はバッファを借用し、指定範囲の UTF-8 を検査してから永続値 `str` を作る。失敗しても所有権は呼び出し元に残る。[文字列の回帰テスト](../../nepl-core/tests/string.rs) は元のバッファを解放してから返り値を読む。

## JSON と HTML は置換規則を分け、UTF-8 の走査を共有する

[append_escaped](../../stdlib/alloc/string/escape.nepl) は、置換する ASCII 文字の前後で入力を分割する。ASCII 文字の境界は UTF-8 の文字境界に一致するため、未変換の区間をまとめて追記できる。1 バイトずつ部分文字列を作ると、たとえば 3 バイトの「┌」はすべての切り出しが文字の途中にかかり、テスト報告から消えていた。[罫線の検査](../../tests/stdlib/features_tui.n.md) は期待値と実際の値の両方に罫線を含める。

[JSON の変換](../../stdlib/alloc/encoding/json/escape.nepl) は [RFC 8259 第 7 節](https://www.rfc-editor.org/rfc/rfc8259.html#section-7) に従う。`escape` は本文を変換し、`quote` は引用符も出力する。`text |> json::quote` は文字列を返し、`out |> json::quote text` は受け取ったビルダーに追記する。`try_escape` と `try_quote` は失敗を `Result` で返す。簡易関数は失敗時に実行を中断する。

[nm の HTML 変換](../../stdlib/nm/html_escape.nepl) は本文と引用符で囲んだ属性値で使用する。数式の区切りは残し、式に含まれる `<` と `&` も文字参照に置き換える。URL の妥当性の判定は呼び出し側が担う。[出力の検査](../../nodesrc/test_text_escape.cts) は標準ライブラリ、nm、セルフホスト版の診断、テスト報告を実際に出力し、JSON を JavaScript で復号する。
