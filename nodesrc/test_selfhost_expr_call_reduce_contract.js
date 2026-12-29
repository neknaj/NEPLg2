#!/usr/bin/env node
"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const {
    CHECK_EXPR_FACADE,
    CHECK_EXPR_SPLIT_FILES,
    readCheckExprSource,
    readRepoFile,
} = require("./selfhost_check_expr_sources");

const repoRoot = path.resolve(__dirname, "..");
const source = readCheckExprSource(repoRoot);
const implementation = source
    .split("\n")
    .filter((line) => !line.startsWith("//:"))
    .join("\n");
assert.doesNotMatch(implementation, /\bselfhost_token_lexeme\b/, "expression lookup must preserve allocation errors");
const moduleChecker = readRepoFile(repoRoot, "stdlib/neplg2/core/check/module.nepl")
    + "\n"
    + readRepoFile(repoRoot, "stdlib/neplg2/core/check/module/orchestrate.nepl");
const parserPrefix = readRepoFile(repoRoot, "stdlib/neplg2/core/syntax/ast/prefix_expr.nepl")
    + "\n"
    + readRepoFile(repoRoot, "stdlib/neplg2/core/syntax/parser/body_segmenter.nepl");
const bodyLine = readRepoFile(repoRoot, "stdlib/neplg2/core/check/expr/body_line.nepl");
const argumentPayload = readRepoFile(repoRoot, "stdlib/neplg2/core/check/expr/argument_payload.nepl");
const literalPayload = readRepoFile(repoRoot, "stdlib/neplg2/core/check/expr/literal_payload.nepl");
const evidence = readRepoFile(repoRoot, "stdlib/neplg2/core/check/expr/argument_evidence.nepl");
const pipeCandidatesStart = implementation.indexOf("fn select_with_first_argument ");
assert.notEqual(pipeCandidatesStart, -1, "pipe candidate reducer function must exist");
const pipeCandidatesEnd = implementation.indexOf("struct PipeStage:", pipeCandidatesStart);
assert.notEqual(pipeCandidatesEnd, -1, "pipe argument reducer must precede the stage representation");
const pipeCandidates = implementation.slice(pipeCandidatesStart, pipeCandidatesEnd);

function assertLiteralPayloadDoc(name, requiredParts, count = 1) {
    const declarations = [...literalPayload.matchAll(new RegExp(`^(?:pub )?fn ${name} `, "gm"))];
    assert.equal(declarations.length, count, `${name} must have ${count} documented declaration(s)`);
    for (const { index } of declarations) {
        const preceding = literalPayload.slice(0, index).trimEnd().split(/\r?\n/);
        let start = preceding.length;
        while (start && preceding[start - 1].startsWith("//:")) --start;
        const doc = preceding.slice(start).join("\n");
        assert.match(doc, new RegExp(`^//: ${name}(?=:|$)`, "m"));
        for (const part of requiredParts) {
            assert.ok(doc.includes(part), `${name} doc comment must include ${part}`);
        }
    }
}

function assertArgumentPayloadDoc(name, declarationKind, requiredParts) {
    const marker = `//: ${name}:`;
    const markerIndex = argumentPayload.indexOf(marker);
    assert.notEqual(markerIndex, -1, `${name} must have a named doc comment`);
    const declIndex = argumentPayload.indexOf(`${declarationKind} ${name}`, markerIndex);
    assert.notEqual(declIndex, -1, `${name} doc comment must be immediately before ${declarationKind}`);
    const doc = argumentPayload.slice(markerIndex, declIndex);
    for (const part of requiredParts) {
        assert.ok(doc.includes(part), `${name} doc comment must include ${part}`);
    }
}

function assertContainsInOrder(text, parts, message) {
    let cursor = 0;
    for (const part of parts) {
        const next = text.indexOf(part, cursor);
        assert.notEqual(next, -1, `${message}: missing ${part}`);
        cursor = next + part.length;
    }
}

