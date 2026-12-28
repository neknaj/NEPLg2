# 処理結果と診断列の変換

## 期待型による変換先の指定

期待型が `Outcome` なら診断列を保持し、`Result` なら診断列を解放する。配列を成功値と失敗の原因の両方に用いる。成否の判定時には処理結果を借用し、最後に配列を一度だけ解放する。

neplg2:test
case: outcome_result_transfer
ret: 37
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/diag/error" as *
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "core/result" as *
#import "core/option" as *
#import "core/test" as *

fn main %impure fn void i32 \void:
    let values unwrap_ok v::filled 2 37
    let initial %Result Vec i32 str Result::Ok values
    assert is_ok &initial
    assert_eq false is_err &initial
    let plain %Result Vec i32 str convert initial
    let wrapped %Outcome Vec i32 str convert plain
    let tagged with_diags wrapped diags_one diag_warn "kept"
    let carried %Outcome Vec i32 str convert tagged
    assert is_ok &carried
    assert_eq false is_err &carried
    let recovered %Result Vec i32 str convert carried
    let failed %Result i32 Vec i32 Result::Err unwrap_ok recovered
    assert is_err &failed
    assert_eq false is_ok &failed
    let annotated %Outcome i32 Vec i32 convert failed
    assert is_err &annotated
    assert_eq false is_ok &annotated
    let cause %Result i32 Vec i32 convert annotated
    let data unwrap_err cause
    assert_eq 2 v::len &data
    let answer unwrap v::get &data 1
    v::free data
    answer
```

## 処理の成否と診断列の所有権

借用した `Outcome` から処理結果を複製した後も、所有者は診断列を取得できる。診断の重大度が変わっても処理の成否は変わらない。

neplg2:test
case: outcome_status_and_diagnostics
ret: 19
```neplg2
#entry main
#target core
#no_prelude
#import "core/result" as *
#import "alloc/diag/error" as *
#import "core/math" as *
#import "core/test" as *

fn main %impure fn void i32 \void:
    let success %Outcome i32 str outcome_ok 19
    let warned with_diags success diags_one diag_warn "old"
    let annotated with_diags warned diags_one diag_error StdErrorKind::ParseError "new"
    let retained %Outcome i32 str annotated |> convert
    assert is_ok &retained
    assert not is_err &retained
    let copy %Result i32 str convert &retained
    assert is_ok copy
    assert not is_err copy
    let diagnostics diags_or_empty retained
    assert_eq 1 diags_len &diagnostics
    assert diags_has_errors diagnostics
    let failure %Outcome i32 str outcome_err "reason"
    assert is_err &failure
    let cause %Result i32 str convert &failure
    assert_eq "reason" unwrap_err cause
    assert is_err cause
    assert not has_errors failure
    let with_error %Outcome i32 str outcome_ok 2
    assert has_errors with_diags with_error diags_one diag_error StdErrorKind::IoError "bad"
    let accepted %Outcome i32 str outcome_ok 3
    assert is_ok with_diags accepted diags_one diag_warn "warn"
    let rejected %Outcome i32 str outcome_err "failed"
    assert is_err with_diags rejected diags_one diag_warn "warn"
    unwrap_ok copy
```

## 変換先の曖昧性

同じ引数から `Result` と `Outcome` の両方を生成できる。変換先を推論できない場合は、候補の曖昧性を診断する。

neplg2:test[compile_fail]
diag_code: type.overload.ambiguous
```neplg2
#entry main
#target core
#no_prelude
#import "core/result" as *
#import "alloc/diag/error" as *

fn main %fn void i32 \void:
    let input %Result i32 str Result::Ok 1
    let unknown convert input
    0
```

## 変換後の所有者の再利用

`Outcome` を消費して `Result` へ変換した後に、同じ入力から診断列を取り出す操作を拒否する。

neplg2:test[compile_fail]
diag_code: resource.cell.moved
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/diag/error" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let initial %Outcome i32 str outcome_ok 2
    let tagged with_diags initial diags_one diag_warn "single owner"
    let value %Result i32 str convert tagged
    diags_free diags_or_empty tagged
    unwrap_ok value
```

## 借用した結果の複製制約

`Vec i32` は `Copy` を実装しないため、配列を成功値とする結果を借用から複製する操作を拒否する。

neplg2:test[compile_fail]
diag_code: type.trait_bound.unsatisfied
```neplg2
#entry main
#target core
#no_prelude
#import "core/result" as *
#import "alloc/diag/error" as *
#import "alloc/collections/vec" as { Vec }

fn duplicate %fn &Outcome Vec i32 i32 Result Vec i32 i32 \input:
    convert input

fn main %fn void i32 \void:
    0
```
