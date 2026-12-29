//! 全宣言の登録後、利用側の最初の関数に至るまでの型検査結果を一世代だけ保持する。
//! 型番号、文字列番号、捕捉のある局所関数と構築子は相互に参照するため、一括して復元する。

use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;

use super::env::Env;
use super::function_boundaries::Plan as FunctionBoundaries;
use super::type_expr::{LabelEnv, StringTable};
use crate::ast::{Block, FnBody, FnDef, Module, Stmt};
use crate::compiler::{CompileStageNow, CompileStageTimings};
use crate::diagnostic::{Diagnostic, Severity};
use crate::hir::HirFunction;
use crate::source_map::SourceMap;
use crate::span::Span;
use crate::types::TypeCtx;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BodyPrefixStats {
    pub hits: usize,
    pub stores: usize,
    pub checked_functions: usize,
    pub reused_functions: usize,
    pub retained_functions: usize,
    pub retained_items: usize,
}

#[derive(Debug)]
struct Input {
    module: Module,
    root_text: String,
    declarations: Env,
    types: TypeCtx,
    boundaries: FunctionBoundaries,
}

#[derive(Debug)]
pub(crate) struct CheckedBodies {
    input: Box<Input>,
    types: TypeCtx,
    strings: StringTable,
    functions: Vec<HirFunction>,
    raw_memory_ops: Vec<Option<crate::effects::RawMemoryOp>>,
    constructors: BTreeMap<String, HirFunction>,
    diagnostics: Vec<Diagnostic>,
    checked: usize,
    pub(crate) reused: bool,
}

impl CheckedBodies {
    /// 検査済みの先頭部分を単相化の入力から受け取る。実体化は借用した定義から行う。
    pub(crate) fn retention_target(&mut self) -> (usize, &mut Vec<HirFunction>) {
        (self.raw_memory_ops.len(), &mut self.functions)
    }

    pub(crate) fn complete(&self) -> bool {
        self.functions.len() == self.raw_memory_ops.len()
    }

    pub(crate) fn count_retained(&self, stats: &mut BodyPrefixStats) {
        stats.retained_functions = self.functions.len() + self.constructors.len();
        stats.retained_items = self.input.module.root.items.len();
    }
}

/// 同一セッションの正常終了時にだけ次回の候補に移す。外部ファイルからは構築しない。
pub(crate) struct BodySession<'a> {
    pub slot: &'a mut Option<Box<CheckedBodies>>,
    pub stats: &'a mut BodyPrefixStats,
    pub timings: Option<(&'a mut CompileStageTimings, CompileStageNow)>,
}

/// ソースと AST の一致は宣言の登録前に確認する。型・宣言表の一致を確認するまで
/// 検査済みの関数本体を取り出さない。
pub(super) struct PreparedBodies<'a, 'm> {
    session: BodySession<'a>,
    previous: Option<Box<CheckedBodies>>,
    module: &'m Module,
    text: &'m str,
    edited_item: usize,
    preceding_functions: usize,
    name: Span,
    lookup_ms: f64,
}

pub(super) struct BodyPlan<'a> {
    session: BodySession<'a>,
    boundary: usize,
    capture: Option<Box<Input>>,
    diagnostic_start: usize,
    checked: usize,
}

