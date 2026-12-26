# Option

`Option .T` は[値/あたい]の[有無/うむ]を[型/かた]で[表/あらわ]す。`None` になる[可能性/かのうせい]があるときは、`match` で[値/あたい]の[有無/うむ]を[確/たし]かめてから[使/つか]う。

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: mlstr:
    ##: Checked [ok,ok,ok,ok]
    ##: [0] ok
    ##: [1] ok
    ##: [2] ok
    ##: [3] ok
```neplg2
| #entry main
| #indent 4
| #target std
|
#import "core/option" as *
#import "core/result" as *
#import "std/test" as *

fn point_or_zero %fn Option i32 i32 \value:
    match value:
        Option::Some n:
            n
        Option::None:
            0

fn main %impure fn void i32 \void:
    let a %Option i32 some 42
    let b %Option i32 none
    let one %Option i32 some 1
    let missing %Option i32 none
    let checks:
        checks_new
        |> checks_push assert_eq_i32 42 point_or_zero a
        |> checks_push assert_eq_i32 0 point_or_zero b
        |> checks_push assert is_some one
        |> checks_push assert is_none missing
    let shown checks_print_report checks
    checks_exit_code shown
```

[入門編/にゅうもんへん]では、`unwrap` よりも `match` と `unwrap_or` を[優先/ゆうせん]する。[値/あたい]がない[場合/ばあい]の[処理/しょり]を[先/さき]に[決/き]めておくと、[後/あと]から[機能/きのう]を[追加/ついか]しやすい。
