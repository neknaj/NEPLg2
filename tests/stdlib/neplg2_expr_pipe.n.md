# セルフホスト版のパイプ式

## パイプの引数順とオーバーロードの選択

入力を字句解析し、構文解析で分離した式と末尾ブロックを型検査に渡す。
`add 1 2 |> use 3` の左辺は `|>` の直前で終了し、`use` の第 1 引数が `add` の結果を参照する。
末尾ブロック内の引数範囲はブロック内の式を基準とする。
ブロック内の `add 1 1` は単独の式としても検査する。期待型が未指定の場合や、
同名の関数を逆順に登録した場合も、実引数の型と個数に適合する唯一の候補を選択する。

異常例では、演算子の左右の欠落、候補の不一致と重複、型注釈の不一致を区別する。
複数段のパイプでは前段の処理が成功しても、後段で発生した診断を保持する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#indent 4
#import "neplg2/core/check/expr/stage1" as *
fn main %impure fn void i32 \void:
    selfhost_check_expr_stage1_pipe_body_line
```
