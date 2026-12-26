# memo_call で参照する証明の識別

同じ式の同じ要求には同じキーを用いる。式、関数、型、処理対象の本体、モジュールの fingerprint、effect、型引数の個数、証明の形式のいずれかが異なるとき、比較の順序によらずキーは一致しない。

neplg2:test
```neplg2
#entry main
#target core
#indent 4
#import "core/math" as *
#import "core/traits/eq" as *
#import "neplg2/core/codegen/memo_call_backend_private_cache_proof_gate" as *
#import "neplg2/core/codegen/memo_call_backend_request" as *
#import "neplg2/core/hir/hir" as *
#import "neplg2/core/resolve/name_resolver" as *
#import "neplg2/core/ty/effect" as *
#import "neplg2/core/ty/ty" as *

fn key %fn i32 SelfhostMemoCallBackendPrivateCacheProofKey \change:
    let occurrence SelfhostHirExprId (if eq change 1 10 1)
    let source SelfhostDefId (if eq change 2 20 2)
    let ty SelfhostTypeId (if eq change 3 30 3)
    let root SelfhostHirExprId (if eq change 4 40 4)
    let fingerprint if eq change 5 50 5
    let request_kind SelfhostMemoCallBackendRequestKind::MemoCall
    let source_effect if eq change 6 SelfhostEffectKind::ExternalIo SelfhostEffectKind::Pure
    let count if eq change 7 7 0
    let proof_kind SelfhostMemoCallBackendPrivateCacheProofKind::RequestOccurrenceGateEvidence
    let version if eq change 8 8 1
    SelfhostMemoCallBackendPrivateCacheProofKey occurrence source ty root fingerprint request_kind source_effect count proof_kind version

fn main %fn void i32 \void:
    let first key 0
    let mut valid eq first (key 0)
    let mut i 1
    while and valid le i 8:
        do:
            let other key i
            set valid and (not eq first other) (not eq other first)
            set i add i 1
    if valid 0 1
```
