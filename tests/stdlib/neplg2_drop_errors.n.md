# Drop の検査で生じるエラーの等値比較

エラーの種類と付随する値を個別に照合する。`RecordReadFailed 100000` と `RecordDuplicate` は、種別の番号に 100,000 を乗じて添字を足す方式で同じ整数となる。ここでは六段階の検査を経て伝播した両者を識別する。

neplg2:test
exit_code: 0
```neplg2
#target core
#entry main
#no_prelude
#import "core/result" as *
#import "core/test" as *
#import "core/traits/eq" as *
#import "neplg2/core/ty/effect" as *
#import "neplg2/core/check/module/memo_trait_operation_drop_impl_resolver" as *
#import "neplg2/core/check/module/memo_trait_operation_drop_no_escape_gate" as *
#import "neplg2/core/check/module/memo_trait_operation_drop_resource_no_escape_producer" as *
#import "neplg2/core/check/module/memo_trait_operation_drop_resource_no_escape_materializer" as *
#import "neplg2/core/check/module/memo_trait_operation_drop_resource_no_escape_traversal_collector" as *
#import "neplg2/core/check/module/memo_trait_operation_drop_resource_graph_input_scanner" as *

fn nested %fn SelfhostMemoTraitOperationDropImplResolverErrorKind SelfhostDropResourceGraphInputScannerErrorKind \error:
    let gate SelfhostMemoTraitOperationDropNoEscapeGateErrorKind::OutputTableRejected error
    let proof SelfhostMemoTraitOperationDropResourceNoEscapeProducerErrorKind::OutputProofTableRejected gate
    let observation SelfhostMemoTraitOperationDropResourceNoEscapeMaterializerErrorKind::ObservationTableRejected proof
    let traversal SelfhostDropResourceGraphTraversalCollectorErrorKind::OutputTraversalTableRejected observation
    SelfhostDropResourceGraphInputScannerErrorKind::OutputCollectorInputRejected traversal

fn main %fn void i32 \void:
    let missing nested SelfhostMemoTraitOperationDropImplResolverErrorKind::RecordReadFailed 100000
    let duplicate nested SelfhostMemoTraitOperationDropImplResolverErrorKind::RecordDuplicate
    assert ne missing duplicate
    assert ne duplicate missing
    assert eq missing nested SelfhostMemoTraitOperationDropImplResolverErrorKind::RecordReadFailed 100000
    assert ne missing nested SelfhostMemoTraitOperationDropImplResolverErrorKind::RecordReadFailed 100001
    let allocation nested SelfhostMemoTraitOperationDropImplResolverErrorKind::RecordPushFailed StdErrorKind::OutOfMemory
    assert ne allocation nested SelfhostMemoTraitOperationDropImplResolverErrorKind::RecordPushFailed StdErrorKind::Other
    assert ne allocation nested SelfhostMemoTraitOperationDropImplResolverErrorKind::TableAllocFailed StdErrorKind::OutOfMemory
    let io SelfhostDropResourceGraphInputScannerErrorKind::EffectNotInternalAlloc SelfhostEffectKind::ExternalIo
    assert eq io io
    assert ne io SelfhostDropResourceGraphInputScannerErrorKind::EffectNotInternalAlloc SelfhostEffectKind::Pure
    0
```
