# private effect の検査で生じるエラーの等値比較

Resource IR の検査では、原因を表すエラーを後続の段階でも保持する。付随する添字、確保失敗の種別、検査の段階、escape state を個別に照合する。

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
#import "neplg2/core/check/module/memo_trait_operation_private_effect_no_escape_gate" as *
#import "neplg2/core/check/module/memo_trait_operation_private_effect_mask_evidence" as *
#import "neplg2/core/check/module/memo_trait_operation_private_effect_resource_no_escape_producer" as *
#import "neplg2/core/check/module/memo_trait_operation_private_effect_resource_no_escape_materializer" as *
#import "neplg2/core/check/module/memo_trait_operation_private_effect_resource_no_escape_traversal_collector" as *
#import "neplg2/core/check/module/memo_trait_operation_private_effect_resource_graph_input_scanner" as *
#import "neplg2/core/check/module/memo_trait_operation_private_effect_slot_coverage_producer" as *

fn nested %fn SelfhostMemoTraitOperationPrivateEffectResourceNoEscapeProducerErrorKind SelfhostPrivateEffectResourceGraphInputScannerErrorKind \error:
    let observation SelfhostMemoTraitOperationPrivateEffectResourceNoEscapeMaterializerErrorKind::ObservationTableRejected error
    let traversal SelfhostPrivateEffectResourceGraphTraversalCollectorErrorKind::OutputTraversalTableRejected observation
    SelfhostPrivateEffectResourceGraphInputScannerErrorKind::OutputCollectorInputRejected traversal

fn proof %fn SelfhostMemoTraitOperationPrivateEffectNoEscapeGateErrorKind SelfhostMemoTraitOperationPrivateEffectSlotCoverageProducerErrorKind \error:
    let mask SelfhostMemoTraitOperationPrivateEffectMaskEvidenceErrorKind::ProofLookupRejected error
    SelfhostMemoTraitOperationPrivateEffectSlotCoverageProducerErrorKind::MaskEvidenceRejected mask

fn main %fn void i32 \void:
    let missing nested SelfhostMemoTraitOperationPrivateEffectResourceNoEscapeProducerErrorKind::ResourceRecordReadFailed 100000
    let duplicate nested SelfhostMemoTraitOperationPrivateEffectResourceNoEscapeProducerErrorKind::ResourceRecordDuplicate
    assert ne missing duplicate
    assert ne duplicate missing
    assert eq missing nested SelfhostMemoTraitOperationPrivateEffectResourceNoEscapeProducerErrorKind::ResourceRecordReadFailed 100000
    assert ne missing nested SelfhostMemoTraitOperationPrivateEffectResourceNoEscapeProducerErrorKind::ResourceRecordReadFailed 100001
    let allocation SelfhostMemoTraitOperationPrivateEffectNoEscapeGateErrorKind::ProofRecordPushFailed StdErrorKind::OutOfMemory
    let other SelfhostMemoTraitOperationPrivateEffectNoEscapeGateErrorKind::ProofRecordPushFailed StdErrorKind::Other
    let table SelfhostMemoTraitOperationPrivateEffectNoEscapeGateErrorKind::OutputTableAllocFailed StdErrorKind::OutOfMemory
    assert ne proof allocation proof other
    assert ne proof allocation proof table
    assert eq proof allocation proof allocation
    let rejected nested SelfhostMemoTraitOperationPrivateEffectResourceNoEscapeProducerErrorKind::OutputProofTableRejected allocation
    assert ne rejected nested SelfhostMemoTraitOperationPrivateEffectResourceNoEscapeProducerErrorKind::OutputProofTableRejected other
    assert ne rejected nested SelfhostMemoTraitOperationPrivateEffectResourceNoEscapeProducerErrorKind::OutputProofTableRejected table
    let escape SelfhostPrivateEffectResourceGraphInputScannerErrorKind::EscapeNotApplicable SelfhostEffectEscapeState::MayEscape
    assert eq escape escape
    assert ne escape SelfhostPrivateEffectResourceGraphInputScannerErrorKind::EscapeNotApplicable SelfhostEffectEscapeState::NoEscapeProven
    0
```
