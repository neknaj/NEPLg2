# 操作の証明結果の統合

構造体のフィールドとメソッド本体の検査では、証明結果を `Impure`、`Unknown`、`Missing`、`Proven` の優先順で統合する。列挙型の宣言順では `Impure` が `Unknown` に先行するため、全 16 組を個別に照合する。

neplg2:test
exit_code: 0
```neplg2
#target core
#entry main
#no_prelude
#import "core/result" as *
#import "core/test" as *
#import "core/traits/eq" as *
#import "neplg2/core/ty/ty/memo_trait_producer" as *
#import "neplg2/core/ty/ty/memo_trait_operation_evidence" as *

fn main %fn void i32 \void:
    let proven SelfhostMemoTraitAggregateProofStatus::Proven
    let missing SelfhostMemoTraitAggregateProofStatus::Missing
    let unknown SelfhostMemoTraitAggregateProofStatus::Unknown
    let impure SelfhostMemoTraitAggregateProofStatus::Impure
    assert eq proven merge proven proven
    assert eq missing merge proven missing
    assert eq unknown merge proven unknown
    assert eq impure merge proven impure
    assert eq missing merge missing proven
    assert eq missing merge missing missing
    assert eq unknown merge missing unknown
    assert eq impure merge missing impure
    assert eq unknown merge unknown proven
    assert eq unknown merge unknown missing
    assert eq unknown merge unknown unknown
    assert eq impure merge unknown impure
    assert eq impure merge impure proven
    assert eq impure merge impure missing
    assert eq impure merge impure unknown
    assert eq impure merge impure impure
    assert ne proven missing
    assert ne proven unknown
    assert ne proven impure
    assert ne missing unknown
    assert ne missing impure
    assert ne unknown impure
    let copy_op SelfhostMemoTraitOperationEvidenceKind::Copy
    let drop_op SelfhostMemoTraitOperationEvidenceKind::Drop
    let eq_op SelfhostMemoTraitOperationEvidenceKind::Eq
    let hash_op SelfhostMemoTraitOperationEvidenceKind::Hash
    assert ne copy_op drop_op
    assert ne copy_op eq_op
    assert ne copy_op hash_op
    assert ne drop_op eq_op
    assert ne drop_op hash_op
    assert ne eq_op hash_op
    assert eq copy_op copy_op
    assert eq drop_op drop_op
    assert eq eq_op eq_op
    assert eq hash_op hash_op
    let oom SelfhostMemoTraitOperationEvidenceErrorKind::RecordPushFailed StdErrorKind::OutOfMemory
    let other SelfhostMemoTraitOperationEvidenceErrorKind::RecordPushFailed StdErrorKind::Other
    assert eq oom oom
    assert ne oom other
    assert ne oom SelfhostMemoTraitOperationEvidenceErrorKind::RecordMissing
    assert ne SelfhostMemoTraitOperationEvidenceErrorKind::RecordMissing SelfhostMemoTraitOperationEvidenceErrorKind::DuplicateRecord
    0
```
