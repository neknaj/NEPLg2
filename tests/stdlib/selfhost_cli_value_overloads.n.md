# セルフホスト版 CLI の引数の型

## 同じ文字列を戻り型に従ってコンパイル対象、出力形式、出力形式の集合に変換する

neplg2:test
ret: 4
```neplg2
#entry main
#target core
#no_prelude
#import "core/math" as *
#import "core/result" as *
#import "core/test" as *
#import "neplg2/cli/args/classify" as *
#import "neplg2/cli/args" as *
#import "neplg2/core/options" as *

fn main %fn void i32 \void:
    let text "wasm"
    let target %Result SelfhostCliTarget SelfhostCliErrorKind parse text
    let format %Result SelfhostCliEmit SelfhostCliErrorKind parse text
    let formats %Result SelfhostCliEmitSet SelfhostCliErrorKind parse text
    let profile %Result SelfhostCliProfile SelfhostCliErrorKind parse "release"
    assert_eq SelfhostCompileTarget::Wasm convert unwrap_ok target
    assert selfhost_cli_emit_is_wasm unwrap_ok format
    let selected unwrap_ok formats
    assert selfhost_cli_emit_is_wasm selected
    assert not selfhost_cli_emit_set_has_llvm selected
    let expanded insert selected SelfhostCliEmit::Wat
    let extended unwrap_ok insert expanded "llvm"
    assert selfhost_cli_emit_is_wasm extended
    assert selfhost_cli_emit_set_has_wat extended
    assert selfhost_cli_emit_set_has_llvm extended
    assert_eq SelfhostBuildProfile::Release convert unwrap_ok profile
    4
```

## 各オプションの許容値と照合失敗時の診断を区別する

neplg2:test
ret: 3
```neplg2
#entry main
#target core
#no_prelude
#import "core/result" as *
#import "core/test" as *
#import "neplg2/cli/args" as *
#import "neplg2/cli/args/classify" as *

fn main %fn void i32 \void:
    match unwrap_err %Result SelfhostCliTarget SelfhostCliErrorKind parse "release":
        SelfhostCliErrorKind::InvalidTarget:
            unit
        _:
            assert false
    match unwrap_err %Result SelfhostCliProfile SelfhostCliErrorKind parse "wasm":
        SelfhostCliErrorKind::InvalidProfile:
            unit
        _:
            assert false
    let part %Result SelfhostCliEmit SelfhostCliErrorKind parse "wasm,llvm"
    let list %Result SelfhostCliEmitSet SelfhostCliErrorKind parse "wasm,llvm,wasm"
    assert selfhost_cli_error_is_invalid_emit unwrap_err part
    let selected unwrap_ok list
    assert selfhost_cli_emit_is_wasm selected
    assert selfhost_cli_emit_set_has_llvm selected
    assert selfhost_cli_error_is_invalid_emit unwrap_err insert selected "wasm,llvm"
    let empty %Result SelfhostCliEmitSet SelfhostCliErrorKind parse "wasm,,llvm"
    assert selfhost_cli_error_is_invalid_emit unwrap_err empty
    assert is_err parse_if_eq "llvm" "wasm" SelfhostCliTarget::Wasm
    assert is_err parse_if_eq "llvm" "wasm" SelfhostCliEmit::Wasm
    assert is_err parse_if_eq "release" "debug" SelfhostCliProfile::Debug
    3
```

## 戻り型を特定できない呼び出しでは曖昧性を診断する

neplg2:test[compile_fail]
diag_code: type.overload.ambiguous
```neplg2
#entry main
#target core
#no_prelude
#import "neplg2/cli/args/classify" as *

fn main %fn void i32 \void:
    let _ parse "wasm"
    0
```
