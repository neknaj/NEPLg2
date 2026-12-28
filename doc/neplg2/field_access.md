# フィールドの選択と参照の寿命

`put c "value" v` は、可変変数 `c` の `value` を更新する。`let r &mut c` に続く `put r "value" v` の更新先も `c` の同じフィールドである。両者の違いは可変借用の期間にある。前者は更新のたびに可変借用を開始する。後者は `r` の最後の使用まで一つの借用を継続する。複製した値の[格納領域を分離する条件](implicit_allocation.md)にも影響する。

## 型検査でフィールドの型と操作を決定する

[core/field](../../stdlib/core/field.nepl) の `get` は値を、`get_ref` はそのフィールドへの共有参照を返す。`put` は、選択したフィールドの型と書き込む値の型が一致するときに `unit` を返す。[field_access_expr](../../nepl-core/src/typecheck/field_apply.rs) は組み込み命令にも同じ規則を適用する。

タプルの添字は 0 から始まる。`get t 1` と `get t "1"` は同じ位置を読む。添字がリテラルなら、型検査器が位置と型を決定する。`get t i` のように実行時の `i32` を使う場合は、全要素の型が同一で、値を単一のスカラーとして読み出せる必要がある。負の添字と要素数以上の添字は実行時にトラップする。実行時の添字による移動、借用、更新の検査は未対応である。[フィールド配置のテスト](../../tests/compiler/field_layout.n.md) は境界値と隣接する 1 バイトの要素も検査する。

## 型引数によって変わる配置

`frame.count` と `field::get frame "count"` は同じフィールドの射影を生成する。例えば `Frame .T` の先頭に `.T`、次に `i32` の `count` を格納する場合、`.T` の格納幅が 4 バイトと 8 バイトでは `count` の位置が異なる。型検査ではフィールドを特定し、単相化後に具体型からバイト位置を求める。

所有権を持つ値を構造体の定義元で格納し、フィールドごとに移動できる。列挙型とタプルの場合は分解後に取得できる値を検査し、領域の内部表現を公開する操作を拒否する。[Wasm と LLVM の共通例](../../tests/compiler/dotted_fields.n.md)では `Result` と `Vec` の順序を変えて移動と破棄を検査する。

## フィールドを共有借用する

`&state.arena` は `state` が所有する `arena` への共有参照を生成する。`&field::get state "arena"` と `field::get_ref &state "arena"` も同じフィールドを借用する。`&state.arena.used` のようにフィールドを連続して指定すると、基底の `state` から順に参照先を選択する。

共有参照の最後の使用まで、借用元の移動と再代入を禁止する。最後の使用後は `state` 全体を移動できる。`let arena state.arena` のように `Copy` を実装しないフィールドを値として取得した場合は、そのフィールドの所有権が移動する。[共有借用と移動の検査](../../tests/compiler/dotted_field_borrow.n.md)では両者を区別する。

## 値の保存先から借用元を追跡する

次の例では、`r` と `y` は同じブロックで寿命を終える。`r` の参照先の `c` は外側にあるため、`c` のフィールドには `y` への参照が残る。

```neplg2
let x 23
let mut c Cell &x
if:
    true
    then:
        let y 37
        let r &mut c
        put r "value" &y
    else:
        unit
```

[BorrowTable](../../nepl-core/src/resource/borrow_state.rs) は `r` が指す位置を求め、`c` のフィールドと `y` の対応を記録する。ブロック内で再び `put r "value" &x` を実行すれば、`y` の寿命が終わる前にこの対応が消える。分岐の片側だけで置換した場合は、もう片側の対応も残る。

[borrow_return_paths](../../nepl-core/src/resource/borrow_summary.rs) は、戻り値に含まれる参照と、可変参照を介して実引数に保存する参照を区別する。`unit` を返す関数でも後者が生じる。[呼び出し側の検査](../../nepl-core/src/resource/borrow_call.rs) は入力の対応をすべて取得してから、全経路で上書きする位置の古い対応を消す。この順序によって、二つのフィールドを交換した場合にも双方の借用元を保持する。

[更新のテスト](../../tests/compiler/field_update.n.md) は可変性、移動後の使用、呼び出し元の値に対する pure 関数からの更新を検査する。[寿命のテスト](../../tests/compiler/field_escape.n.md) は、呼び出し先を特定できる関数値、再借用、再代入、フィールドの交換を含む。呼び出し先を特定できない関数値の effect は別途検証が必要である。