for (const relPath of CHECK_EXPR_SPLIT_FILES) {
    const importPath = relPath
        .replace(/^stdlib\/neplg2\/core\/check\/expr\//, "./expr/")
        .replace(/\.nepl$/, "");
    assert.match(
        readRepoFile(repoRoot, CHECK_EXPR_FACADE),
        new RegExp(`^pub #import "${importPath.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}" as \\*$`, "m"),
        `${CHECK_EXPR_FACADE} must re-export ${importPath}`,
    );
}

assert.match(
    source,
    /pub struct SelfhostTypeExpectation:[\s\S]*expected_type %SelfhostTypeId[\s\S]*source %SelfhostTypeExpectationSource[\s\S]*span %SelfhostSourceSpan/,
    "expected type must preserve type id, source, and span together",
);
assert.match(
    source,
    /pub enum SelfhostTypeExpectationSource:[\s\S]*ExplicitAscription[\s\S]*BlockResult[\s\S]*BlockSequenceDiscardedExpression[\s\S]*OuterConsumerArgument/,
    "expected type source must distinguish explicit ascription, block result, discarded block-sequence expressions, and outer call arguments",
);
assert.match(
    source,
    /pub enum SelfhostGenericInferenceState:[\s\S]*NoneRequired[\s\S]*Unique[\s\S]*EvidenceMissing[\s\S]*Conflict[\s\S]*Unsupported/,
    "generic inference must use an explicit enum instead of an ambiguous optional type",
);
assert.match(
    source,
    /pub enum SelfhostOverloadCandidateRejectionKind:[\s\S]*NotFunction[\s\S]*ArityMismatch[\s\S]*ExpectedResult[\s\S]*UnsupportedGeneric[\s\S]*UnsupportedTraitBound/,
    "overload candidate rejection reasons must remain typed",
);
assert.match(
    source,
    /pub struct SelfhostCallableSignature:[\s\S]*def_id %SelfhostDefId[\s\S]*callable_type %SelfhostTypeId[\s\S]*effect %SelfhostEffectKind[\s\S]*generic_state %SelfhostGenericInferenceState[\s\S]*span %SelfhostSourceSpan/,
    "callable candidate collection must preserve DefId-linked signature evidence",
);
assert.match(
    source,
    /pub struct SelfhostCallableCandidate:[\s\S]*name %str[\s\S]*def_id %SelfhostDefId[\s\S]*callable_type %SelfhostTypeId[\s\S]*effect %SelfhostEffectKind[\s\S]*generic_state %SelfhostGenericInferenceState[\s\S]*span %SelfhostSourceSpan/,
    "call reducer candidates must preserve DefId evidence for later HIR function value identity lowering",
);
assert.match(
    source,
    /pub struct SelfhostTrailingBlockArgument:[\s\S]*body %SelfhostSyntaxRange[\s\S]*span %SelfhostSourceSpan/,
    "trailing block arguments must be represented as body-envelope evidence instead of prefix items",
);
assert.match(
    source,
    /pub struct SelfhostCallableSignatureTable:[\s\S]*entries %Vec SelfhostCallableSignature/,
    "callable candidate collection must use an explicit signature table boundary",
);
assert.match(
    source,
    /pub struct SelfhostValueTypeEvidence:[\s\S]*def_id %SelfhostDefId[\s\S]*value_type %SelfhostTypeId[\s\S]*span %SelfhostSourceSpan[\s\S]*pub struct SelfhostValueTypeEvidenceTable:[\s\S]*entries %Vec SelfhostValueTypeEvidence/,
    "named value arguments must use an explicit DefId-linked value type evidence table",
);
assert.match(
    source,
    /pub fn selfhost_value_type_evidence_table_find %fn &SelfhostValueTypeEvidenceTable fn SelfhostDefId Option SelfhostValueTypeEvidence/,
    "value type evidence lookup must be keyed by DefId instead of raw source spelling",
);
assert.match(
    source,
    /pub enum SelfhostCallableCandidateCollectErrorKind:[\s\S]*EmptyPrefix[\s\S]*PrefixBuildFailed[\s\S]*UnsupportedHead[\s\S]*HeadTokenOutOfBounds[\s\S]*PendingBinding[\s\S]*MissingSignature[\s\S]*OutOfMemory/,
    "callable candidate collection errors must fail closed with typed causes",
);
assert.match(
    source,
    /pub fn collect_candidates %impure fn str impure fn &Vec SelfhostToken impure fn &SelfhostExprPrefixList impure fn &SelfhostNameScope impure fn &SelfhostCallableSignatureTable Result Vec SelfhostCallableCandidate SelfhostCallableCandidateCollectError/,
    "callable candidate collection must expose a scope-and-signature-table boundary",
);
assert.match(
    source,
    /pub fn collect_candidates %impure fn str impure fn &Vec SelfhostToken impure fn SelfhostExprPrefixItem impure fn &SelfhostNameScope impure fn &SelfhostCallableSignatureTable impure fn SelfhostCandidatePosition Result Vec SelfhostCallableCandidate SelfhostCallableCandidateCollectError/,
    "nested named call arguments must collect candidates from their own head item instead of rebuilding a top-level prefix",
);
assert.match(
    source,
    /fn collect_candidates[\s\S]*v::get tokens head\.token_index[\s\S]*selfhost_name_scope_find scope token\.span source/,
    "the candidate lookup must compare the identifier range without allocating a substring",
);
assert.match(
    source,
    /selfhost_name_scope_get scope SelfhostDefId idx[\s\S]*string::eq binding\.name name[\s\S]*eq binding\.kind SelfhostDefKind::Function[\s\S]*selfhost_callable_candidates_push_binding out binding signatures/,
    "callable candidate collection must scan all same-name function bindings instead of latest-only lookup",
);
assert.match(
    source,
    /fn collect_candidates[\s\S]*selfhost_name_scope_find scope token\.span source[\s\S]*eq latest\.kind SelfhostDefKind::Function[\s\S]*selfhost_callable_candidates_collect_scope_loop latest\.name scope signatures[\s\S]*match latest\.def_id:[\s\S]*selfhost_callable_signature_table_find signatures id[\s\S]*selfhost_callable_candidates_push_signature v::empty latest\.name signature latest\.span[\s\S]*search_functions position latest\.kind[\s\S]*selfhost_callable_candidates_collect_scope_loop latest\.name scope signatures/,
    "a local callable takes precedence and a non-callable operand keeps its value binding",
);
assertContainsInOrder(procedure("selfhost_callable_candidates_push_binding"), [
    "match binding.def_id:",
    "Option::Some def_id:",
    "selfhost_callable_signature_table_find_loop signatures def_id site",
    "SelfhostSignatureVisibility::Hidden: Result::Ok out",
    "selfhost_callable_candidates_push_signature out binding.name signature binding.span",
    "match site:",
    "Option::Some _: Result::Ok out",
    "Option::None:",
    "SelfhostCallableCandidateCollectErrorKind::MissingSignature binding.span",
], "candidate collection must use the binding identity and skip only inapplicable specializations or hidden signatures");
assertContainsInOrder(procedure("selfhost_callable_signature_table_find_loop"), [
    "and eq signature.def_id def_id same_use signature site",
    "some signature",
], "a specialization must match both the definition and the use site");
assertContainsInOrder(procedure("same_use"), [
    "Option::None: is_none site",
    "SignatureOrigin::Application span:",
    "Option::None: false",
    "Option::Some name: eq span name",
    "_: is_none site",
], "ordinary references and different explicit type applications must never share a specialized signature");
assert.match(
    source,
    /selfhost_callable_candidate_new name signature\.def_id signature\.callable_type signature\.effect signature\.generic_state signature\.span/,
    "callable candidate collection must build reducer candidates from signature records without dropping DefId evidence",
);
assert.match(
    source,
    /pub enum SelfhostCallReduceErrorKind:[\s\S]*PartialApplicationRejected[\s\S]*ArgumentTypeMismatch[\s\S]*ArgumentAscriptionProjectionFailed[\s\S]*ArgumentAscriptionExpectedTypeConflict[\s\S]*ArgumentNamedValueUnresolved[\s\S]*ArgumentNamedValuePendingBinding[\s\S]*ArgumentNamedValueUnsupportedBinding[\s\S]*ArgumentNamedValueEvidenceMissing[\s\S]*UnsupportedArgumentExpression[\s\S]*OverloadAmbiguous[\s\S]*GenericInferenceEvidenceMissing[\s\S]*GenericInferenceConflict[\s\S]*ExpectedTypeMismatch[\s\S]*CheckedTreeBuildInvalidOperation/,
    "call reduction errors must distinguish partial application, argument type, argument ascription, named value evidence, unsupported argument expression, overload, generic, expectation, and checked-tree build failures",
);
assert.match(
    source,
    /pub enum SelfhostCallReduceErrorKind:[\s\S]*ArgumentNestedCandidatePendingBinding[\s\S]*ArgumentNestedCandidateMissingSignature[\s\S]*ArgumentNestedCandidateHeadTokenOutOfBounds[\s\S]*ArgumentNestedCandidateOutOfMemory[\s\S]*ArgumentNestedCandidateInternalInvariant/,
    "nested named call candidate collection failures must remain typed at the call-reduction boundary",
);
assert.match(
    source,
    /pub enum SelfhostCallReduceErrorKind:[\s\S]*TrailingBlockBodySegmentFailed[\s\S]*TrailingBlockBodyEmpty[\s\S]*TrailingBlockBodyMultipleSegments[\s\S]*TrailingBlockBodyNestedBlockUnsupported[\s\S]*TrailingBlockBodyPrefixBuildFailed[\s\S]*TrailingBlockBodyCandidateCollectFailed[\s\S]*TrailingBlockBodyUnitTypeMissing[\s\S]*UnexpectedTrailingBlockArgument[\s\S]*UnsupportedArgumentExpression/,
    "trailing block argument body failures must stay typed instead of collapsing into partial application or generic unsupported argument errors",
);
assert.match(
    source,
    /pub enum SelfhostCallReduceErrorKind:[\s\S]*PipeMissingLeftOperand[\s\S]*PipeMissingRightTarget[\s\S]*PipeUnsupportedMultiple[\s\S]*PipeRightTargetUnsupported[\s\S]*PipeTargetPendingBinding[\s\S]*PipeTargetMissingSignature[\s\S]*PipeTargetHeadTokenOutOfBounds[\s\S]*PipeTargetOutOfMemory[\s\S]*PipeTargetInternalInvariant[\s\S]*PipeTargetUnresolved[\s\S]*PipeTargetAmbiguous[\s\S]*PipeTargetNoApplicableCandidate[\s\S]*PipeTargetAscriptionProjectionFailed[\s\S]*PipeTargetAscriptionTypeMismatch[\s\S]*PipeTargetRequiresInput[\s\S]*PipeLeftSegmentNotSingleValue/,
    "pipe reduction failures must remain typed instead of collapsing into generic unsupported-expression or overload errors",
);
assert.match(
    source,
    /# check\/expr\/block_body[\s\S]*pub struct SelfhostBlockBodyResultInput:[\s\S]*prefix %SelfhostExprPrefixList[\s\S]*candidates %Vec SelfhostCallableCandidate[\s\S]*span %SelfhostSourceSpan/,
    "trailing block body checking must own a prefix list and candidate list boundary before recursive reduction",
);
assert.match(
    source,
    /selfhost_body_segment_list_from_envelope tokens block_arg\.body[\s\S]*selfhost_block_body_result_from_segment_list tokens source scope signatures segments block_arg\.span/,
    "trailing block body checking must segment the nested body envelope before building prefix input",
);
assert.match(
    source,
    /selfhost_body_segment_list_len &segments[\s\S]*SelfhostBlockBodyResultErrorKind::EmptyBody[\s\S]*SelfhostBlockBodyResultErrorKind::MultipleSegments[\s\S]*selfhost_body_segment_list_get &segments 0/,
    "single trailing block body input API must classify empty and multi-segment bodies before building a single reducer input",
);
assert.match(
    source,
    /SelfhostBodySegmentKind::ExpressionLine:[\s\S]*selfhost_block_body_result_from_expression_segment tokens source scope signatures segment[\s\S]*SelfhostBodySegmentKind::BlockIntro:[\s\S]*SelfhostBlockBodyResultErrorKind::NestedBlockUnsupported/,
    "legacy single block-body input API must keep rejecting nested BlockIntro instead of flattening it",
);
assert.match(
    source,
    /selfhost_expr_prefix_list_from_syntax_range tokens segment\.head[\s\S]*collect_candidates source tokens &prefix scope signatures/,
    "trailing block body checking must build candidates from the nested expression head through scope and signatures",
);
assert.match(
    source,
    /# check\/expr\/argument_payload[\s\S]*pub struct SelfhostCheckedValueIdentity:[\s\S]*name %str[\s\S]*def_id %SelfhostDefId[\s\S]*kind %SelfhostDefKind[\s\S]*pub enum SelfhostCheckedArgumentKind:[\s\S]*UnitValue[\s\S]*BoolLiteral %bool[\s\S]*I32Literal %i32[\s\S]*I64Literal %i64[\s\S]*F32Literal %f32[\s\S]*CharLiteral %char[\s\S]*StrLiteral %str[\s\S]*NamedValue %SelfhostCheckedValueIdentity[\s\S]*TypedExpression[\s\S]*FunctionValue %SelfhostCallableCandidate[\s\S]*CheckedExpr %SelfhostCheckedExprId[\s\S]*NestedDirectCall %SelfhostCallableCandidate[\s\S]*BlockResult[\s\S]*pub struct SelfhostCheckedArgument:[\s\S]*kind %SelfhostCheckedArgumentKind[\s\S]*start_index %i32[\s\S]*next_index %i32[\s\S]*value_type %SelfhostTypeId[\s\S]*span %SelfhostSourceSpan/,
    "checked argument payload must preserve literal value, function value, checked tree expression ids, nested call, block-result, range, type, and span evidence",
);
assert.match(
    source,
    /# check\/expr\/checked_tree_id[\s\S]*pub struct SelfhostCheckedExprId:[\s\S]*index %i32[\s\S]*pub enum SelfhostCheckedArgumentRange:[\s\S]*Empty[\s\S]*Range %SelfhostCheckedArgumentRangeItems[\s\S]*pub enum SelfhostCheckedTreeRangeBuildError:[\s\S]*NegativeFirst[\s\S]*NegativeCount[\s\S]*NonCanonicalEmpty[\s\S]*EndOverflow[\s\S]*OutOfBounds/,
    "checked tree ids and argument ranges must use typed ids, typed ranges, and typed build errors instead of sentinel values",
);
assert.match(
    source,
    /# check\/expr\/checked_tree_id[\s\S]*pub struct SelfhostCheckedExprRangeItems:[\s\S]*first_expr %i32[\s\S]*expr_count %i32[\s\S]*pub enum SelfhostCheckedExprRange:[\s\S]*Empty[\s\S]*Range %SelfhostCheckedExprRangeItems[\s\S]*pub fn selfhost_checked_expr_range_new_bounded_result[\s\S]*pub fn selfhost_checked_expr_range_count/,
    "checked tree ids must include typed expression-id ranges for block sequence roots",
);
assert.doesNotMatch(
    source,
    /pub fn selfhost_checked_(?:expr_id|argument_range)_new_unchecked\b/,
    "checked tree unchecked id/range constructors must not be public API",
);
assert.match(
    source,
    /# check\/expr\/checked_tree[\s\S]*pub struct SelfhostCheckedDirectCall:[\s\S]*candidate %SelfhostCallableCandidate[\s\S]*arguments %SelfhostCheckedArgumentRange[\s\S]*pub enum SelfhostCheckedExprNodeKind:[\s\S]*DirectCall %SelfhostCheckedDirectCall[\s\S]*BlockResult %SelfhostCheckedExprId[\s\S]*BlockSequence %SelfhostCheckedExprRange[\s\S]*pub struct SelfhostCheckedExprTree:[\s\S]*nodes %Vec SelfhostCheckedExprNode[\s\S]*arguments %Vec SelfhostCheckedArgument[\s\S]*exprs %Vec SelfhostCheckedExprId/,
    "checked tree must own complex expression nodes, argument payload tables, and block expression-id tables separately from Copy checked argument summaries",
);
const checkedTree = readRepoFile(repoRoot, "stdlib/neplg2/core/check/expr/checked_tree.nepl");
assertContainsInOrder(checkedTree, [
    "fn existing_arguments ",
    "selfhost_checked_argument_range_new_bounded_result",
    'existing_references field::get_ref tree "arguments" items.first_argument items.argument_count node_count @existing_reference',
    "fn selfhost_checked_expr_node_refs_existing_before_append",
    "SelfhostCheckedExprNodeKind::DirectCall call_payload:",
    "existing_arguments tree call_payload.arguments node_count",
    "SelfhostCheckedExprNodeKind::IndirectCall call:",
    "existing_reference node_count call.callee",
    "existing_arguments tree call.arguments node_count",
    "SelfhostCheckedExprNodeKind::BlockResult body_expr:",
    "existing_reference node_count body_expr",
    "SelfhostCheckedExprNodeKind::BlockSequence body_exprs:",
    "selfhost_checked_expr_range_new_bounded_result",
    'existing_references field::get_ref tree "exprs" items.first_expr items.expr_count node_count @existing_reference',
], "checked tree references must point to existing nodes within the selected table range");
assertContainsInOrder(checkedTree, [
    "fn finish_arguments",
    "selfhost_checked_argument_range_new_bounded_result",
    "pub fn selfhost_checked_expr_tree_add_expr_range",
    "not existing_references &expr_ids_to_add",
    "StdErrorKind::InvalidOperation",
    "selfhost_checked_expr_range_new_bounded_result",
    "fn finish_direct_call",
    "selfhost_checked_expr_node_direct_call result_type span callee candidate argument_range",
    "selfhost_checked_expr_tree_add_node next_tree node",
], "checked trees must validate ranges and store the selected candidate");
for (const borrow of ["", "&"]) {
    assertContainsInOrder(checkedTree, [
        `pub fn selfhost_checked_expr_tree_add_argument_range %impure fn SelfhostCheckedExprTree impure fn ${borrow}Vec SelfhostCheckedArgument`,
        `not existing_references ${borrow ? "" : "&"}arguments_to_add`,
        "StdErrorKind::InvalidOperation",
        "append_elements tree.arguments arguments_to_add",
        "finish_arguments tree.nodes tree.exprs first count appended",
        "pub fn selfhost_checked_expr_tree_add_direct_call",
        `impure fn ${borrow}Vec SelfhostCheckedArgument Result SelfhostCheckedExprNodeAlloc`,
        "selfhost_checked_expr_tree_add_argument_range tree arguments_to_add",
        "finish_direct_call candidate result_type span callee added",
    ], `direct calls must check and append their ${borrow}Vec of arguments`);
}
assert.match(
    source,
    /pub fn selfhost_checked_expr_tree_add_block_sequence[\s\S]*eq v::len &body_exprs_to_add 0[\s\S]*StdErrorKind::InvalidOperation[\s\S]*selfhost_checked_expr_tree_add_expr_range tree body_exprs_to_add[\s\S]*selfhost_checked_expr_node_block_sequence result_type span expr_range[\s\S]*selfhost_checked_expr_tree_add_node next_tree node/,
    "checked tree block-sequence insertion must store a nonempty range of checked expression root ids before appending the block node",
);
assert.match(
    source,
    /pub fn selfhost_checked_expr_tree_get_argument[\s\S]*SelfhostCheckedArgumentRange::Empty:[\s\S]*none[\s\S]*SelfhostCheckedArgumentRange::Range range:[\s\S]*or lt idx 0 ge idx range\.argument_count[\s\S]*v::get arguments add range\.first_argument idx/,
    "checked tree argument lookup must bounds-check typed ranges and fail closed with Option::None",
);
assert.match(
    source,
    /pub fn selfhost_checked_expr_tree_get_expr_id[\s\S]*SelfhostCheckedExprRange::Empty:[\s\S]*none[\s\S]*SelfhostCheckedExprRange::Range range:[\s\S]*or lt idx 0 ge idx range\.expr_count[\s\S]*v::get exprs add range\.first_expr idx/,
    "checked tree expression-id lookup must bounds-check typed ranges and fail closed with Option::None",
);
assert.match(
    argumentPayload,
    /`TypedExpression` は、ascribed expression など、現 checkpoint で HIR child payload をまだ持たない通常の typed expression を表します。bool \/ i32 \/ f32 \/ char \/ string literal は専用 payload に分解済みなので、この variant へ戻してはいけません。/,
    "TypedExpression documentation must not describe implemented char/simple literal payloads as unsupported fallbacks",
);
assertArgumentPayloadDoc("SelfhostCheckedArgumentKind", "pub enum", [
    "[目的/もくてき]",
    "[分類/ぶんるい]",
    "[現状/げんじょう]",
    "`TypedExpression` は、型照合は済んでいるが",
    "`NestedDirectCall` と `BlockResult` は candidate や範囲の summary evidence だけを持つため",
    "detailed tree payload は `SelfhostCheckedExprTree`",
]);
assertArgumentPayloadDoc("SelfhostCheckedArgument", "pub struct", [
    "[目的/もくてき]",
    "[契約/けいやく]",
    "[計算量/けいさんりょう]",
    "literal 値や DefId-linked identity を捨てて、後段で source から復元してはいけません",
]);
assertArgumentPayloadDoc("selfhost_checked_argument_typed_expression", "pub fn", [
    "[目的/もくてき]",
    "[契約/けいやく]",
    "[計算量/けいさんりょう]",
    "f32 / char literal は専用 payload 実装済みなので",
]);
assertArgumentPayloadDoc("selfhost_checked_argument_checked_expr", "pub fn", [
    "[目的/もくてき]",
    "[契約/けいやく]",
    "[計算量/けいさんりょう]",
    "source token、scope lookup、callable candidate collection を再実行しません",
    "同じ `SelfhostCheckedExprTree` 内の node id",
]);
assertArgumentPayloadDoc("selfhost_checked_argument_nested_direct_call", "pub fn", [
    "[目的/もくてき]",
    "[現状/げんじょう]",
    "[契約/けいやく]",
    "[計算量/けいさんりょう]",
    "lowering は名前文字列から候補を再探索してはいけません",
    "full payload は `SelfhostCheckedExprTree`",
]);
assertArgumentPayloadDoc("selfhost_checked_argument_block_result", "pub fn", [
    "[目的/もくてき]",
    "[現状/げんじょう]",
    "[契約/けいやく]",
    "[計算量/けいさんりょう]",
    "`selfhost_hir_lower_checked_tree_expr`",
]);
assert.doesNotMatch(
    argumentPayload,
    /char literal、escape 付き string|CharLiteral[^。\n]*TypedExpression|char literal[^。\n]*TypedExpression/,
    "argument payload comments must not reintroduce the old char-literal-as-TypedExpression explanation",
);
assert.match(
    source,
    /selfhost_expr_argument_checked_simple_item:[\s\S]*\[目的\/もくてき\]:[\s\S]*\[現状\/げんじょう\]:[\s\S]*source-backed 経路では char literal は `CharLiteral` payload に分解済み[\s\S]*fn selfhost_expr_argument_checked_simple_item/,
    "source-less simple-item argument helper docs must preserve the source-backed CharLiteral payload boundary",
);
assert.doesNotMatch(
    source,
    /char literal は HIR payload が未実装|char literal[^。\n]*`TypedExpression` に留めます|CharLiteral[^。\n]*TypedExpression/,
    "check/expr comments must not reintroduce the old source-backed char-literal-as-TypedExpression explanation",
);
assert.match(
    source,
    /selfhost_checked_argument_unit_value[\s\S]*SelfhostCheckedArgumentKind::UnitValue[\s\S]*fn selfhost_expr_argument_checked_simple_item[\s\S]*SelfhostExprPrefixItemKind::UnitValue:[\s\S]*selfhost_checked_argument_unit_value/,
    "unit literal arguments must be preserved as a dedicated checked payload instead of a source-reread TypedExpression",
);
assertContainsInOrder(source, [
    "# check/expr/literal_payload",
    "pub enum SelfhostLiteralArgumentErrorKind:",
    "TokenOutOfBounds",
    "BoolInvalid",
    "I32Invalid",
    "I32RadixUnsupported",
    "StringMalformed",
    "StringEscapeUnsupported",
    "StringEscapeMalformed",
    "StringSliceFailed",
    "StringBuildFailed",
    "F32Invalid",
    "CharMalformed",
    "CharEscapeUnsupported",
    "CharInvalidScalar",
    "CharMultipleScalars",
    "pub fn selfhost_literal_argument_checked_with_source %fn &Vec SelfhostToken fn str fn SelfhostExprPrefixItem fn i32 fn i32 fn SelfhostTypeId Result SelfhostCheckedArgument SelfhostLiteralArgumentError",
], "literal argument payload creation must live in its own source-backed check/expr module with typed failures");
for (const [type, variant] of [
    ["bool", "BoolLiteral"], ["i32", "I32Literal"], ["i64", "I64Literal"], ["f32", "F32Literal"],
    ["char", "CharLiteral"], ["str", "StrLiteral"],
]) {
    const declaration = `pub fn selfhost_checked_argument_literal %fn i32 fn i32 fn SelfhostTypeId fn SelfhostSourceSpan fn ${type} SelfhostCheckedArgument`;
    const body = `selfhost_checked_argument_new SelfhostCheckedArgumentKind::${variant} value start_index next_index value_type span`;
    const start = argumentPayload.indexOf(declaration);
    assert.notEqual(start, -1, `missing literal constructor for ${type}`);
    assert.equal(argumentPayload.slice(start).split("\n", 2)[1].trim(), body);
}
assertContainsInOrder(literalPayload, [
    "fn bool_value ", 'text::range_eq source span.start span.end "true"',
    'text::range_eq source span.start span.end "false"', "BoolInvalid",
    "SelfhostExprPrefixItemKind::BoolLiteral:", "bool_value source item.span", "selfhost_checked_argument_literal",
], "bool arguments must compare the complete source range and store their semantic value");
// 基数の識別に使うのは文字列から得た整数の符号位置である。
const asciiSource = readRepoFile(repoRoot, "stdlib/core/ascii.nepl");
function asciiPredicate(name) {
    const definition = procedure(`${name} %fn i32 bool`, asciiSource);
    const match = definition.match(/^pub fn \w+ %fn i32 bool \\(\w+):\s+([\s\S]+)$/);
    assert.ok(match, `missing public integer definition for ${name}`);
    const [, param, body] = match;
    return body.trim().split(/\s+/).map(token => token === param ? "_" : token).join(" ");
}
assert.equal(asciiPredicate("is_ascii_upper"), "and ge _ 'A' le _ 'Z'");
assert.equal(asciiPredicate("is_ascii_lower"), "and ge _ 'a' le _ 'z'");
assert.equal(asciiPredicate("is_ascii_alpha"), "or is_ascii_upper _ is_ascii_lower _");
assert.match(literalPayload, /^#import "core\/ascii" as \{[^}\n]*\bis_ascii_alpha\b[^}\n]*\}/m);
const radixBody = procedure("integer_radix", literalPayload).replace(/\/\/.*$/gm, "");
assert.doesNotMatch(
    radixBody,
    /\b(?:ge|le|gt|lt)\s+(?:\S+\s+)?marker\b|\bis_ascii_(?:lower|upper)\s+marker\b/,
    "integer_radix must delegate alphabetic prefix detection to core/ascii",
);
assertContainsInOrder(radixBody, [
    "fn integer_radix ", "lt sub body.end body.start 2", "text::byte_at_or source add body.start 1 -1",
    "or eq marker 'x' eq marker 'X'", "then: 16", "or eq marker 'b' eq marker 'B'", "then: 2",
    "or eq marker 'o' eq marker 'O'", "then: 8", "if is_ascii_alpha marker 0 10",
], "known prefixes choose the radix, other ASCII letters are unsupported, digits stay decimal");
assertContainsInOrder(literalPayload, [
    "fn integer_radix ",
    "fn numeric_error_span ", "IntegerParseError::InvalidDigit digit:", "SelfhostSourceSpan span.file_id digit.start digit.end",
    "IntegerParseError::UnexpectedPrefix digit:", "SelfhostSourceSpan span.file_id digit.start digit.end",
    "fn integer_digits ", "let first if eq radix 10 body.start add body.start 2", "NumberText source first body.end negative",
    "pub fn integer_default ", "integer_digits source body negative radix", "%Result i32 IntegerParseError string::parse radix digits",
    "IntegerParseError::PositiveOverflow: SelfhostPrimitiveTypeKind::I64", "IntegerParseError::NegativeOverflow: SelfhostPrimitiveTypeKind::I64",
    "fn checked_number ", "source_span_contains joined_span body", "integer_radix source body", "I32RadixUnsupported",
    "integer_digits source body negative radix", "SelfhostTypeKind::I64:", "%Result i64 IntegerParseError string::parse radix digits",
    "selfhost_checked_argument_literal start_index next_index value_type joined_span value",
    "SelfhostTypeKind::U8:", "%Result u8 IntegerParseError string::parse radix digits",
    "%Result i32 IntegerParseError string::parse radix digits", "selfhost_checked_argument_literal", "numeric_error_span error joined_span", "I32Invalid span",
], "integer literal checking must skip a known radix prefix and keep signs and invalid-digit errors");
assertContainsInOrder(literalPayload, [
    "fn numeric_error_span %fn FloatParseError ", "FloatParseError::InvalidCharacter part:",
    "SelfhostSourceSpan span.file_id part.start part.end", "FloatParseError::InvalidExponentDigit part:",
    "SelfhostSourceSpan span.file_id part.start part.end", "fn checked_number ", "SelfhostExprPrefixItemKind::FloatLiteral:",
    "%Result f32 FloatParseError string::parse NumberText source body.start body.end negative",
    "selfhost_checked_argument_literal", "numeric_error_span error joined_span", "F32Invalid span",
], "float literal checking must choose the f32 parser by its return type");
assertContainsInOrder(literalPayload, [
    "pub fn selfhost_literal_argument_checked_with_source ",
    "minus_item.token_index", "TokenOutOfBounds", "operand_item.token_index", "TokenOutOfBounds",
    'text::range_eq source minus_item.span.start minus_item.span.end "-"',
    "checked_number source operand_item true joined_span", "F32Invalid joined_span", "I32Invalid joined_span",
    "pub fn selfhost_literal_argument_checked_with_source ", "item.token_index", "TokenOutOfBounds",
], "separate sign and operand tokens must retain the combined diagnostic range but parse only the operand");
const numberChecking = [
    literalPayload.slice(literalPayload.indexOf("fn bool_value "), literalPayload.indexOf("fn quoted_range_valid ")),
    literalPayload.slice(literalPayload.indexOf("fn checked_literal ")),
].join("\n");
assert.doesNotMatch(
    numberChecking,
    /\b(?:str_slice(?:_result)?|concat(?:_result)?|string_builder\w*|sb_\w+|starts_with_at)\b/,
    "bool and numeric payloads must not allocate token text or scan past the numeric token for a suffix",
);
const escapeDecoder = readRepoFile(repoRoot, "stdlib/neplg2/core/syntax/escape.nepl");
const literalLexer = readRepoFile(repoRoot, "stdlib/neplg2/core/syntax/lexer/literal.nepl");
for (const client of [literalLexer, literalPayload]) {
    assert.match(client, /#import "neplg2\/core\/syntax\/escape" as \*/);
    for (const syntax of ["String", "Char"]) {
        assert.match(client, new RegExp(`\\bdecode_escape [^\\n]*EscapeSyntax::${syntax}\\b`),
            `lexer and checker must share escape decoding for ${syntax}`);
    }
}
assertContainsInOrder(escapeDecoder, [
    "pub fn decode_escape ", "'n':", "'r':", "'t':", "'0':", "'\\\\':", "'\"':", "'x':",
    "EscapeSyntax::String:", "EscapeErrorKind::Unsupported", "EscapeSyntax::Char:",
    "'b':", "'f':", "'\\'':", "'u':", "unicode_escape source next end",
], "string and char literals must share simple escapes and keep char-only escapes separate");
assertContainsInOrder(literalPayload, [
    "fn decode_string_body ", "decode_escape source pos end EscapeSyntax::String", "string::string_builder_free buffer",
    "StringEscapeUnsupported", "StringEscapeMalformed", "string::try_append buffer decoded.value",
    "append_segment next source decoded.next pos span", "string::try_build buffer",
    "fn string_value ", "decode_string_body source span start end first", "string::str_slice_result source start end",
    "StringSliceFailed", "selfhost_checked_argument_literal",
], "quoted strings must be decoded from source spans and release the builder after a malformed escape");
assertContainsInOrder(literalPayload, [
    "fn char_value ", "decode_escape source start end EscapeSyntax::Char", "CharMultipleScalars",
    "CharEscapeUnsupported", "CharInvalidScalar", "string::str_next_char_result source start",
    "CharMultipleScalars", "SelfhostExprPrefixItemKind::CharLiteral:", "selfhost_checked_argument_literal",
], "char literal arguments must contain a single decoded scalar");
const literalSections = ["[目的/もくてき]", "[契約/けいやく]", "[戻/もど]り[値/ち]", "[計算量/けいさんりょう]"];
for (const name of [
    "bool_value", "integer_radix", "checked_number", "checked_literal",
    "quoted_range_valid", "next_escape", "append_segment", "decode_string_body", "string_value", "char_value",
]) {
    assertLiteralPayloadDoc(name, literalSections);
}
assertLiteralPayloadDoc("numeric_error_span", literalSections, 2);
assertLiteralPayloadDoc("selfhost_literal_argument_checked_with_source", literalSections, 4);
assert.match(
    source,
    /selfhost_expr_argument_match_literal_with_source[\s\S]*selfhost_type_arena_get_kind &arena expected_type[\s\S]*selfhost_literal_argument_checked_with_source target tokens source item item_index next_index expected_type[\s\S]*selfhost_type_arena_free arena[\s\S]*selfhost_expr_argument_match_error_from_literal literal_error/,
    "source-backed argument checking must convert literal payload failures into typed argument errors after freeing the arena owner",
);
assert.match(
    source,
    /fn is_numeric_literal[\s\S]*SelfhostExprPrefixItemKind::IntLiteral: true[\s\S]*SelfhostExprPrefixItemKind::FloatLiteral: true[\s\S]*_: false/,
    "negative literal argument matching must accept only int and float literal followers",
);
assert.match(
    source,
    /fn selfhost_expr_argument_match_negative_literal_with_source[\s\S]*NegativeLiteralMissingOperand[\s\S]*is_numeric_literal operand_item[\s\S]*source_span_join_result minus_item\.span operand_item\.span[\s\S]*accepts_literal &arena operand_item expected_type[\s\S]*selfhost_type_arena_get_kind &arena expected_type[\s\S]*selfhost_literal_argument_checked_with_source target tokens source minus_item operand_item joined_span item_index next_index expected_type/,
    "negative literal argument matching must pass both the operand span and the joined diagnostic span",
);
assert.match(
    source,
    /SelfhostExprPrefixItemKind::MinusMarker:[\s\S]*selfhost_expr_argument_match_negative_literal_with_source arena tokens source prefix item_index item_count expected_type item/,
    "source-backed argument checking must route MinusMarker through the negative numeric literal matcher",
);
function procedure(name, text = implementation) {
    const declaration = new RegExp(`^(?:pub )?fn ${name} `, "m").exec(text);
    assert.ok(declaration, `missing procedure ${name}`);
    const end = text.indexOf("\n\n", declaration.index);
    return text.slice(declaration.index, end < 0 ? undefined : end);
}

// 式の結果を期待型と照合する。共通関数に委譲する場合は引数の順序と委譲先も調べる。
// 関数型の内部にはこの規則を適用しない。
function expressionCheck(name, arena, actual, expected) {
    const caller = procedure(name);
    const call = `accepts_expression ${arena} ${actual} ${expected}`;
    const delegated = caller.includes(call);
    const check = delegated ? procedure("accepts_expression") : caller;
    const [types, value, target] = delegated ? ["arena", "actual", "expected"] : [arena, actual, expected];
    const equality = `selfhost_type_arena_types_equal ${types} ${value} ${target}`;
    const diverges = `expression_diverges ${types} ${value}`;
    const nested = check.includes(diverges);
    const kind = nested ? "arena actual" : `${types} ${value}`;
    const inspect = `match selfhost_type_arena_get_kind ${kind}:`;
    assertContainsInOrder(check, [
        `if ${equality}:`,
        "then: true",
        "else:",
        `match selfhost_type_arena_get_kind ${types} ${target}:`,
        "Option::None: false",
        "Option::Some _:",
        nested ? diverges : inspect,
    ], `${name} must require structural equality or a diverging expression with a known target`);
    assertContainsInOrder(nested ? procedure("expression_diverges") : check, [
        inspect,
        "Option::None: false",
        "Option::Some kind:",
        "match kind:",
        "SelfhostTypeKind::Never: true",
        "_: false",
    ], `${name} must only accept a top-level never result as diverging`);
    return delegated ? call : equality;
}

assertContainsInOrder(procedure("selfhost_expr_argument_match_ascribed_at_with_source"), [
    "selfhost_type_expectation_new expected_type SelfhostTypeExpectationSource::OuterConsumerArgument",
    "ascribed_operand tokens source arena prefix item_index item_count some expected signatures",
    "let ty match target.expected:",
    "let first target.first",
    "selfhost_expr_argument_match_at_with_source tokens source ascribed_arena target prefix scope value_types signatures first item_count ty",
    "include_ascription matched.checked_argument item_index",
    "selfhost_expr_argument_owned_match_new matched.arena width argument",
], "ascribed arguments must pass the projected type and operand position to ordinary argument checking");
assertContainsInOrder(procedure("selfhost_expr_argument_match_at_with_source"), [
    "SelfhostExprPrefixItemKind::TypeAnnotationMarker:",
    "selfhost_expr_argument_match_ascribed_at_with_source tokens source arena prefix scope value_types signatures item_index item_count expected_type",
    "SelfhostExprPrefixItemKind::MinusMarker:",
    "selfhost_expr_argument_match_negative_literal_with_source arena tokens source prefix item_index item_count expected_type item",
], "an ascribed negative literal must reach the same numeric matcher as an unannotated literal");
assertContainsInOrder(procedure("ascribed_operand"), [
    "selfhost_expr_argument_range_from_prefix prefix item_index item_count",
    "ascribed_expression tokens source some type_constructors signatures arena syntax expected some visible_labels signatures",
    "AscriptionError::Conflict",
    "SelfhostExprArgumentMatchErrorKind::AscriptionExpectedTypeConflict",
    "let requirement target.expected",
    "let annotation target.annotation",
    "let next ascribed_arena target",
    "selfhost_expr_argument_find_prefix_item_by_token prefix add item_index 1 item_count items.first_token",
    "Result::Ok AscribedOperand next first requirement annotation",
], "all operand annotations must advance to the same expression and retain the arena for its projected type");
assertContainsInOrder(procedure("ascribed_expression"), [
    "ascribed_statement tokens source constructors arena range expected labels none",
], "nested expressions must inherit the same label scope without registering speculative bindings");
assertContainsInOrder(procedure("ascribed_statement"), [
    "while more:",
    "TokenKind::Percent: true",
    "let prior current.expected",
    "project_annotation tokens source constructors current.arena tail labels trace",
    "combine_ascription",
], "consecutive annotations must constrain one expression without discarding the preceding expectation");
assert.match(
    source,
    /selfhost_checked_argument_function_value[\s\S]*SelfhostCheckedArgumentKind::FunctionValue candidate[\s\S]*selfhost_checked_argument_is_function_value[\s\S]*SelfhostCheckedArgumentKind::FunctionValue _candidate:[\s\S]*true/,
    "function value arguments must be represented as typed checked-argument payloads",
);
assert.match(
    source,
    /selfhost_checked_argument_named_value[\s\S]*SelfhostCheckedArgumentKind::NamedValue identity[\s\S]*fn selfhost_expr_argument_named_value_evidence_from_binding[\s\S]*selfhost_checked_value_identity_new binding\.name def_id binding\.kind[\s\S]*selfhost_checked_argument_named_value item_index next_index named\.value_type item\.span named\.identity/,
    "named value arguments must be represented as DefId-linked checked-argument payloads instead of TypedExpression",
);
assert.match(
    source,
    /# check\/expr\/argument[\s\S]*pub struct SelfhostExprArgumentMatch:[\s\S]*next_index %i32[\s\S]*pub fn selfhost_expr_argument_item_literal_type_kind[\s\S]*pub fn selfhost_expr_argument_match_at/,
    "argument type evidence and consume-width scanning must live in its own check/expr split module",
);
assert.match(
    source,
    /SelfhostExprPrefixItemKind::UnitValue:[\s\S]*SelfhostPrimitiveTypeKind::Unit[\s\S]*SelfhostExprPrefixItemKind::IntLiteral:[\s\S]*SelfhostPrimitiveTypeKind::I32[\s\S]*SelfhostExprPrefixItemKind::FloatLiteral:[\s\S]*SelfhostPrimitiveTypeKind::F32[\s\S]*SelfhostExprPrefixItemKind::BoolLiteral:[\s\S]*SelfhostPrimitiveTypeKind::Bool/,
    "argument evidence must map simple literal items to typed primitive evidence",
);
assert.match(
    source,
    /pub enum SelfhostExprArgumentMatchErrorKind:[\s\S]*TypeMismatch[\s\S]*UnsupportedAscribedArgument[\s\S]*AscriptionProjectionFailed[\s\S]*AscriptionExpectedTypeConflict[\s\S]*NamedValueUnresolved[\s\S]*NamedValuePendingBinding[\s\S]*NamedValueUnsupportedBinding[\s\S]*NamedValueEvidenceMissing[\s\S]*FunctionValueExpectedFunctionType[\s\S]*FunctionValueMissingName[\s\S]*FunctionValueUnresolved[\s\S]*FunctionValueAmbiguous[\s\S]*FunctionValueGenericUnsupported[\s\S]*FunctionValueTypeMismatch[\s\S]*LiteralTokenOutOfBounds[\s\S]*LiteralBoolInvalid[\s\S]*LiteralI32Invalid[\s\S]*LiteralI32RadixUnsupported[\s\S]*LiteralF32Invalid[\s\S]*LiteralStringMalformed[\s\S]*LiteralStringEscapeUnsupported[\s\S]*LiteralStringEscapeMalformed[\s\S]*LiteralStringSliceFailed[\s\S]*LiteralStringBuildFailed[\s\S]*LiteralCharMalformed[\s\S]*LiteralCharEscapeUnsupported[\s\S]*LiteralCharInvalidScalar[\s\S]*LiteralCharMultipleScalars[\s\S]*NegativeLiteralMissingOperand[\s\S]*NegativeLiteralOperandNotNumeric[\s\S]*NegativeLiteralSpanJoinFailed[\s\S]*NegativeLiteralTypeMismatch[\s\S]*UnsupportedArgumentExpression/,
    "argument expression scan failures must stay typed instead of collapsing into a boolean",
);
assert.match(
    source,
    /pub enum SelfhostExprArgumentMatchErrorKind:[\s\S]*AscriptionExpectedTypeConflict/,
    "argument-scope ascription must preserve expected-type conflicts as a typed error",
);
assert.match(
    source,
    /SelfhostExprArgumentMatchErrorKind::UnsupportedAscribedArgument:[\s\S]*SelfhostCallReduceErrorKind::UnsupportedArgumentExpression[\s\S]*SelfhostExprArgumentMatchErrorKind::AscriptionProjectionFailed:[\s\S]*SelfhostCallReduceErrorKind::ArgumentAscriptionProjectionFailed[\s\S]*SelfhostExprArgumentMatchErrorKind::AscriptionExpectedTypeConflict:[\s\S]*SelfhostCallReduceErrorKind::ArgumentAscriptionExpectedTypeConflict[\s\S]*SelfhostExprArgumentMatchErrorKind::NamedValueUnresolved:[\s\S]*SelfhostCallReduceErrorKind::ArgumentNamedValueUnresolved[\s\S]*SelfhostExprArgumentMatchErrorKind::NamedValueEvidenceMissing:[\s\S]*SelfhostCallReduceErrorKind::ArgumentNamedValueEvidenceMissing[\s\S]*SelfhostExprArgumentMatchErrorKind::FunctionValueExpectedFunctionType:[\s\S]*SelfhostCallReduceErrorKind::ArgumentFunctionValueExpectedFunctionType[\s\S]*SelfhostExprArgumentMatchErrorKind::FunctionValueMissingName:[\s\S]*SelfhostCallReduceErrorKind::ArgumentFunctionValueMissingName[\s\S]*SelfhostExprArgumentMatchErrorKind::FunctionValueUnresolved:[\s\S]*SelfhostCallReduceErrorKind::ArgumentFunctionValueUnresolved[\s\S]*SelfhostExprArgumentMatchErrorKind::FunctionValueAmbiguous:[\s\S]*SelfhostCallReduceErrorKind::ArgumentFunctionValueAmbiguous[\s\S]*SelfhostExprArgumentMatchErrorKind::FunctionValuePendingBinding:[\s\S]*SelfhostCallReduceErrorKind::ArgumentFunctionValuePendingBinding[\s\S]*SelfhostExprArgumentMatchErrorKind::FunctionValueMissingSignature:[\s\S]*SelfhostCallReduceErrorKind::ArgumentFunctionValueMissingSignature[\s\S]*SelfhostExprArgumentMatchErrorKind::FunctionValueHeadTokenOutOfBounds:[\s\S]*SelfhostCallReduceErrorKind::ArgumentFunctionValueHeadTokenOutOfBounds[\s\S]*SelfhostExprArgumentMatchErrorKind::FunctionValueOutOfMemory:[\s\S]*SelfhostCallReduceErrorKind::ArgumentFunctionValueOutOfMemory[\s\S]*SelfhostExprArgumentMatchErrorKind::FunctionValueGenericUnsupported:[\s\S]*SelfhostCallReduceErrorKind::ArgumentFunctionValueGenericUnsupported[\s\S]*SelfhostExprArgumentMatchErrorKind::FunctionValueTypeMismatch:[\s\S]*SelfhostCallReduceErrorKind::ArgumentFunctionValueTypeMismatch/,
    "call reducer must map argument-scope ascription, named value evidence, and explicit function value failures separately from generic unsupported argument expressions",
);
assert.match(
    source,
    /SelfhostExprArgumentMatchErrorKind::LiteralTokenOutOfBounds:[\s\S]*SelfhostCallReduceErrorKind::ArgumentLiteralTokenOutOfBounds[\s\S]*SelfhostExprArgumentMatchErrorKind::LiteralBoolInvalid:[\s\S]*SelfhostCallReduceErrorKind::ArgumentLiteralBoolInvalid[\s\S]*SelfhostExprArgumentMatchErrorKind::LiteralI32Invalid:[\s\S]*SelfhostCallReduceErrorKind::ArgumentLiteralI32Invalid[\s\S]*SelfhostExprArgumentMatchErrorKind::LiteralI32RadixUnsupported:[\s\S]*SelfhostCallReduceErrorKind::ArgumentLiteralI32RadixUnsupported[\s\S]*SelfhostExprArgumentMatchErrorKind::LiteralF32Invalid:[\s\S]*SelfhostCallReduceErrorKind::ArgumentLiteralF32Invalid[\s\S]*SelfhostExprArgumentMatchErrorKind::LiteralStringMalformed:[\s\S]*SelfhostCallReduceErrorKind::ArgumentLiteralStringMalformed[\s\S]*SelfhostExprArgumentMatchErrorKind::LiteralStringEscapeUnsupported:[\s\S]*SelfhostCallReduceErrorKind::ArgumentLiteralStringEscapeUnsupported[\s\S]*SelfhostExprArgumentMatchErrorKind::LiteralStringEscapeMalformed:[\s\S]*SelfhostCallReduceErrorKind::ArgumentLiteralStringEscapeMalformed[\s\S]*SelfhostExprArgumentMatchErrorKind::LiteralStringSliceFailed:[\s\S]*SelfhostCallReduceErrorKind::ArgumentLiteralStringSliceFailed[\s\S]*SelfhostExprArgumentMatchErrorKind::LiteralStringBuildFailed:[\s\S]*SelfhostCallReduceErrorKind::ArgumentLiteralStringBuildFailed[\s\S]*SelfhostExprArgumentMatchErrorKind::LiteralCharMalformed:[\s\S]*SelfhostCallReduceErrorKind::ArgumentLiteralCharMalformed[\s\S]*SelfhostExprArgumentMatchErrorKind::LiteralCharEscapeUnsupported:[\s\S]*SelfhostCallReduceErrorKind::ArgumentLiteralCharEscapeUnsupported[\s\S]*SelfhostExprArgumentMatchErrorKind::LiteralCharInvalidScalar:[\s\S]*SelfhostCallReduceErrorKind::ArgumentLiteralCharInvalidScalar[\s\S]*SelfhostExprArgumentMatchErrorKind::LiteralCharMultipleScalars:[\s\S]*SelfhostCallReduceErrorKind::ArgumentLiteralCharMultipleScalars/,
    "call reducer must preserve literal payload decode failures as typed call-reduction errors",
);
assert.match(
    source,
    /SelfhostExprArgumentMatchErrorKind::NegativeLiteralMissingOperand:[\s\S]*SelfhostCallReduceErrorKind::ArgumentNegativeLiteralMissingOperand[\s\S]*SelfhostExprArgumentMatchErrorKind::NegativeLiteralOperandNotNumeric:[\s\S]*SelfhostCallReduceErrorKind::ArgumentNegativeLiteralOperandNotNumeric[\s\S]*SelfhostExprArgumentMatchErrorKind::NegativeLiteralSpanJoinFailed:[\s\S]*SelfhostCallReduceErrorKind::ArgumentNegativeLiteralSpanJoinFailed[\s\S]*SelfhostExprArgumentMatchErrorKind::NegativeLiteralTypeMismatch:[\s\S]*SelfhostCallReduceErrorKind::ArgumentNegativeLiteralTypeMismatch/,
    "call reducer must preserve negative numeric literal boundary failures as typed call-reduction errors",
);
assert.match(
    source,
    /pub struct SelfhostExprArgumentOwnedMatch:[\s\S]*arena %SelfhostTypeArena[\s\S]*match_value %SelfhostExprArgumentMatch[\s\S]*checked_argument %SelfhostCheckedArgument[\s\S]*pub fn selfhost_expr_argument_match_at_with_source %impure fn &Vec SelfhostToken impure fn str impure fn SelfhostTypeArena impure fn &SelfhostExprPrefixList impure fn &SelfhostNameScope impure fn &SelfhostValueTypeEvidenceTable impure fn &SelfhostCallableSignatureTable/,
    "source-backed argument checking must return an updated arena owner with consume-width and checked-argument evidence",
);
assert.match(
    source,
    /SelfhostExprPrefixItemKind::AtMarker:[\s\S]*selfhost_expr_argument_match_function_value_with_source tokens source arena prefix scope signatures item_index item_count expected_type item/,
    "source-backed argument checking must treat explicit @ident through the function value boundary",
);
assert.match(
    source,
    /fn selfhost_expr_argument_match_function_value_with_source[\s\S]*not selfhost_expr_argument_expected_type_is_function &arena expected_type[\s\S]*collect_candidates source tokens name_item scope signatures SelfhostCandidatePosition::Operand/,
    "function value arguments must require an expected function type before collecting callable candidate evidence",
);
assert.match(
    source,
    /fn match_function_value [\s\S]*SelfhostTypeExpectationSource::ExplicitAscription: refines_function arena ty candidate\.callable_type[\s\S]*selfhost_type_arena_types_equal arena candidate\.callable_type ty[\s\S]*fn select_function_value [\s\S]*FunctionValueAmbiguous[\s\S]*selfhost_type_expectation_new expected_type SelfhostTypeExpectationSource::CandidateArgument span[\s\S]*select_function_value &arena &candidates some target none span source tokens facts[\s\S]*selfhost_checked_argument_function_value start_index next_index candidate\.callable_type span candidate/,
    "function value arguments must compare the selected callable signature and preserve the selected candidate payload",
);
assert.match(
    source,
    /fn match_function_value [\s\S]*SelfhostGenericInferenceState::EvidenceMissing: some true[\s\S]*FunctionValueGenericUnsupported[\s\S]*selfhost_inference_match_expected_result arena pattern actual[\s\S]*verify_bounds source tokens facts arena bounds[\s\S]*instantiated candidate ty[\s\S]*compare arena prior_match\.priority value\.priority/,
    "function values must instantiate a generic signature only when the expected type determines its parameters",
);
assert.match(
    source,
    /selfhost_name_scope_find scope token\.span source[\s\S]*selfhost_expr_argument_named_value_evidence_from_binding value_types binding/,
    "source-backed named value arguments must resolve through scope, DefId-linked value evidence, and arena structural equality",
);
assert.match(
    source,
    /selfhost_value_type_evidence_table_find value_types def_id[\s\S]*selfhost_checked_value_identity_new binding\.name def_id binding\.kind[\s\S]*Result::Ok selfhost_expr_argument_named_value_evidence_new identity evidence\.value_type/,
    "named value type evidence must be recovered from the DefId-linked table",
);
const namedValueMatch = "selfhost_expr_argument_match_named_value_with_source";
assertContainsInOrder(procedure(namedValueMatch), [
    expressionCheck(namedValueMatch, "&arena", "named.value_type", "expected_type"),
    "selfhost_checked_argument_named_value item_index next_index named.value_type",
    "SelfhostExprArgumentMatchErrorKind::TypeMismatch",
], "a named value must retain its actual type after checking the parameter type");
assert.match(
    source,
    /SelfhostExprPrefixItemKind::TypeAnnotationMarker:[\s\S]*SelfhostExprArgumentMatchErrorKind::UnsupportedAscribedArgument/,
    "ascribed argument expressions must fail closed until token/source-backed argument checking is implemented",
);
assert.match(
    source,
    /pub fn selfhost_expr_ascription_project_head_expectation %impure fn &Vec SelfhostToken impure fn str impure fn SelfhostTypeArena impure fn SelfhostSyntaxRange Result SelfhostExprAscriptionHeadProjection SelfhostExprAscriptionError/,
    "argument-scope ascription must expose a head projection that returns the first expression token",
);
assert.match(
    source,
    /selfhost_type_arena_function_arg arena callable param_idx[\s\S]*selfhost_expr_argument_match_at arena prefix item_index item_count expected_arg_type[\s\S]*argument_match\.next_index/,
    "call reduction must check each consumed argument expression against the candidate parameter type",
);
assert.match(
    source,
    /fn selfhost_call_reduce_argument_match_direct_with_source[\s\S]*selfhost_expr_argument_match_at_with_source tokens source arena prefix scope value_types signatures item_index item_count expected_type[\s\S]*selfhost_call_reduce_error_from_argument_match_owned argument_error head/,
    "source-backed direct argument fallback must still use token/source-backed argument matching",
);
assert.match(
    source,
    /selfhost_type_arena_function_arg &arena callable param_idx[\s\S]*selfhost_call_reduce_argument_match_at_with_source_or_nested tokens source arena checked_tree prefix scope value_types signatures SelfhostNestedArgumentBoundary::OuterContinuation pending item_index item_count expected_arg_type head[\s\S]*let checked_argument %SelfhostCheckedArgument field::get match_state "checked_argument"[\s\S]*let next_tree %SelfhostCheckedExprTree field::get match_state "checked_tree"[\s\S]*selfhost_call_reduce_push_checked_argument next_arena checked_arguments next_tree checked_argument head\.span[\s\S]*argument_match\.next_index/,
    "source-backed call reduction must keep each consumed argument's checked payload while passing the outer candidate cursor to nested overload narrowing",
);
assert.match(
    source,
    /selfhost_call_reduce_error_from_candidate_collect[\s\S]*SelfhostCallableCandidateCollectErrorKind::EmptyPrefix:[\s\S]*ArgumentNestedCandidateInternalInvariant[\s\S]*SelfhostCallableCandidateCollectErrorKind::PrefixBuildFailed:[\s\S]*ArgumentNestedCandidateInternalInvariant[\s\S]*SelfhostCallableCandidateCollectErrorKind::UnsupportedHead:[\s\S]*ArgumentNestedCandidateInternalInvariant[\s\S]*SelfhostCallableCandidateCollectErrorKind::PendingBinding:[\s\S]*ArgumentNestedCandidatePendingBinding[\s\S]*SelfhostCallableCandidateCollectErrorKind::MissingSignature:[\s\S]*ArgumentNestedCandidateMissingSignature[\s\S]*SelfhostCallableCandidateCollectErrorKind::HeadTokenOutOfBounds:[\s\S]*ArgumentNestedCandidateHeadTokenOutOfBounds[\s\S]*SelfhostCallableCandidateCollectErrorKind::OutOfMemory:[\s\S]*ArgumentNestedCandidateOutOfMemory/,
    "nested candidate collection failures must be mapped exhaustively instead of collapsing into UnsupportedArgumentExpression",
);
assert.match(
    source,
    /selfhost_call_reduce_pipe_error_from_candidate_collect[\s\S]*SelfhostCallableCandidateCollectErrorKind::EmptyPrefix:[\s\S]*PipeTargetInternalInvariant[\s\S]*SelfhostCallableCandidateCollectErrorKind::PrefixBuildFailed:[\s\S]*PipeTargetInternalInvariant[\s\S]*SelfhostCallableCandidateCollectErrorKind::UnsupportedHead:[\s\S]*PipeRightTargetUnsupported[\s\S]*SelfhostCallableCandidateCollectErrorKind::PendingBinding:[\s\S]*PipeTargetPendingBinding[\s\S]*SelfhostCallableCandidateCollectErrorKind::MissingSignature:[\s\S]*PipeTargetMissingSignature[\s\S]*SelfhostCallableCandidateCollectErrorKind::HeadTokenOutOfBounds:[\s\S]*PipeTargetHeadTokenOutOfBounds[\s\S]*SelfhostCallableCandidateCollectErrorKind::OutOfMemory:[\s\S]*PipeTargetOutOfMemory/,
    "pipe candidate collection failures must be mapped exhaustively to pipe-specific typed errors",
);
assertContainsInOrder(procedure("check_named_argument"), [
    "selfhost_type_arena_function_arg_count &arena expected_type",
    "selfhost_type_expectation_new expected_type SelfhostTypeExpectationSource::CandidateArgument head.span",
    "select_function_value &arena &candidates some target",
    "SelfhostExprArgumentMatchErrorKind::FunctionValueTypeMismatch: Result::Ok none",
    "selfhost_checked_argument_function_value item_index next selected.callable_type head.span selected",
    "selfhost_call_reduce_nested_named_candidates_with_source tokens source arena checked_tree prefix scope value_types signatures candidates boundary item_index item_count expected_type head",
], "a bare function name must select a value or reduce a producer under the same expected function type");
assertContainsInOrder(procedure("selfhost_call_reduce_nested_named_candidates_with_source"), [
    "selfhost_value_type_evidence_table_find value_types candidate.def_id",
    "or eq candidate_count 0 local_value",
    "selfhost_call_reduce_argument_match_direct_with_source tokens source arena checked_tree prefix scope value_types signatures item_index item_count expected_type head",
    "gt candidate_count 1",
    "only_matching_result &arena &candidates expected_type",
    "nested_candidates tokens source &arena &checked_tree prefix scope value_types signatures &candidates boundary item_index item_count expected_type head parents",
    "set probed some trial.next",
    "v::free candidates",
    "selfhost_call_reduce_nested_single_named_candidate_with_source tokens source arena checked_tree prefix scope value_types signatures candidate item_index item_count expected_type head parents",
    "let next matched.match_value.next_index",
    "if eq next unwrap_or probed next:",
    "selfhost_type_arena_free matched.arena",
    " free matched.checked_tree",
    "SelfhostCallReduceErrorKind::InternalInvariant",
], "the selected candidate must consume the probed range, and a failed consistency check must release both owners");
assert.match(
    source,
    /enum SelfhostNestedArgumentBoundary:[\s\S]*FinalRange[\s\S]*OuterContinuation[\s\S]*impl Clone for SelfhostNestedArgumentBoundary[\s\S]*impl Copy for SelfhostNestedArgumentBoundary/,
    "nested argument overload narrowing must expose final-range versus outer-continuation as an enum contract rather than a bool or implicit caller convention",
);
assertContainsInOrder(procedure("selfhost_call_reduce_nested_candidate_error_is_no_match"), [
    "SelfhostCallReduceErrorKind::ArgumentTypeMismatch:",
    "SelfhostCallReduceErrorKind::PartialApplicationRejected:",
    "SelfhostCallReduceErrorKind::OverloadNoCandidate:",
    "SelfhostCallReduceErrorKind::ExpectedTypeMismatch:",
], "argument, arity and expected-result conflicts must reject the current nested candidate");
assertContainsInOrder(procedure("check_nested_trial"), [
    "fn &SelfhostTypeArena impure fn &SelfhostCheckedExprTree",
    "selfhost_type_arena_fork arena",
    "selfhost_checked_expr_tree_fork tree",
    "selfhost_call_reduce_nested_single_named_candidate_with_source tokens source trial nodes prefix scope values signatures candidate start count expected head parents",
], "isolate nested candidates in a private type arena and expression tree");
assertContainsInOrder(procedure("mixed_boundary_error"), [
    "check_nested_trial tokens source arena tree prefix scope values signatures first",
    "selfhost_type_arena_free left.arena",
    "check_nested_trial tokens source arena tree prefix scope values signatures second",
    "selfhost_type_arena_free right.arena",
    "differing_definition &left_tree &right_tree a b head.span",
    "free right_tree",
    "SelfhostCallReduceErrorKind::OverloadAmbiguous span",
    "free left_tree",
], "viable parses of different widths must identify the innermost differing definition");
assertContainsInOrder(procedure("probe_nested"), [
    "check_nested_trial tokens source arena tree prefix scope values signatures candidate start count expected head parents",
    "let next checked.match_value.next_index",
    "application_rank &types &calls candidate",
    "selfhost_type_arena_free types",
    " free calls",
    "Result::Ok NestedTrial candidate priority next",
], "nested probes must check the full expression in isolated storage and retain only the definition, priority and width");
assertContainsInOrder(procedure("nested_candidates"), [
    "probe_nested tokens source arena checked_tree prefix scope value_types signatures candidate item_index item_count expected_type head parents",
    "selfhost_call_reduce_candidate_error_is_retryable e",
    "SelfhostNestedArgumentBoundary::FinalRange: eq trial.next item_count",
    "SelfhostNestedArgumentBoundary::OuterContinuation _: true",
    "set varying or varying ne end trial.next",
    "select_nested tokens source arena checked_tree prefix scope value_types signatures &trials varying parents item_count head item_index expected_type",
    "v::free trials",
], "a final range must consume the entire input while an outer call may require a later argument");
assertContainsInOrder(procedure("suffix_matches"), [
    "selfhost_type_arena_fork arena",
    "selfhost_checked_expr_tree_fork tree",
    "check_suffix tokens source trial nodes prefix scope values signatures layer start count head none",
], "the initial continuation probe must own independent storage");
assertContainsInOrder(procedure("check_suffix"), [
    "suffix_signature arena layer actual",
    "selfhost_call_reduce_argument_type_check_loop_with_source tokens source trial v::empty tree prefix scope values signatures outer arity add param 1 start count none head parents",
    "selfhost_call_reduce_candidate_error_is_retryable error",
    "let next checked.next_index",
    "let ty selfhost_type_arena_function_result &checked.arena outer",
    "v::free checked.checked_arguments",
    "match parents:",
    "selfhost_type_arena_free checked.arena",
    " free checked.checked_tree",
    "Result::Ok eq next count",
    "check_suffix tokens source checked.arena checked.checked_tree prefix scope values signatures enclosing next count head some result",
], "each enclosing call must check its remaining arguments and pass its own result to its parent");
assertContainsInOrder(procedure("select_nested"), [
    "let viable if varying:",
    "Option::None: Result::Ok eq trial.next count",
    "inferred_suffix tokens source arena tree prefix scope values signatures layer start count head trial expected",
    "suffix_matches tokens source arena tree prefix scope values signatures layer trial.next count head",
    "compare arena previous.priority trial.priority source tokens declared_bounds previous.candidate declared_bounds trial.candidate",
    "Preference::Later:",
    "set alternative none",
    "Preference::Ambiguous:",
    "different_arity arena previous.candidate.callable_type trial.candidate.callable_type",
    "set failure some mixed_boundary_error tokens source",
    "else: set alternative some trial.candidate",
    "SelfhostCallReduceErrorKind::OverloadNoCandidate",
    "if is_some evidence_scope tree:",
    "then: Result::Err mixed_boundary_error tokens source",
    "SelfhostCallReduceErrorKind::OverloadAmbiguous",
], "different input widths must constrain nested selection before ranking and ambiguity reporting");
assertContainsInOrder(procedure("selfhost_call_reduce_argument_match_at_with_source_or_nested"), [
    String.raw`\boundary\item_index\item_count\expected_type\head:`,
    "SelfhostExprPrefixItemKind::TypeAnnotationMarker:",
    "selfhost_type_expectation_new expected_type SelfhostTypeExpectationSource::CandidateArgument item.span",
    "ascribed_operand tokens source arena prefix item_index item_count some expected signatures",
    "selfhost_call_reduce_argument_match_at_with_source_or_nested tokens source ascribed_arena target checked_tree prefix scope value_types signatures boundary first item_count ty head",
    "Result::Ok matched: accept_ascribed_argument matched expected_type item_index",
    "Result::Err error: Result::Err ascribed_failure prefix first span error",
    "collect_candidates source tokens item scope signatures SelfhostCandidatePosition::Operand",
    "check_named_argument tokens source arena checked_tree prefix scope value_types signatures nested_candidates boundary item_index item_count expected_type item",
], "annotations and unannotated names must use the same argument boundary, outer parameter and nested candidate rules");
assert.match(
    source,
    /fn selfhost_call_reduce_nested_single_named_candidate_with_source[\s\S]*check_application tokens source arena checked_tree v::empty prefix scope value_types signatures candidate candidate\.callable_type[\s\S]*selfhost_checked_argument_checked_expr item_index checked\.next_index checked\.result_type head\.span checked\.root_expr/,
    "nested call reduction must store the nested call in the checked tree and return a CheckedExpr payload for the enclosing argument loop",
);
assert.match(
    source,
    /pub enum SelfhostExpressionLineCheckError:[\s\S]*NotExpressionLine %SelfhostSourceSpan[\s\S]*PrefixBuildFailed %SelfhostExprPrefixBuildError[\s\S]*CallReduceFailed %SelfhostCallReduceError/,
    "expression line connector must preserve segment, prefix-build, and call-reduction failures separately",
);
assert.match(
    source,
    /pub enum SelfhostExpressionLineCheckError:[\s\S]*AscriptionFailed %SelfhostExprAscriptionError[\s\S]*AscriptionExpectedTypeConflict %SelfhostAscriptionExpectedTypeConflict/,
    "expression line connector must preserve type-ascription failures and ascription-vs-outer expectation conflicts separately",
);
assert.match(
    source,
    /pub struct SelfhostAscriptionExpectedTypeConflict:[\s\S]*ascription_source %SelfhostTypeExpectationSource[\s\S]*ascription_span %SelfhostSourceSpan[\s\S]*outer_source %SelfhostTypeExpectationSource[\s\S]*outer_span %SelfhostSourceSpan/,
    "ascription conflict error must not return arena-local TypeIds after the owner arena is freed",
);
assert.match(
    source,
    /pub enum SelfhostExprAscriptionError:[\s\S]*NotTypeAscription %SelfhostSourceSpan[\s\S]*TypeReduceFailed %SelfhostTypeReduceError[\s\S]*TypeProjectFailed %SelfhostTypeProjectError[\s\S]*MissingExpressionTail %SelfhostSourceSpan/,
    "type ascription connector must keep typed range, reduce, project, and missing-tail failures",
);
assert.match(
    source,
    /pub fn selfhost_call_reduce_prefix %fn &SelfhostTypeArena fn &SelfhostExprPrefixList fn &Vec SelfhostCallableCandidate fn Option SelfhostTypeExpectation Result SelfhostCallReduceResult SelfhostCallReduceError/,
    "call reduction input must keep expected type as Option SelfhostTypeExpectation",
);
assert.match(
    source,
    /fn selfhost_call_reduce_error_from_checked_tree_std_error[\s\S]*StdErrorKind::OutOfMemory:[\s\S]*SelfhostCallReduceErrorKind::OutOfMemory[\s\S]*_:[\s\S]*SelfhostCallReduceErrorKind::CheckedTreeBuildInvalidOperation/,
    "checked tree builder failures must keep a dedicated call-reduction error instead of collapsing into InternalInvariant",
);
assert.match(
    source,
    /pub struct SelfhostCallReduceOwnedResult:[\s\S]*arena %SelfhostTypeArena[\s\S]*result %SelfhostCallReduceResult[\s\S]*checked_arguments %Vec SelfhostCheckedArgument[\s\S]*checked_tree %SelfhostCheckedExprTree[\s\S]*root_expr %SelfhostCheckedExprId[\s\S]*pub fn selfhost_call_reduce_prefix_with_source %impure fn &Vec SelfhostToken impure fn str impure fn SelfhostTypeArena impure fn &SelfhostExprPrefixList impure fn &SelfhostNameScope impure fn &SelfhostValueTypeEvidenceTable impure fn &SelfhostCallableSignatureTable impure fn &Vec SelfhostCallableCandidate impure fn Option SelfhostTypeExpectation Result SelfhostCallReduceOwnedResult SelfhostCallReduceError/,
    "source-backed call reduction must expose an arena-owner boundary with checked arguments plus checked tree/root payloads separate from the borrowed reducer",
);
assert.match(
    source,
    /pub struct SelfhostExpressionLineCheckSuccess:[\s\S]*arena %SelfhostTypeArena[\s\S]*result %SelfhostCallReduceResult[\s\S]*checked_arguments %Vec SelfhostCheckedArgument[\s\S]*checked_tree %SelfhostCheckedExprTree[\s\S]*root_expr %SelfhostCheckedExprId[\s\S]*selfhost_expression_line_check_success_checked_tree[\s\S]*selfhost_expression_line_check_success_root_expr/,
    "expression-line success must preserve checked argument evidence, checked tree, and root expression id at the body-line boundary",
);
assert.match(
    source,
    /fn function_argument_matches [\s\S]*selfhost_expression_line_check_success_checked_arguments success[\s\S]*SelfhostCheckedArgumentKind::FunctionValue candidate:[\s\S]*selfhost_name_scope_get scope expected[\s\S]*eq candidate\.def_id expected[\s\S]*ExpressionCheck::FunctionValue id:[\s\S]*function_argument_matches success scope id/,
    "stage1 must verify that explicit @ident keeps a FunctionValue checked-argument payload through body_line success",
);
assert.match(
    source,
    /pub fn selfhost_call_reduce_prefix_with_source_and_trailing_block %impure fn &Vec SelfhostToken impure fn str impure fn SelfhostTypeArena impure fn &SelfhostExprPrefixList impure fn &SelfhostNameScope impure fn &SelfhostValueTypeEvidenceTable impure fn &SelfhostCallableSignatureTable impure fn &Vec SelfhostCallableCandidate impure fn Option SelfhostTypeExpectation impure fn Option SelfhostTrailingBlockArgument Result SelfhostCallReduceOwnedResult SelfhostCallReduceError/,
    "source-backed call reduction must expose a dedicated trailing block argument boundary",
);
assert.match(
    source,
    /pub fn selfhost_expr_ascription_project_expectation %impure fn &Vec SelfhostToken impure fn str impure fn SelfhostTypeArena impure fn SelfhostSyntaxRange Result SelfhostExprAscriptionProjection SelfhostExprAscriptionError/,
    "type ascription must expose an arena-owner projection boundary",
);
assert.match(
    source,
    /pub fn selfhost_check_expr_reduce_body_segment_with_arena %impure fn &Vec SelfhostToken impure fn str impure fn SelfhostBodySegment impure fn SelfhostTypeArena impure fn &SelfhostNameScope impure fn &SelfhostValueTypeEvidenceTable impure fn &SelfhostCallableSignatureTable impure fn &Vec SelfhostCallableCandidate impure fn Option SelfhostTypeExpectation Result SelfhostExpressionLineCheckSuccess SelfhostExpressionLineCheckError/,
    "body segment connector must expose an arena-owner boundary for ascription projection and source-backed nested calls",
);
assert.match(
    source,
    /pub fn selfhost_check_expr_reduce_body_segment %impure fn &Vec SelfhostToken impure fn SelfhostBodySegment impure fn &SelfhostTypeArena impure fn &Vec SelfhostCallableCandidate impure fn Option SelfhostTypeExpectation Result SelfhostCallReduceResult SelfhostExpressionLineCheckError/,
    "body segment connector must expose a typed expression-line reduction boundary",
);
assert.match(
    source,
    /ge item_index item_count[\s\S]*SelfhostCallReduceErrorKind::PartialApplicationRejected/,
    "argument shortage must reject partial application instead of producing a function value",
);
assert.match(
    source,
    /ge param_idx param_count[\s\S]*eq item_index item_count[\s\S]*SelfhostCallReduceErrorKind::OverloadNoCandidate/,
    "extra argument expressions must be detected after consume-width scanning, not by raw item count",
);
assert.doesNotMatch(
    implementation,
    /let\s+argument_count\s+%i32\s+sub\s+item_count\s+1/,
    "call reduction must not derive arity from raw prefix item count",
);
assert.match(
    source,
    /SelfhostExprPrefixItemKind::BoolLiteral[\s\S]*SelfhostCallReduceErrorKind::ArgumentTypeMismatch/,
    "stage0 must include a mismatched literal argument rejection smoke check",
);
assert.match(
    source,
    /selfhost_check_expr_stage0_make_prefix_with_ascribed_first_arg[\s\S]*SelfhostExprPrefixItemKind::TypeAnnotationMarker[\s\S]*selfhost_check_expr_stage0_ascribed_argument_unsupported[\s\S]*SelfhostCallReduceErrorKind::UnsupportedArgumentExpression/,
    "stage0 must confirm that ascribed argument expressions fail closed without raw arity misclassification",
);
assert.match(
    source,
    /gt candidate_count 1[\s\S]*SelfhostCallReduceErrorKind::OverloadAmbiguous/,
    "multiple accepted candidates must remain ambiguous in the initial slice",
);
assert.match(
    source,
    /SelfhostGenericInferenceState::EvidenceMissing:[\s\S]*GenericInferenceEvidenceMissing[\s\S]*SelfhostGenericInferenceState::Conflict:[\s\S]*GenericInferenceConflict[\s\S]*SelfhostGenericInferenceState::Unsupported:[\s\S]*GenericInferenceUnsupported/,
    "generic inference failure states must fail closed with distinct errors",
);
assert.match(
    bodyLine,
    /pub fn selfhost_check_expr_reduce_body_segment[\s\S]*SelfhostBodySegmentKind::ExpressionLine:[\s\S]*selfhost_check_expr_reduce_expression_line_prefix tokens segment\.head arena candidates expected/,
    "borrowed ExpressionLine.head must remain routed to the source-less expression-line prefix reducer",
);
assert.match(
    source,
    /fn bind_function [\s\S]*selfhost_callable_signature_table_add signatures signature/,
    "function binding must register its signature in the shared table",
);
assert.match(
    source,
    /selfhost_name_scope_add_binding scope selfhost_name_binding_pending name kind span[\s\S]*ExpressionBinding::Function ty:[\s\S]*bind_function names values signatures signature[\s\S]*ExpressionBinding::Generic ty:[\s\S]*SelfhostGenericInferenceState::EvidenceMissing span[\s\S]*bind_function names values signatures signature/,
    "ordinary and generic functions must share the binding path and retain the inference state",
);
assert.match(
    source,
    /selfhost_expr_prefix_list_from_syntax_range tokens segment\.head[\s\S]*collect_candidates source tokens &prefix names signatures/,
    "stage1 smoke path must collect direct call candidates through scope and signature tables",
);
assert.match(
    bodyLine,
    /selfhost_expr_prefix_list_from_syntax_range tokens head[\s\S]*selfhost_call_reduce_prefix arena &prefix candidates expected[\s\S]*selfhost_expr_prefix_list_free prefix/,
    "expression-line prefix reducer must build and free a prefix list around call reduction",
);
assert.match(
    bodyLine,
    /selfhost_expr_prefix_list_from_syntax_range tokens head[\s\S]*selfhost_call_reduce_prefix_with_source tokens source arena &prefix scope value_types signatures candidates expected[\s\S]*selfhost_expr_prefix_list_free prefix/,
    "owner expression-line prefix reducer must build and free a prefix list around source-backed call reduction",
);
assertContainsInOrder(procedure("project_segment"), [
    "ascribed_expression tokens source constructors arena head expected some visible_labels signatures",
    "AscriptionError::Projection error: Result::Err SelfhostExpressionLineCheckError::AscriptionFailed error",
    "AscriptionError::Conflict conflict: Result::Err SelfhostExpressionLineCheckError::AscriptionExpectedTypeConflict conflict",
    "AscriptionError::OutOfMemory span:",
    "SelfhostCallReduceErrorKind::OutOfMemory span",
], "expression lines must preserve the failure kind when combining multiple annotations");
assertContainsInOrder(procedure("reduce_annotated_line"), [
    "SelfhostBodySegmentKind::ExpressionLine:",
    "project_segment tokens source constructors arena segment.head expected signatures",
    "let tail target.tail",
    "let requirement target.expected",
    "selfhost_check_expr_reduce_expression_line_prefix_with_arena tokens source tail ascribed_arena target scope value_types signatures candidates requirement",
], "source-backed expression lines must combine every annotation before reducing the inner expression");
assertContainsInOrder(procedure("selfhost_check_expr_reduce_block_intro_with_arena"), [
    "SelfhostBodySegmentKind::BlockIntro:",
    "project_segment tokens source some type_constructors signatures arena segment.head expected signatures",
    "selfhost_check_expr_reduce_block_intro_prefix_with_arena tokens source segment tail ascribed_arena target scope value_types signatures candidates requirement",
], "a trailing block must apply the same annotations to the result without flattening the block");
for (const [entry, constructors] of [
    ["selfhost_check_expr_reduce_body_segment_with_arena", "some type_constructors signatures"],
    ["selfhost_check_expr_reduce_body_segment_with_constructors_and_arena", "some constructors"],
]) {
    assertContainsInOrder(procedure(entry), [
        "reduce_annotated_line tokens source segment " + constructors + " arena scope value_types signatures candidates expected",
    ], entry + " must pass its visible type constructors into annotation checking");
}
assertContainsInOrder(procedure("can_check_ascription"), [
    expressionCheck("can_check_ascription", "arena", "ty", "outer.expected_type"),
    "then: true",
    "else:",
    "match outer.source:",
    "SelfhostTypeExpectationSource::CandidateArgument:",
    "and type_determined arena none ty type_determined arena none outer.expected_type",
    "_: false",
], "only a fully determined candidate parameter and annotation may postpone their comparison");
assertContainsInOrder(procedure("accepts_ascribed_argument"), [
    expressionCheck("accepts_ascribed_argument", "arena", "actual", "expected"),
    "then: true",
    "else: not type_determined arena none expected",
], "a checked argument must meet every concrete parameter type");
assertContainsInOrder(procedure("accept_ascribed_argument"), [
    "let argument matched.checked_argument",
    'if accepts_ascribed_argument field::get_ref &matched "arena" argument.value_type expected:',
    "then:",
    "include_ascription argument first",
    "selfhost_call_reduce_argument_match_state_new matched.arena matched.checked_tree width checked",
    "else:",
    "selfhost_type_arena_free matched.arena",
    "free matched.checked_tree",
    "SelfhostCallReduceErrorKind::ArgumentTypeMismatch argument.span",
], "a candidate rejected after checking an annotation must release its trial and identify the argument");
assertContainsInOrder(procedure("ascribed_failure"), [
    "match annotation:",
    "Option::None: error",
    "if and eq value.span.start error.span.start eq value.span.end error.span.end:",
    "SelfhostCallReduceErrorKind::ArgumentLiteralCharOutOfRange:",
    "SelfhostCallReduceErrorKind::AscribedLiteralCharOutOfRange error.span",
    "SelfhostCallReduceErrorKind::ArgumentTypeMismatch:",
    "SelfhostCallReduceErrorKind::ArgumentAscriptionExpectedTypeConflict span",
    "_: error",
    "else: error",
], "an invalid annotation must preserve a nested diagnostic or an out-of-range literal's span");
assertContainsInOrder(procedure("combine_ascription"), [
    "let ty annotation.expected_type",
    "let target outer.expected_type",
    "let fixed and gt unwrap_or selfhost_type_arena_function_arg_count &arena target 0 1 selfhost_type_arena_types_equal &arena ty target",
    "if or fixed refines_function &arena ty target:",
    "then: Result::Ok AscribedExpression arena tail expected some span",
    "if can_check_ascription &arena outer ty:",
    "then: Result::Ok AscribedExpression arena tail some annotation some span",
    "else:",
    "merge_patterns arena target ty",
    "SelfhostAscriptionExpectedTypeConflict annotation.source annotation.span outer.source outer.span",
    "Result::Err AscriptionError::Conflict conflict",
], "ascription projection must identify both constraints when the expression and the outer expectation conflict");
assert.doesNotMatch(
    bodyLine,
    /AscriptionExpectedTypeConflict %SelfhostTypeExpectation %SelfhostTypeExpectation|SelfhostExpressionLineCheckError::AscriptionExpectedTypeConflict\s+ascription_expectation\s+outer_expectation/,
    "ascription conflict errors must not expose arena-local expectation TypeIds after freeing the arena",
);
assert.match(
    source,
    /reduce_prefix source &type_prefix[\s\S]*token_count &reduced[\s\S]*SelfhostTypeExpectationSource::ExplicitAscription[\s\S]*selfhost_expr_ascription_projection_new allocated expectation tail/,
    "type ascription projection must use prefix-boundary reduction and explicit expectation evidence",
);
const stage1 = readRepoFile(repoRoot, "stdlib/neplg2/core/check/expr/stage1.nepl")
    .split("\n")
    .filter((line) => !line.startsWith("//:"))
    .join("\n");
assert.doesNotMatch(stage1, /selfhost_token_new|selfhost_body_segment_new|make_\w*tokens/);
assertContainsInOrder(
    stage1,
    [
        "fn bind ",
        "SelfhostDefKind::Function", "SelfhostDefKind::Local",
        "selfhost_check_expr_stage1_success_has_binary_octal_i32_arguments",
        "selfhost_check_expr_stage1_argument_is_i32_literal_range &first 10 1 2",
        "selfhost_check_expr_stage1_argument_is_i32_literal_range &second 10 2 3",
        "SelfhostCheckedArgumentKind::NamedValue value:",
        "definition_matches scope name SelfhostDefKind::Local value.def_id",
        "ExpressionScope::TypedLocal: bind initial source \"x\" ExpressionBinding::Local integer",
        "ExpressionScope::UntypedLocal: bind initial source \"x\" ExpressionBinding::Untyped",
        "ExpressionScope::Shadow:",
        "let callable bind initial source \"add\" ExpressionBinding::Function binary",
        "bind callable source \"add\" ExpressionBinding::Local integer",
        "v::get candidates call.candidate_index",
        "eq selected.def_id actual.candidate.def_id",
        "eq selected.callable_type actual.candidate.callable_type",
        "selfhost_check_expr_stage1_success_has_general_nested_overload_argument_order success",
        "selfhost_check_expr_stage1_general_nested_root_links_child_direct_call success \"add\"",
        "SelfhostTypeExpectationSource::OuterConsumerArgument",
        "selfhost_expression_line_check_error_is_ascription_expected_type_conflict error",
    ],
    "source cases must verify the selected identity, argument values, nested calls, and ascription errors",
);
for (const line of [
    '"add 1 2" ExpressionScope::Binary ExpressionCheck::SourceFreeCall',
    '"add 1:\\n    add 1 1" ExpressionScope::Binary ExpressionCheck::SourceFreeBlock',
    '"add 0b1010 0o12" ExpressionScope::Binary ExpressionCheck::Radix',
    '"%i32 add 1 2" ExpressionScope::Ascribed ExpressionCheck::Call',
    '"%i32 %. add 1 2" ExpressionScope::Ascribed ExpressionCheck::Call',
    '"%. %i32 add 1:\\n    42" ExpressionScope::Ascribed ExpressionCheck::LiteralBlock',
    '"%i32 add 1 2" ExpressionScope::Ascribed ExpressionCheck::OuterConflict',
    '"%. %i32 add 1 2" ExpressionScope::Ascribed ExpressionCheck::OuterConflict',
    '"add %i32 1 2" ExpressionScope::Binary ExpressionCheck::Call',
    '"add %bool 1 2" ExpressionScope::Binary SelfhostCallReduceErrorKind::ArgumentAscriptionExpectedTypeConflict',
    '"add x 2" ExpressionScope::TypedLocal ExpressionCheck::Named "x"',
    '"add x 2" ExpressionScope::UntypedLocal SelfhostCallReduceErrorKind::ArgumentNamedValueEvidenceMissing',
    '"add %i32 x 2" ExpressionScope::TypedLocal ExpressionCheck::Named "x"',
    '"add add 1 2 3" ExpressionScope::Binary ExpressionCheck::Call',
    '"outer add 1 2 3" ExpressionScope::Outer ExpressionCheck::Nested',
    '"outer add 1 2 3" ExpressionScope::OuterDuplicate SelfhostCallReduceErrorKind::OverloadAmbiguous',
    '"add add 2" ExpressionScope::Shadow ExpressionCheck::Named "add"',
    '"takes @add" ExpressionScope::Takes ExpressionCheck::FunctionValue',
    '"takes add" ExpressionScope::Takes ExpressionCheck::FunctionValue SelfhostDefId 0',
    '"takes %fn i32 . add" ExpressionScope::TakesUnaryFirst ExpressionCheck::FunctionValue SelfhostDefId 0',
    '"takes %fn . i32 @add" ExpressionScope::TakesUnaryLast ExpressionCheck::FunctionValue SelfhostDefId 1',
    '"add 1" ExpressionScope::Binary SelfhostCallReduceErrorKind::PartialApplicationRejected',
    '"add 1:\\n    add 1 1" ExpressionScope::Binary ExpressionCheck::Call',
    '"add 1:\\n    42" ExpressionScope::Binary ExpressionCheck::LiteralBlock',
    '"add 1:\\n    x" ExpressionScope::WithLocal ExpressionCheck::NamedBlock',
    '"add 1:\\n    42 43" ExpressionScope::Binary SelfhostCallReduceErrorKind::UnsupportedArgumentExpression',
    '"add 1:\\n    unit\\n    add 1 1" ExpressionScope::Binary ExpressionCheck::BlockSequence',
    '"add 1:\\n    unit; add 1 1" ExpressionScope::Binary ExpressionCheck::BlockSequence',
    '"add 1:\\n    1\\n    add 1 1" ExpressionScope::Binary SelfhostCallReduceErrorKind::ArgumentTypeMismatch',
    '"add 1:\\n    add 1:\\n        add 1 1" ExpressionScope::Binary ExpressionCheck::Call',
    '"add 1:\\n    1 |> add 1" ExpressionScope::Binary ExpressionCheck::Call',
]) {
    assert.ok(stage1.includes("check_expression " + line), "missing parsed expression case " + line);
}
const pipeStage = readRepoFile(repoRoot, "stdlib/neplg2/core/check/expr/stage1_pipe.nepl")
    .split("\n")
    .filter((line) => !line.startsWith("//:"))
    .join("\n");
assert.match(implementation, /#import "\.\/stage1_pipe" as @merge/);
assertContainsInOrder(
    pipeStage,
    ["selfhost_expression_line_check_error_is_call_reduce_kind error kind",
        "PipeMissingLeftOperand:", "eq span.start 0 eq span.end 2",
        "PipeMissingRightTarget:", "eq span.start sub end 2 eq span.end end"],
    "missing pipe operands must identify the operator span",
);
assert.doesNotMatch(pipeStage, /selfhost_token_new|selfhost_body_segment_new|make_pipe_\w*tokens/);
assertContainsInOrder(
    stage1,
    [
        "lexer::lex_all_with_file_id source 0",
        "selfhost_syntax_range_new_unchecked 0 sub v::len &tokens 1 span",
        "selfhost_body_segment_list_from_envelope &tokens range",
        "selfhost_body_segment_list_len &list 1",
        "selfhost_body_segment_list_get &list 0",
        " free list",
        "check_input &tokens source segment scope expected",
        "v::free tokens",
    ],
    "pipe cases must run the lexer and parser and preserve the parsed expression through type checking",
);
assertContainsInOrder(
    stage1,
    [
        "match segment.kind:",
        "SelfhostBodySegmentKind::ExpressionLine:",
        "selfhost_check_expr_reduce_body_segment_with_arena tokens source segment arena scope values signatures candidates outer",
        "SelfhostBodySegmentKind::BlockIntro:",
        "selfhost_check_expr_reduce_block_intro_with_arena tokens source segment arena scope values signatures candidates outer",
        "expression_matches &success candidates scope expected",
        "selfhost_expression_line_check_success_free success",
        "pipe_diagnostic_matches error kind source",
    ],
    "a failed setup or unexpected diagnostic cannot satisfy a pipe case",
);
assertContainsInOrder(
    implementation,
    [
        "fn check_application ",
        "selfhost_checked_expr_tree_add_direct_call current candidate result_type span head.span &args",
        "selfhost_type_arena_function_effect &checked callable",
        "selfhost_checked_expr_tree_add_indirect_call current value result_type span head.span effect &args",
        "check_application tokens source checked next_tree v::empty prefix scope values signatures candidate result_type some root",
        "selfhost_reduced_call_new candidate_index v::len &args state.result_type span",
        "SelfhostCallReduceResult::IndirectCall call",
        "finish_application applied candidate_index head.span",
        "fn selfhost_call_reduce_expected_candidate_transaction_loop ",
        "impure fn Option SelfhostTypeExpectation",
        "match ambiguity:",
        "SelfhostCallReduceErrorKind::OverloadAmbiguous SelfhostCallReduceErrorKind::PipeTargetAmbiguous",
        "selfhost_type_arena_fork arena",
        "selfhost_checked_expr_tree_fork checked_tree",
        "head idx candidate expected trailing_block",
        "Option::Some input:",
        "check_with_first_argument tokens source candidate_arena candidate_tree prefix scope value_types signatures idx candidate expected trailing_block head item_count input",
        "match choose_call arena checked_tree source tokens head.span candidates prior &previous candidate &owned prefix:",
        "Preference::Later:",
        "selfhost_call_reduce_owned_result_free previous",
        "Preference::Earlier:",
        "selfhost_call_reduce_owned_result_free owned",
        "Preference::Ambiguous:",
        "rejection prior some span some previous",
        "selfhost_call_reduce_candidate_error_is_retryable e",
        "fn selfhost_call_reduce_expected_candidates_with_source ",
        "SelfhostCallReduceErrorKind::OverloadNoCandidate SelfhostCallReduceErrorKind::PipeTargetNoApplicableCandidate",
        "fn selfhost_call_reduce_named_prefix_with_source_and_trailing_block ",
        "selfhost_call_reduce_expected_candidates_with_source tokens source arena checked_tree prefix scope value_types signatures candidates expected trailing_block head none item_count",
    ],
    "calls must test argument consumption even without an expected result and isolate candidate trees",
);
for (const [scope, registration] of [
    ["UnaryBinary", "overloads initial source unary binary"],
    ["BinaryUnary", "overloads initial source binary unary"],
    ["UnaryNullary", "overloads initial source unary nullary"],
    ["Duplicate", "overloads initial source binary binary"],
    ["WithLocal", 'bind overloads initial source unary binary source "x" ExpressionBinding::Local integer'],
    ["WithSum", 'bind overloads initial source unary binary source "sum" ExpressionBinding::Function binary'],
    ["WithUse", 'bind overloads initial source unary binary source "use" ExpressionBinding::Function binary'],
]) {
    assert.ok(stage1.replace(/\s+/g, " ").includes("ExpressionScope::" + scope + ": " + registration));
}
assertContainsInOrder(stage1, [
    "fn pipe_selection_matches ",
    "eq call.candidate_index expected.index",
    "eq call.argument_count expected.arity",
    "SelfhostCheckedExprNodeKind::DirectCall actual:",
    "eq arity expected.arity eq actual.candidate.def_id expected.definition",
], "candidate order, definition identity, and arity must be checked independently");
assertContainsInOrder(stage1, [
    "ExpressionScope::BooleanInteger:",
    'let local bind initial source "x" ExpressionBinding::Local integer',
    "overloads local source bool_pair binary",
    "ExpressionScope::IntegerBoolean:",
    'let local bind initial source "x" ExpressionBinding::Local integer',
    "overloads local source binary bool_pair",
], "same-arity overloads must be tested in both orders after an unrelated definition");
assertContainsInOrder(pipeStage, [
    "fn check_pipe_selection ",
    "let first PipeSelection 0 SelfhostDefId 0 1",
    "let second PipeSelection 1 SelfhostDefId 1 2",
    "let earlier PipeSelection 0 SelfhostDefId 1 2",
    "let later PipeSelection 1 SelfhostDefId 2 2",
    "let selection check_pipe_selection",
    "or selection",
], "the pipe suite must compare the original candidate number and the selected definition");
const pipeCases = [
    ["x |> add", "WithLocal", "SelectedTarget first"],
    ["x |> add 2", "WithLocal", "SelectedTarget second"],
    ["add 1 2 |> add 3", "UnaryBinary", "SelectedTarget second"],
    ["1 |> %i32 add 2", "UnaryBinary", "SelectedTarget second"],
    ["1 |> add 2 |> add 3", "UnaryBinary", "SelectedTarget second"],
    ["1 |> add:\\n    42", "UnaryBinary", "SelectedTarget second"],
    ["x |> add x", "BooleanInteger", "SelectedTarget later"],
    ["x |> add x", "IntegerBoolean", "SelectedTarget earlier"],
    ["true |> add false", "IntegerBoolean", "SelectedTarget later"],
    ["add 1 1", "UnaryBinary", "Prefix"],
    ["add 1 1", "BinaryUnary", "Prefix"],
    ["1 |> add 2", "Binary", "Direct"],
    ["1 |> add 2", "UnaryBinary", "Direct"],
    ["1 |> add 2", "BinaryUnary", "Direct"],
    ["1 |> %i32 add 2", "Binary", "AscribedTarget"],
    ["1 |> %i32 add 2", "UnaryBinary", "AscribedTarget"],
    ["1 |> add %i32 2", "UnaryBinary", "AscribedSuffix"],
    ["1 |> add x", "WithLocal", "NamedSuffix"],
    ["1 |> add sum 2 3", "WithSum", 'NestedSuffix "sum"'],
    ["1 |> add add 2 3", "UnaryBinary", 'NestedSuffix "add"'],
    ["add 1 2 |> use 3", "WithUse", "NestedLeft"],
    ["1 |> add:\\n    add 1 1", "Binary", "TrailingBlock"],
    ["1 |> add:\\n    add 1 1", "UnaryBinary", "TrailingBlock"],
    ["1 |> add:\\n    add 1 1", "BinaryUnary", "TrailingBlock"],
    ["1 |> add 2 |> add 3", "Binary", "Chain"],
    ["1 |> add 2 |> add:\\n    add 1 1", "Binary", "ChainBlock"],
];
const rejectedPipes = [
    ["x |> add false", "BooleanInteger", "PipeTargetNoApplicableCandidate"],
    ["add 1 1", "UnaryNullary", "OverloadNoCandidate"],
    ["add 1 1", "Duplicate", "OverloadAmbiguous"],
    ["|> add 1", "Empty", "PipeMissingLeftOperand"],
    ["1 |>", "Empty", "PipeMissingRightTarget"],
    ["1 |> 2", "Empty", "PipeRightTargetUnsupported"],
    ["1 |> %bool add 2", "Binary", "PipeTargetAscriptionTypeMismatch"],
    ["1 |> %fn i32 fn i32 i32 add 2", "Binary", "PipeTargetAscriptionTypeMismatch"],
    ["1 |> %i32 add 2", "Duplicate", "PipeTargetAmbiguous"],
    ["1 |> add 2", "UnaryNullary", "PipeTargetNoApplicableCandidate"],
    ["1 |> add 2", "Duplicate", "PipeTargetAmbiguous"],
    ["1 2 |> add 3", "Binary", "PipeLeftSegmentNotSingleValue"],
    ["1 |> answer", "Answer", "PipeTargetRequiresInput"],
    ["1 |> add 2 |>", "Binary", "PipeMissingRightTarget"],
    ["1 |> add 2 |> 3", "Binary", "PipeRightTargetUnsupported"],
    ["1 |> add:\\n    add 1 1", "Unary", "UnexpectedTrailingBlockArgument"],
];
for (const [cases, expectedType] of [[pipeCases, "ExpressionCheck"], [rejectedPipes, "SelfhostCallReduceErrorKind"]]) {
    for (const [expression, scope, expectation] of cases) {
        const test = 'check_expression "' + expression + '" ExpressionScope::' + scope + " " + expectedType + "::" + expectation;
        assert.ok(pipeStage.includes(test), "missing executable pipe case " + test);
    }
}
for (const check of [
    "success_has_pipe_argument_order", "success_has_ascribed_pipe_argument_order",
    "success_has_pipe_suffix_ascribed_argument_order", "success_has_pipe_suffix_named_argument_order",
    "success_has_pipe_suffix_nested_argument_order", "pipe_suffix_nested_call_root_links_child_direct_call",
    "success_has_pipe_left_nested_overload_argument_order", "pipe_left_nested_root_links_child_direct_call",
    "success_has_pipe_trailing_block_argument_order", "pipe_trailing_block_root_links_block_result",
    "success_has_pipe_chain_argument_order", "pipe_chain_root_links_previous_direct_call",
    "success_has_pipe_chain_trailing_block_argument_order", "pipe_chain_root_links_previous_direct_call_and_block_result",
]) {
    assert.ok(pipeStage.includes("selfhost_check_expr_stage1_" + check + " success"), "missing checked tree assertion " + check);
}
assert.match(pipeStage, /pipe_trailing_block_body_call_ok [\s\S]*?argument_is_i32_literal_range &first 1 1 2 selfhost_check_expr_stage1_argument_is_i32_literal_range &second 1 2 3/);
assert.match(pipeStage, /pipe_left_nested_root_links_child_direct_call [\s\S]*?argument_is_checked_expr_range &first 0 3[\s\S]*?pipe_left_nested_child_arguments_ok tree child_expr "add"/);
assert.match(pipeStage, /SelfhostCheckedExprNodeKind::BlockResult body_expr:[\s\S]*?pipe_trailing_block_body_call_ok tree body_expr/);
assert.match(pipeStage, /pipe_suffix_nested_call_child_arguments_ok tree child_expr expected_child_name/);
assert.match(pipeStage, /argument_is_named_value_range &second/);
assertContainsInOrder(
    implementation,
    [
        "pub fn selfhost_check_expr_stage1_body_line ",
        "selfhost_check_expr_stage1_pipe_body_line",
        "selfhost_check_expr_stage1_trailing_block_argument_body_line",
        "selfhost_check_expr_stage1_trailing_block_sequence_body_line",
        "selfhost_check_expr_stage1_trailing_block_nested_body_line",
    ],
    "the expression suite must run both pipe and ordinary block cases",
);
for (const suite of ["pipe_chain_failclosed", "pipe_failclosed", "pipe_unascribed_target_argument_narrowing"]) {
    const name = "selfhost_check_expr_stage1_" + suite + "_body_line";
    assert.ok(pipeStage.includes("pub fn " + name + " "));
    assert.ok(pipeStage.slice(pipeStage.indexOf("pub fn selfhost_check_expr_stage1_pipe_body_line ")).includes(" " + name + "\n"));
}
assertContainsInOrder(
    stage1,
    [
        "fn bind ",
        "selfhost_name_scope_add_binding scope selfhost_name_binding_pending name kind span",
        "let id selfhost_name_scope_add_result_def_id &added",
        "ExpressionBinding::Function ty:",
        "selfhost_callable_signature_new id ty",
        "ExpressionBinding::Local ty:",
        "selfhost_value_type_evidence_new id ty span",
        "ExpressionBinding::Untyped:",
        "fn overloads ",
        'let one bind initial source "add" ExpressionBinding::Function first',
        'bind one source "add" ExpressionBinding::Function second',
    ],
    "stage1 must bind signatures and locals by declaration ID while preserving overload order",
);
assert.match(
    bodyLine,
    /SelfhostBodySegmentKind::BlockIntro:[\s\S]*SelfhostExpressionLineCheckError::NotExpressionLine/,
    "BlockIntro must be rejected instead of being flattened through expression reduction",
);
assert.match(
    bodyLine,
    /pub fn selfhost_check_expr_reduce_block_intro_with_arena %impure fn &Vec SelfhostToken impure fn str impure fn SelfhostBodySegment impure fn SelfhostTypeArena impure fn &SelfhostNameScope impure fn &SelfhostValueTypeEvidenceTable impure fn &SelfhostCallableSignatureTable impure fn &Vec SelfhostCallableCandidate impure fn Option SelfhostTypeExpectation Result SelfhostExpressionLineCheckSuccess SelfhostExpressionLineCheckError/,
    "BlockIntro must have a dedicated owner-returning reduction boundary",
);
assert.match(
    bodyLine,
    /selfhost_trailing_block_argument_new segment\.body block_span[\s\S]*selfhost_call_reduce_prefix_with_source_and_trailing_block tokens source arena &prefix scope value_types signatures candidates expected some trailing/,
    "BlockIntro reduction must pass the body envelope as trailing-block evidence without flattening it",
);
assertContainsInOrder(
    implementation,
    [
        "fn checked_block_value ",
        "selfhost_call_reduce_argument_match_direct_with_source",
        "ne value.next_index count",
        "SelfhostCallReduceErrorKind::UnsupportedArgumentExpression",
        "SelfhostCheckedExprNodeKind::Value value.kind",
        "selfhost_checked_expr_tree_add_node checked_tree node",
        "fn check_block_expression ",
        "selfhost_call_reduce_pipe_operator_index",
        "eq 0 v::len candidates",
        "checked_block_value tokens source arena tree",
    ],
    "standalone block values must consume every item and preserve the checked literal or binding in the tree",
);
assert.match(
    source,
    /fn selfhost_call_reduce_trailing_block_segment_result[\s\S]*SelfhostBodySegmentKind::ExpressionLine:[\s\S]*selfhost_block_body_result_input_from_segment tokens source scope signatures segment[\s\S]*check_block_expression tokens source arena checked_tree prefix scope value_types signatures candidates expected[\s\S]*SelfhostBodySegmentKind::BlockIntro:[\s\S]*selfhost_expr_prefix_list_from_syntax_range tokens segment\.head[\s\S]*collect_candidates source tokens &prefix scope signatures[\s\S]*selfhost_trailing_block_argument_new segment\.body block_span[\s\S]*selfhost_call_reduce_prefix_with_source_in_tree tokens source arena checked_tree &prefix scope value_types signatures &candidates some expected some trailing/,
    "call reduction must use one segment dispatcher for expression lines and nested BlockIntro bodies without flattening the body range",
);
assert.match(
    source,
    /fn selfhost_call_reduce_trailing_block_body_single_result[\s\S]*SelfhostTypeExpectationSource::BlockResult[\s\S]*selfhost_call_reduce_trailing_block_segment_result tokens source arena checked_tree scope value_types signatures block_expected segment[\s\S]*selfhost_checked_expr_tree_add_block_result body_tree expected_type block_span body_expr[\s\S]*selfhost_checked_argument_checked_expr item_index item_index expected_type block_span expr_id[\s\S]*selfhost_call_reduce_trailing_block_body_result[\s\S]*selfhost_block_body_result_segments_from_trailing_block tokens block_arg[\s\S]*selfhost_call_reduce_trailing_block_body_segments_result tokens source arena checked_tree scope value_types signatures expected_type segments block_arg\.span item_index/,
    "call reduction must segment a trailing block body once, then wrap the checked segment root as a CheckedExpr payload pointing at a BlockResult node",
);
assert.match(
    source,
    /fn selfhost_call_reduce_trailing_block_sequence_loop[\s\S]*selfhost_checked_expr_tree_add_block_sequence checked_tree expected_type block_span body_exprs[\s\S]*selfhost_checked_argument_checked_expr item_index item_index expected_type block_span expr_id/,
    "multi-expression trailing block reduction must return a CheckedExpr BlockSequence payload at loop completion",
);
assert.match(
    source,
    /fn selfhost_call_reduce_trailing_block_sequence_line_expected[\s\S]*SelfhostTypeId fn SelfhostTypeId[\s\S]*\\expected_type\\unit_type\\idx\\count\\line_span[\s\S]*eq idx sub count 1[\s\S]*SelfhostTypeExpectationSource::BlockResult[\s\S]*SelfhostTypeExpectationSource::BlockSequenceDiscardedExpression/,
    "multi-expression trailing block reduction must use the outer expected type only for the last expression and a pre-resolved unit type for discarded earlier expressions",
);
assertContainsInOrder(procedure("selfhost_call_reduce_pipe_operator_index"), [
    "while and lt idx item_count and valid is_none selected:",
    "SelfhostExprPrefixItemKind::PipeOperator:",
    "set selected some idx",
    "SelfhostCallReduceErrorKind::InternalInvariant SelfhostCallReduceErrorKind::PipeTargetInternalInvariant",
], "pipe reduction must stop at the first operator and retain the range-specific diagnostic");
assertContainsInOrder(evidence, [
    "is_some evidence_scope tree",
    "context_dependent item",
    "source_span_contains range item.span",
    "depends_on_expectation arena tokens source item index expected",
    "SelfhostCallReduceErrorKind::OverloadAmbiguous: true",
    "SelfhostCallReduceErrorKind::PipeTargetAmbiguous: true",
    "SelfhostCallReduceErrorKind::OutOfMemory: some error",
], "a contextual comparison is scoped, non-recursive and cannot mask allocation failures");
assertContainsInOrder(procedure("nested_evidence"), [
    "fork_for_evidence checked_tree range",
    "nested_candidates tokens source arena &probe prefix",
    "free probe",
    "Result::Ok _: none",
    "evidence::diagnostic e head.span false",
], "a nested comparison must not return a tentative candidate");
assertContainsInOrder(procedure("application_evidence"), [
    "fork_for_evidence checked_tree window",
    "selfhost_call_reduce_expected_candidate_transaction_loop tokens source arena &probe",
    "free probe",
    "evidence::diagnostic e head.span is_some later",
    "Option::Some ignored: selfhost_call_reduce_owned_result_free ignored",
], "a contextual comparison must release all temporary expression trees");
assertContainsInOrder(procedure("selfhost_call_reduce_expected_candidate_transaction_loop"), [
    "let conflict if is_some rejection:",
    "then: application_evidence tokens source",
    "Option::None: Result::Ok some chosen",
    "selfhost_call_reduce_owned_result_free chosen",
    "SelfhostCallReduceErrorKind::PipeTargetAmbiguous",
    "check_with_first_argument tokens source candidate_arena candidate_tree prefix scope value_types signatures idx candidate expected trailing_block head item_count input",
    "Continuation::Remaining rest:",
    "continue_pipe tokens source owned prefix scope value_types signatures rest",
    "choose_call arena checked_tree source tokens head.span candidates prior &previous candidate &owned prefix",
], "pipe overloads must retain the original candidate index and the expected result throughout each trial");
assertContainsInOrder(procedure("shared_input_type"), [
    "selfhost_type_arena_function_arg arena candidate.callable_type 0",
    "type_determined arena none ty",
    "selfhost_type_arena_types_equal arena previous ty",
    "set shared none",
], "only a fully determined first parameter common to all candidates may constrain the preceding stage");
assertContainsInOrder(procedure("operand_expectation"), [
    "let common shared_input_type &arena candidates",
    "only_matching_result &arena candidates target.expected_type",
    "project_parameter arena unwrap output target.expected_type formal",
    "projected_operand allocated span",
], "project the result onto the first parameter before checking the operand");
assertContainsInOrder(procedure("projected_operand"), [
    "type_determined &updated none ty",
    "SelfhostTypeExpectationSource::OuterConsumerArgument",
], "an expected result may supply a first parameter only when its projection determines the type");
assertContainsInOrder(procedure("following_pipe_input"), [
    "collect_candidates source tokens stage.head scope signatures SelfhostCandidatePosition::Application",
    "let alternatives or stage.alternatives filters_input &arena &candidates",
    "operand_expectation arena &candidates stage.expected stage.head.span",
    "v::free candidates",
    "if and unresolved is_none known:",
    "project_first_argument tokens source updated prefix scope values signatures unwrap candidate stage.expected stage.suffix stage.end stage.head.span",
    "projected_operand result stage.head.span",
    "let select or alternatives is_none expectation",
], "the next stage must use only available arguments to refine an unresolved input");
assertContainsInOrder(procedure("prepend_pipe_stage"), [
    "prepare_pipe_stage tokens source suffix.arena prefix signatures expected pipe end",
    "following_pipe_input tokens source prepared.arena prefix scope values signatures stage",
    "let required input.expected",
    "v::push stages stage",
    "Result::Ok PipeSuffix arena updated pipe required",
    "v::free v::into_owner e",
    "selfhost_type_arena_free arena",
], "a projected input must refer to the arena retained for the preceding stage");
assertContainsInOrder(procedure("pipe_suffix"), [
    "let mut index sub count 1",
    "while gt index first:",
    "SelfhostExprPrefixItemKind::PipeOperator: true",
    "prepend_pipe_stage tokens source suffix prefix scope values signatures index",
    "set index sub index 1",
], "pipe input types must flow from the last stage to the first");
assertContainsInOrder(procedure("check_pipe_source"), [
    "pipe_suffix tokens source arena prefix scope values signatures expected 0 count",
    "let alternatives and suffix.alternatives is_none required",
    "Continuation::Remaining rest",
    "check_named_expression tokens source suffix.arena tree prefix scope values signatures candidates required none head end",
    "continue_pipe tokens source left prefix scope values signatures rest",
    "v::free stages",
], "direct calls and pipe stages must share the same constraints from later calls");
assertContainsInOrder(procedure("selfhost_call_reduce_pipe_chain_with_source"), [
    "pipe_suffix tokens source input.arena prefix scope value_types signatures expected pipe_index item_count",
    "let required suffix.expected",
    "prepare_pipe_stage tokens source suffix.arena prefix signatures required pipe_index end",
    "apply_pipe_stage tokens source first",
    "let remaining PipeRemainder &stages checked.remaining trailing_block",
    "continue_pipe tokens source checked.owned",
    "v::free stages",
], "the stages remain available until each candidate and the surviving suffix have been checked");
assertContainsInOrder(procedure("continue_pipe"), [
    "let mut index rest.count",
    "while gt index 0:",
    "set index sub index 1",
    "checked_pipe_input owned stage.pipe",
    "let suffix PipeRemainder stages index rest.trailing",
    "apply_pipe_stage tokens source next",
    "set index checked.remaining",
], "each stage must consume the preceding value once and advance beyond any suffix checked in a trial");
assertContainsInOrder(procedure("check_pipe_operand"), [
    "selfhost_call_reduce_pipe_operator_index prefix 0 input.pipe_index",
    "Option::None:",
    "selfhost_call_reduce_argument_match_at_with_source_or_nested tokens source arena checked_tree prefix scope value_types signatures SelfhostNestedArgumentBoundary::FinalRange 0 input.pipe_index first_arg_type rhs_head",
    "Option::Some first:",
    "selfhost_type_expectation_new first_arg_type SelfhostTypeExpectationSource::CandidateArgument rhs_head.span",
    "selfhost_call_reduce_pipe_chain_with_source tokens source initial prefix scope value_types signatures some target none input.pipe_index first",
    "checked_pipe_input owned input.pipe_index",
], "a candidate must constrain its entire left operand, including earlier stages");
assertContainsInOrder(implementation, [
    "fn finish_with_first_argument ",
    "selfhost_call_reduce_push_checked_argument arena checked_arguments checked_tree left_argument rhs_head.span",
    "check_application tokens source first_arena first_tree first_arguments prefix scope value_types signatures candidate candidate.callable_type none 1 rhs_suffix_index item_count expected trailing_block rhs_head call_span false",
    "finish_application applied candidate_index call_span",
    "fn check_with_first_argument ",
    "selfhost_call_reduce_generic_state_error candidate",
    "SelfhostCallReduceErrorKind::PipeTargetRequiresInput",
    "selfhost_type_arena_function_arg &arena candidate.callable_type 0",
    "match input.left_argument:",
    "Option::Some left:",
    expressionCheck("check_with_first_argument", "&arena", "left.value_type", "first_arg_type"),
    "finish_with_first_argument tokens source arena checked_tree prefix scope value_types signatures candidate_index candidate expected trailing_block rhs_head item_count input.suffix_index param_count left",
    "Option::None:",
    "check_pipe_operand tokens source arena checked_tree prefix scope value_types signatures input first_arg_type rhs_head",
    "eq matched.next_index input.pipe_index",
    "finish_with_first_argument tokens source next_arena next_tree prefix scope value_types signatures candidate_index candidate expected trailing_block rhs_head item_count input.suffix_index param_count left",
    "SelfhostCallReduceErrorKind::PipeLeftSegmentNotSingleValue",
    "fn checked_pipe_input ",
    "selfhost_checked_argument_checked_expr 0 next_pipe_index call.result_type call.span root_expr",
    "PipeInput arena checked_tree some checked_left",
], "pipe arguments and previous stages must be checked against each candidate's first parameter");
assertContainsInOrder(pipeCandidates, [
    "let input LeadingArgument pipe_index rhs_suffix_index left_argument",
    "gt count 1",
    "Option::Some rest: Continuation::Remaining rest",
    "Option::None: Continuation::Complete CallArguments input.suffix_index InferenceTarget::Call",
    "selfhost_call_reduce_expected_candidates_with_source tokens source arena checked_tree prefix scope value_types signatures &pipe_candidates expected trailing_block rhs_head some input item_count continuation",
    "match v::get &pipe_candidates 0:",
    "SelfhostCallReduceErrorKind::PipeTargetUnresolved",
    "check_with_first_argument tokens source arena checked_tree prefix scope value_types signatures 0 candidate expected trailing_block rhs_head item_count input",
    "v::free pipe_candidates",
    "reduced",
], "overloaded pipe targets must share the source-backed candidate transaction and release their list exactly once");
assert.equal(pipeCandidates.match(/v::free pipe_candidates/g)?.length, 1);
assertContainsInOrder(procedure("prepare_pipe_stage"), [
    "SelfhostCallReduceErrorKind::PipeMissingLeftOperand",
    "SelfhostCallReduceErrorKind::PipeMissingRightTarget",
    "ascribed_operand tokens source arena prefix rhs_index item_count expected signatures",
    "SelfhostExprArgumentMatchErrorKind::AscriptionExpectedTypeConflict: SelfhostCallReduceErrorKind::PipeTargetAscriptionTypeMismatch",
    "let index target.first",
    "let requirement target.expected",
    "let annotation target.annotation",
    "let updated ascribed_arena target",
    "selfhost_expr_prefix_list_get prefix index",
    "SelfhostExprPrefixItemKind::NamedValue:",
    "PipeStage pipe_index item_count item add index 1 requirement annotation",
], "each target must retain its source range and the result constraint from its annotations");
assertContainsInOrder(procedure("apply_pipe_stage"), [
    "collect_candidates source tokens stage.head scope signatures SelfhostCandidatePosition::Application",
    "let pending and stage.alternatives",
    "let remaining if pending some rest none",
    "let trailing_block if eq rest.count 0 rest.trailing none",
    "select_with_first_argument tokens source arena tree prefix scope value_types signatures candidates stage.expected trailing_block left stage.head stage.end stage.pipe stage.suffix remaining",
    "let count if pending 0 rest.count",
    "SelfhostCallReduceErrorKind::ExpectedTypeMismatch",
    "let local match stage.annotation:",
    "Option::Some span: and eq e.span.start span.start eq e.span.end span.end",
    "SelfhostCallReduceErrorKind::PipeTargetAscriptionTypeMismatch",
    "else: Result::Err e",
], "an annotated stage must constrain the result of applying the target to its input and suffix");
assert.doesNotMatch(implementation, /\bascribed_pipe_candidate\b|\btarget_ascription\b/, "pipe annotations must never preselect a function by its signature");
assert.match(
    source,
    /pub fn selfhost_call_reduce_prefix %fn[\s\S]*SelfhostExprPrefixItemKind::NamedValue:[\s\S]*selfhost_call_reduce_named_prefix arena prefix candidates expected head item_count[\s\S]*SelfhostCallReduceErrorKind::UnsupportedPrefixItem/,
    "source-less call reduction must remain named-head only and must not accept pipe without source-backed evidence",
);
assert.match(
    source,
    /fn selfhost_call_reduce_trailing_block_sequence_loop[\s\S]*\\expected_type\\unit_type\\segments\\idx\\count\\item_index\\block_span[\s\S]*selfhost_call_reduce_trailing_block_sequence_line_expected expected_type unit_type idx count line_span[\s\S]*selfhost_call_reduce_trailing_block_segment_result tokens source arena checked_tree scope value_types signatures line_expected segment[\s\S]*v::push body_exprs body_expr[\s\S]*selfhost_call_reduce_trailing_block_sequence_loop tokens source checked_arena body_tree next_body_exprs scope value_types signatures expected_type unit_type/,
    "multi-expression trailing block reduction must check each segment through the shared dispatcher and collect checked root expression ids",
);
assert.match(
    source,
    /fn selfhost_call_reduce_trailing_block_body_segments_result[\s\S]*let count %i32 selfhost_body_segment_list_len &segments[\s\S]*eq count 0[\s\S]*TrailingBlockBodyEmpty[\s\S]*eq count 1[\s\S]*selfhost_call_reduce_trailing_block_body_single_result tokens source arena checked_tree scope value_types signatures expected_type segments block_span item_index[\s\S]*selfhost_type_arena_find_kind &arena SelfhostTypeKind::Unit[\s\S]*selfhost_call_reduce_trailing_block_sequence_loop tokens source arena checked_tree body_exprs scope value_types signatures expected_type unit_type[\s\S]*TrailingBlockBodyUnitTypeMissing/,
    "multi-segment trailing block bodies must segment once, resolve the unit type once, and branch to the BlockSequence reducer instead of using a MultipleSegments error fallback",
);
assert.match(
    bodyLine,
    /borrowed API[\s\S]*selfhost_check_expr_reduce_body_segment_with_arena/,
    "borrowed expression-line connector must document that percent ascription uses the owner-returning API",
);
assert.doesNotMatch(
    bodyLine,
    /selfhost_expr_prefix_list_from_syntax_range\s+tokens\s+segment\.body/,
    "BlockIntro.body must not be passed directly to flat prefix expression reduction",
);
assert.doesNotMatch(
    implementation,
    /selfhost_expr_prefix_list_from_syntax_range\s+tokens\s+block_arg\.body/,
    "trailing block body must be segmented before any prefix list is built",
);
assert.doesNotMatch(
    implementation,
    /Option\s+SelfhostTypeId[\s\S]{0,80}(expected|Expectation)|expected[\s\S]{0,80}Option\s+SelfhostTypeId/,
    "expected type must not be represented as a bare Option SelfhostTypeId",
);
assert.doesNotMatch(
    implementation,
    /SelfhostHirExpr|SelfhostHirExprPayload|selfhost_hir_expr_call/,
    "initial call reduction must not allocate or mutate HIR directly",
);
assert.doesNotMatch(
    moduleChecker,
    /selfhost_call_reduce_prefix|SelfhostCallReduce|SelfhostTypeExpectation|SelfhostCallableCandidate/,
    "module item checker must not own expression call reduction",
);
assert.doesNotMatch(
    parserPrefix,
    /selfhost_call_reduce_prefix|SelfhostCallReduce|SelfhostTypeExpectation|SelfhostCallableCandidate/,
    "parser and prefix input modules must not depend on checker call reduction",
);

for (const relPath of CHECK_EXPR_SPLIT_FILES) {
    const file = readRepoFile(repoRoot, relPath);
    assert.doesNotMatch(file, /#import "\.\.\/expr" as \*|#import "neplg2\/core\/check\/expr" as \*/, `${relPath} must not import the expr facade`);
}

assert.ok(
    fs.existsSync(path.join(repoRoot, "tests/stdlib/neplg2_call_reduce.n.md")),
    "focused call reduction doctest must exist",
);

console.log("selfhost expression call reduction contract passed");