fn boundary(module: &Module, sources: &SourceMap) -> Option<(usize, Span)> {
    let root = module.root.span.file_id;
    let mut has_dependency = false;
    for (index, item) in module.root.items.iter().enumerate() {
        let Stmt::FnDef(f) = item else { continue };
        if f.name.span.file_id != root {
            // 依存先の全文照合が及ぶのは、SourceMap に登録されたファイルだけである。
            let name = f.name.span;
            let source = sources.get(name.file_id)?;
            let body = match &f.body {
                FnBody::Parsed(block) => block.span,
                FnBody::Wasm(block) => block.span,
                FnBody::LlvmIr(block) => block.span,
            };
            if body.file_id != name.file_id || name.end > body.start
                || source.get(name.start as usize..name.end as usize)?.is_empty()
                || source.get(body.start as usize..body.end as usize)?.is_empty()
            {
                return None;
            }
            has_dependency = true;
            continue;
        }
        let FnBody::Parsed(body) = &f.body else { return None };
        // AST を直接渡す呼び出しでも、宣言に重なる範囲を編集可能な本体として扱わない。
        // 署名の推論時には明示的な型の位置が存在しない。
        let before_body = |span: Span| {
            span.file_id == root && span.start < span.end && span.end <= body.span.start
        };
        let signature = f.signature.span();
        return (has_dependency && body.span.file_id == root && body.span.start < body.span.end
            && before_body(f.name.span)
            && (signature == Span::dummy() || before_body(signature))
            && f.type_params.iter().all(|p| before_body(p.name.span))
            && f.params.iter().all(|p| before_body(p.span)))
            .then_some((index, body.span));
    }
    None
}

impl Input {
    /// マージ済みの構文木と SourceMap は独立の入力である。ルートの本体以外は両方を照合する。
    fn matches_source(
        &self,
        current: &Module,
        root_text: &str,
        index: usize,
        span: Span,
    ) -> bool {
        let Module { doc, indent_width, directives, root: Block { items, span: root_span } } = current;
        let previous = &self.module;
        let old = &previous.root.items;
        let start = span.start as usize;
        if self.root_text.get(..start) != root_text.get(..start)
            || doc != &previous.doc || *indent_width != previous.indent_width
            || directives != &previous.directives || root_span != &previous.root.span
            || items.len() != old.len()
        {
            return false;
        }
        let (Stmt::FnDef(f), Stmt::FnDef(g)) = (&items[index], &old[index]) else { return false };
        let FnDef { is_lambda, doc, vis, name, no_shadow, type_params, signature, params, body: _ } = f;
        let FnBody::Parsed(prior) = &g.body else { return false };
        // 末尾の関数では本文の長さが変わっても、先行する宣言と定義の位置は変化しない。
        // 本文より後の空白とコメントも、それぞれの終端からバイト単位で比較する。
        if prior.span.file_id != span.file_id || prior.span.start != span.start
            || prior.span.end != span.end && index + 1 != items.len()
            || self.root_text.get(prior.span.end as usize..) != root_text.get(span.end as usize..)
        {
            return false;
        }
        // field_accessor は本体から決まり、別名を含む宣言表にも反映される。
        *is_lambda == g.is_lambda && doc == &g.doc && *vis == g.vis
            && name == &g.name && *no_shadow == g.no_shadow
            && type_params == &g.type_params && signature == &g.signature && params == &g.params
            && items[..index] == old[..index] && items[index + 1..] == old[index + 1..]
    }
}

impl<'a> BodySession<'a> {
    fn start(&self) -> Option<f64> {
        self.timings.as_ref().map(|(_, now)| now())
    }

    fn finish(&mut self, stage: &'static str, start: Option<f64>) {
        if let (Some(start), Some((timings, now))) = (start, self.timings.as_mut()) {
            timings.record(stage, now() - start);
        }
    }

    pub(super) fn prepare<'m>(
        self,
        module: &'m Module,
        sources: Option<&'m SourceMap>,
    ) -> Option<PreparedBodies<'a, 'm>> {
        let previous = self.slot.take();
        let sources = sources?;
        let (index, span) = boundary(module, sources)?;
        let Stmt::FnDef(f) = &module.root.items[index] else { return None };
        let text = sources.get(span.file_id)?;
        text.get(span.start as usize..span.end as usize)?;
        let start = self.start();
        let previous = previous.filter(|prior| prior.input.matches_source(module, text, index, span));
        let lookup_ms = start.zip(self.start()).map_or(0.0, |(start, end)| end - start);
        Some(PreparedBodies {
            session: self, previous, module, text, edited_item: index, preceding_functions: 0,
            name: f.name.span, lookup_ms,
        })
    }
}

