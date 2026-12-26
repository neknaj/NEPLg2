# move と borrow

Copy を[実装/じっそう]していない[値/あたい]を[別/べつ]の[変数/へんすう]に[束縛/そくばく]すると、[所有権/しょゆうけん]が[移動/いどう]する。[移動前/いどうまえ]の[変数/へんすう]から[同/おな]じ[値/あたい]を[再/ふたた]び[使/つか]おうとすると、[静的検査/せいてきけんさ]でエラーになる。

neplg2:test[compile_fail]
diag_code: resource.cell.moved
```neplg2
#entry main
#indent 4
#target core

struct Token:
    raw %fn i32 i32

fn id %fn i32 i32 \x:
    x

fn main %fn void i32 \void:
    let a %Token Token @id
    let b %Token a
    let c %Token a
    0
```

`i32`、`bool`、`char`、`str` など、Copy を[実装/じっそう]した[型/かた]の[値/あたい]は[再利用/さいりよう]できる。`Vec` や `ByteBuf` は[領域/りょういき]を[所有/しょゆう]し、Copy を[実装/じっそう]していない。[関数/かんすう]に[値/あたい]を[渡/わた]した[後/あと]も[使/つか]いたいときは、[借用/しゃくよう]できるかを[確認/かくにん]する。