impl<'a> PreparedBodies<'a, '_> {
    /// 編集可能な関数の直前を、元の文の位置から有効な関数列の境界へ移す。
    /// 条件や同じ宣言の再取り込みで除外した関数は数えない。
    pub(super) fn include_function(&mut self, item: usize) {
        if item < self.edited_item {
            self.preceding_functions += 1;
        }
    }

    pub(super) fn boundary_inputs(&self) -> (Span, Option<&FunctionBoundaries>) {
        (self.name, self.previous.as_ref().map(|prior| &prior.input.boundaries))
    }

    pub(super) fn begin(
        self,
        boundaries: FunctionBoundaries,
        env: &Env,
        ctx: &mut TypeCtx,
        strings: &mut StringTable,
        functions: &mut Vec<HirFunction>,
        constructors: &mut BTreeMap<String, HirFunction>,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> Option<BodyPlan<'a>> {
        if !ctx.at_snapshot_boundary() || diagnostics.iter().any(|d| d.severity == Severity::Error) {
            return None;
        }
        let Self {
            mut session, previous, module, text, preceding_functions, name, lookup_ms, ..
        } = self;
        let start = session.start().map(|now| now - lookup_ms);
        let matched = previous.filter(|prior| {
            let input = &prior.input;
            input.boundaries.same_dependencies(&boundaries, name.file_id.0)
                && env == &input.declarations && ctx.same_codegen_types(&input.types)
        });
        session.finish("typecheck_body_lookup", start);
        let diagnostic_start = diagnostics.len();
        let start = session.start();
        let capture = if let Some(mut prior) = matched {
            *ctx = prior.types.clone();
            *strings = prior.strings.clone();
            *functions = core::mem::take(&mut prior.functions);
            // 全定義を使って再確認するメモリ操作は、確認前の候補から判定し直す。
            for (function, &operation) in functions.iter_mut().zip(&prior.raw_memory_ops) {
                function.raw_memory_op = operation;
            }
            *constructors = prior.constructors.clone();
            diagnostics.extend_from_slice(&prior.diagnostics);
            session.stats.reused_functions += prior.checked;
            prior.reused = true;
            *session.slot = Some(prior);
            session.finish("typecheck_body_restore", start);
            None
        } else {
            let input = Box::new(Input {
                module: module.clone(),
                root_text: String::from(text),
                declarations: env.clone(),
                types: ctx.clone(),
                boundaries,
            });
            session.finish("typecheck_body_capture", start);
            Some(input)
        };
        Some(BodyPlan {
            session, boundary: preceding_functions, capture, diagnostic_start, checked: 0,
        })
    }
}

impl BodyPlan<'_> {
    pub(super) fn boundary(&self) -> usize {
        self.boundary
    }

    /// 今回の宣言列で署名スコープを取り出した後、同じ列内番号で再利用を判定する。
    pub(super) fn reuse(&mut self, definition: usize) -> bool {
        if definition < self.boundary && self.capture.is_none() {
            return true;
        }
        self.checked += 1;
        self.session.stats.checked_functions += 1;
        false
    }

    pub(super) fn record(
        &mut self,
        env: &Env,
        ctx: &TypeCtx,
        labels: &LabelEnv,
        strings: &StringTable,
        functions: &[HirFunction],
        constructors: &BTreeMap<String, HirFunction>,
        diagnostics: &[Diagnostic],
    ) {
        let Some(input) = self.capture.take() else { return };
        let diagnostics = &diagnostics[self.diagnostic_start..];
        if self.checked == 0 || !ctx.at_snapshot_boundary() || labels.has_import_diagnostics()
            || diagnostics.iter().any(|d| d.severity == Severity::Error)
            || env != &input.declarations
        {
            return;
        }
        let start = self.session.start();
        *self.session.slot = Some(Box::new(CheckedBodies {
            input,
            types: ctx.clone(),
            strings: strings.clone(),
            functions: Vec::new(),
            raw_memory_ops: functions.iter().map(|f| f.raw_memory_op).collect(),
            constructors: constructors.clone(),
            diagnostics: diagnostics.to_vec(),
            checked: self.checked,
            reused: false,
        }));
        self.session.finish("typecheck_body_store", start);
    }
}
