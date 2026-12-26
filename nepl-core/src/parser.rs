//! Parser for NEPLG2 surface syntax (prefix + indentation blocks).
extern crate alloc;

use alloc::boxed::Box;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

use crate::ast::*;
use crate::diagnostic::Diagnostic;
use crate::diagnostic_codes::{DiagnosticCode, ParserDiagnosticCode};
use crate::lexer::{LexResult, Token, TokenKind};
use crate::qualified_name::member_tail;
use crate::span::{FileId, Span};

mod neplg21_type_expr;
mod type_expr;

use type_expr::parse_type_expr_str;

const MAX_PARSE_RECURSION_DEPTH: usize = 2048;
const MAX_NO_PROGRESS_STEPS: usize = 64;

fn parser_error(code: ParserDiagnosticCode, message: impl Into<String>, span: Span) -> Diagnostic {
    Diagnostic::error_with_code(DiagnosticCode::Parser(code), message, span)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum IfRole {
    Cond,
    Then,
    Else,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WhileRole {
    Cond,
    Do,
}

#[derive(Debug)]
pub struct ParseResult {
    pub module: Option<Module>,
    pub diagnostics: Vec<Diagnostic>,
}

pub fn parse_tokens(file_id: FileId, lex: LexResult) -> ParseResult {
    parse_tokens_with_type_arity_hints(file_id, lex, Vec::new())
}

/// Parse a token stream with type-constructor arity metadata supplied by the loader.
///
/// NEPLg2.1 writes generic type applications in prefix form, such as
/// `Result i32 str`. The parser still lowers that surface syntax to the
/// existing `TypeExpr::Apply`, so it must know how many type arguments belong
/// to a constructor before it can decide where the following value expression
/// starts. The loader supplies arities from already loaded imports, and this
/// function also scans the current token stream so later declarations in the
/// same module are available to earlier signatures.
pub fn parse_tokens_with_type_arity_hints(
    _file_id: FileId,
    lex: LexResult,
    mut external_type_arity_hints: Vec<(String, usize)>,
) -> ParseResult {
    for (name, arity) in collect_type_arity_hints_from_tokens(&lex.tokens) {
        push_type_arity_hint(&mut external_type_arity_hints, name, arity);
    }
    let mut parser = Parser {
        tokens: lex.tokens,
        pos: 0,
        diagnostics: lex.diagnostics,
        directives: Vec::new(),
        indent_width: lex.indent_width,
        depth: 0,
        single_line_block_depth: 0,
        type_arity_hints: external_type_arity_hints,
    };

    let module = parser.parse_module();
    ParseResult {
        module,
        diagnostics: parser.diagnostics,
    }
}

/// Collect parser-facing arity metadata from source text without parsing bodies.
///
/// Loader-side arity preloading sometimes needs metadata from a module that is
/// already on the import stack. In that case a full recursive parse would be a
/// cycle, but shallow declaration heads are still enough to decide NEPLg2.1
/// prefix type boundaries such as `%Vec Diag`.
pub fn type_arity_hints_from_source(file_id: FileId, src: &str) -> Vec<(String, usize)> {
    let lex = crate::lexer::lex(file_id, src);
    if lex
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.severity == crate::diagnostic::Severity::Error)
    {
        return Vec::new();
    }
    collect_type_arity_hints_from_tokens(&lex.tokens)
}

/// Collect parser-facing type arity metadata from an already lexed token stream.
///
/// Loader-side cache queries already need to lex source text to inspect import
/// directives.  Reusing that token stream keeps the arity scan as a pure
/// frontend query and avoids a second lexer pass before the normal parser path
/// performs full syntax validation and diagnostic reporting.
pub fn type_arity_hints_from_tokens(tokens: &[Token]) -> Vec<(String, usize)> {
    collect_type_arity_hints_from_tokens(tokens)
}

/// Collect public parser-facing arity metadata from a parsed module.
///
/// The loader uses this after parsing dependency modules so an importing module
/// can parse `%Foo i32 value` without a built-in table of stdlib type names.
/// Only type constructors participate here; value constructors and functions
/// remain ordinary name-resolution work for later frontend phases.
pub fn type_arity_hints_from_module(module: &Module) -> Vec<(String, usize)> {
    let mut hints = Vec::new();
    for item in &module.root.items {
        match item {
            Stmt::StructDef(def) => {
                push_type_arity_hint(&mut hints, def.name.name.clone(), def.type_params.len());
            }
            Stmt::EnumDef(def) => {
                push_type_arity_hint(&mut hints, def.name.name.clone(), def.type_params.len());
            }
            Stmt::Trait(def) => {
                push_type_arity_hint(&mut hints, def.name.name.clone(), def.type_params.len());
            }
            _ => {}
        }
    }
    hints
}

/// Parse the payload of a `#import` directive into the same semantic parts used
/// by the full parser.
///
/// The lexer stores directive payloads as text so that the parser can own the
/// syntax. Loader-level source surfaces need the same interpretation for import
/// graph edges, but they must not create parser diagnostics or allocate
/// `FileId`-dependent state. This helper keeps the parser and loader from
/// drifting on visibility, path, alias, merge, and selective import clauses.
pub fn parse_import_directive_parts(text: &str) -> (String, ImportClause, Visibility, bool) {
    let rest = text.trim();
    let (vis, mut rest) = match rest.strip_prefix("pub") {
        Some(r) => (Visibility::Pub, r.trim()),
        None => (Visibility::Private, rest),
    };
    let mut path = String::new();
    if rest.starts_with('"') {
        if let Some(end) = rest[1..].find('"') {
            path = rest[1..1 + end].to_string();
            rest = &rest[1 + end + 1..];
        }
    } else {
        let mut parts = rest.splitn(2, char::is_whitespace);
        path = parts.next().unwrap_or("").to_string();
        rest = parts.next().unwrap_or("");
    }
    let trimmed_rest = rest.trim();
    let (rest_without_test_dependency, test_dependency) =
        match trimmed_rest.strip_suffix("with tests") {
            Some(prefix) if prefix.chars().next_back().is_none_or(char::is_whitespace) => {
                (prefix.trim_end(), true)
            }
            _ => (rest, false),
        };
    rest = rest_without_test_dependency;
    rest = rest.trim();
    let clause = if rest.is_empty() {
        ImportClause::DefaultAlias
    } else if let Some(r) = rest.strip_prefix("as") {
        let c = r.trim();
        if c.starts_with('*') {
            ImportClause::Open
        } else if c.starts_with("@merge") {
            ImportClause::Merge
        } else if c.starts_with('{') {
            let mut items = Vec::new();
            if let Some(end) = c.find('}') {
                let inner = &c[1..end];
                for part in inner.split(',') {
                    let p = part.trim();
                    if p.is_empty() {
                        continue;
                    }
                    let glob = p.ends_with("::*");
                    if glob {
                        let name = p.trim_end_matches("::*").to_string();
                        items.push(ImportItem {
                            name,
                            alias: None,
                            glob: true,
                        });
                        continue;
                    }
                    let mut segs = p.split_whitespace();
                    let first = segs.next().unwrap_or("").to_string();
                    let mut alias = None;
                    if let Some("as") = segs.next() {
                        alias = segs.next().map(|s| s.to_string());
                    }
                    items.push(ImportItem {
                        name: first,
                        alias,
                        glob: false,
                    });
                }
                ImportClause::Selective(items)
            } else {
                ImportClause::DefaultAlias
            }
        } else {
            let alias = c.split_whitespace().next().unwrap_or("").to_string();
            ImportClause::Alias(alias)
        }
    } else {
        ImportClause::DefaultAlias
    };
    (path, clause, vis, test_dependency)
}

/// Scan declaration heads before full parsing to support forward references.
///
/// This pass deliberately reads only the shallow declaration shape:
/// `struct/enum/trait Name<.T,...>`. It does not validate fields, variants, or
/// method bodies, because diagnostics for those constructs belong to the normal
/// parser path. The result is just enough kind information for prefix type
/// expression boundaries in the same file.
fn collect_type_arity_hints_from_tokens(tokens: &[Token]) -> Vec<(String, usize)> {
    let mut hints = Vec::new();
    let mut index = 0;
    while index < tokens.len() {
        let is_type_definition_head = matches!(
            tokens[index].kind,
            TokenKind::KwStruct | TokenKind::KwEnum | TokenKind::KwTrait
        );
        if !is_type_definition_head {
            index += 1;
            continue;
        }
        let Some(Token {
            kind: TokenKind::Ident(name),
            ..
        }) = tokens.get(index + 1)
        else {
            index += 1;
            continue;
        };
        let arity = if matches!(
            tokens.get(index + 2).map(|token| &token.kind),
            Some(TokenKind::LAngle)
        ) {
            count_type_params_from_angle_tokens(tokens, index + 2)
        } else {
            0
        };
        push_type_arity_hint(&mut hints, name.clone(), arity);
        index += 1;
    }
    hints
}

/// Count top-level declaration type parameters in a legacy `<.T, .U>` list.
///
/// Generic parameter declarations still use the declaration grammar. This
/// counter therefore accepts `.T`-style entries only as arity evidence and does
/// not treat arbitrary type expressions as constructor arguments.
fn count_type_params_from_angle_tokens(tokens: &[Token], start: usize) -> usize {
    let mut depth = 0usize;
    let mut count = 0usize;
    let mut param_start = false;
    let mut index = start;
    while let Some(token) = tokens.get(index) {
        match &token.kind {
            TokenKind::LAngle => {
                depth += 1;
                if depth == 1 {
                    param_start = true;
                }
            }
            TokenKind::RAngle => {
                if depth == 0 {
                    break;
                }
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
            TokenKind::Comma if depth == 1 => {
                param_start = true;
            }
            TokenKind::Dot if depth == 1 && param_start => {
                if matches!(
                    tokens.get(index + 1).map(|next| &next.kind),
                    Some(TokenKind::Ident(_))
                ) {
                    count += 1;
                    param_start = false;
                    index += 1;
                }
            }
            TokenKind::Ident(_) if depth == 1 && param_start => {
                param_start = false;
            }
            _ => {}
        }
        index += 1;
    }
    count
}

/// Insert or refresh the latest arity known for a type constructor name.
///
/// Later declarations override earlier hints with the same name, matching the
/// parser's existing local metadata behavior while keeping the representation
/// simple for loader-provided dependency hints.
fn push_type_arity_hint(hints: &mut Vec<(String, usize)>, name: String, arity: usize) {
    if let Some((_, existing_arity)) = hints.iter_mut().rev().find(|(known, _)| known == &name) {
        *existing_arity = arity;
    } else {
        hints.push((name, arity));
    }
}

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
    diagnostics: Vec<Diagnostic>,
    directives: Vec<Directive>,
    indent_width: usize,
    depth: usize,
    single_line_block_depth: usize,
    type_arity_hints: Vec<(String, usize)>,
}

impl Parser {
    fn error_with_code(
        &self,
        code: DiagnosticCode,
        message: impl Into<String>,
        span: Span,
    ) -> Diagnostic {
        Diagnostic::error_with_code(code, message, span)
    }

    fn push_error_with_code(
        &mut self,
        code: DiagnosticCode,
        message: impl Into<String>,
        span: Span,
    ) {
        self.diagnostics
            .push(self.error_with_code(code, message, span));
    }

    fn parse_addr_of_symbol(&mut self) -> PrefixItem {
        let start = self.next().unwrap().span;
        let mutable = self.consume_if(&TokenKind::KwMut);
        let span = self.previous_span().and_then(|end| start.join(end)).unwrap_or(start);
        PrefixItem::Symbol(Symbol::AddrOf { span, mutable })
    }

    fn parse_layout_marker_symbol(&mut self, name: &str) -> PrefixItem {
        let span = self.next().unwrap().span;
        PrefixItem::Symbol(Symbol::Ident(
            Ident {
                name: name.to_string(),
                span,
            },
            Vec::new(),
            false,
        ))
    }

    /// 再帰的な文解析の深さを制限して、暴走を必ず停止させる。
    fn enter_parse_context(&mut self, kind: &str, span: Span) -> bool {
        if self.depth >= MAX_PARSE_RECURSION_DEPTH {
            self.push_error_with_code(
                DiagnosticCode::Parser(ParserDiagnosticCode::TokenUnexpected),
                alloc::format!(
                    "parser recursion limit exceeded while parsing {} (limit={})",
                    kind,
                    MAX_PARSE_RECURSION_DEPTH
                ),
                span,
            );
            return false;
        }
        self.depth += 1;
        true
    }

    fn leave_parse_context(&mut self) {
        if self.depth > 0 {
            self.depth -= 1;
        }
    }

    fn try_extract_lambda_params(item: &PrefixItem) -> Option<(Vec<Ident>, Span)> {
        fn expr_to_ident(expr: &PrefixExpr) -> Option<Ident> {
            if expr.items.len() != 1 {
                return None;
            }
            match &expr.items[0] {
                PrefixItem::Symbol(Symbol::Ident(id, targs, _)) if targs.is_empty() => {
                    Some(id.clone())
                }
                _ => None,
            }
        }

        match item {
            PrefixItem::Group(expr, span) => {
                let id = expr_to_ident(expr)?;
                Some((vec![id], *span))
            }
            PrefixItem::Tuple(exprs, span) => {
                let mut params = Vec::new();
                for e in exprs {
                    params.push(expr_to_ident(e)?);
                }
                if params.is_empty() {
                    return None;
                }
                Some((params, *span))
            }
            _ => None,
        }
    }

    fn build_lambda_block(&self, params: Vec<Ident>, params_span: Span, body: Block) -> PrefixItem {
        let lambda_name = alloc::format!(
            "__lambda_{}_{}_{}",
            params_span.file_id.0,
            params_span.start,
            params_span.end
        );
        let name_ident = Ident {
            name: lambda_name.clone(),
            span: params_span,
        };
        let lambda_span = params_span.join(body.span).unwrap_or(params_span);
        let fn_def = FnDef {
            is_lambda: true,
            doc: None,
            vis: Visibility::Private,
            name: name_ident.clone(),
            no_shadow: false,
            type_params: Vec::new(),
            signature: Self::infer_signature_from_params(params.len()),
            params,
            body: FnBody::Parsed(body),
        };
        let value_expr = PrefixExpr {
            items: vec![PrefixItem::Symbol(Symbol::Ident(
                name_ident,
                Vec::new(),
                false,
            ))],
            trailing_semis: 0,
            trailing_semi_span: None,
            span: params_span,
        };
        let block = Block {
            items: vec![Stmt::FnDef(fn_def), Stmt::Expr(value_expr)],
            span: lambda_span,
        };
        PrefixItem::Block(block, lambda_span)
    }

    fn peek_kind_at(&self, offset: usize) -> Option<&TokenKind> {
        self.tokens.get(self.pos + offset).map(|t| &t.kind)
    }
    fn parse_visibility(&mut self) -> Visibility {
        if self.consume_if(&TokenKind::KwPub) {
            Visibility::Pub
        } else {
            Visibility::Private
        }
    }

    fn expect_with_span(&mut self, kind: &TokenKind) -> Option<Span> {
        if self.consume_if(kind) {
            if let Some(tok) = self.tokens.get(self.pos.saturating_sub(1)) {
                Some(tok.span)
            } else {
                Some(Span::dummy())
            }
        } else {
            let (span, found) = if let Some(tok) = self.peek() {
                (tok.span, alloc::format!("{:?}", tok.kind))
            } else {
                (Span::dummy(), "EOF".to_string())
            };
            self.push_error_with_code(
                DiagnosticCode::Parser(
                    crate::diagnostic_codes::ParserDiagnosticCode::TokenExpected,
                ),
                alloc::format!("expected {:?}, found {}", kind, found),
                span,
            );
            None
        }
    }
    fn parse_module(&mut self) -> Option<Module> {
        let mut doc = None;
        let root = self.parse_block_until_internal(TokenEnd::Eof, Some(&mut doc))?;
        Some(Module {
            doc,
            indent_width: self.indent_width,
            directives: self.directives.clone(),
            root,
        })
    }

    fn parse_leading_module_doc(&mut self) -> Option<String> {
        let saved_pos = self.pos;
        let mut buf = String::new();

        while let Some(TokenKind::DocComment(text)) = self.peek_kind() {
            if !buf.is_empty() {
                buf.push('\n');
            }
            buf.push_str(&text);
            self.next();
            while self.consume_if(&TokenKind::Newline) {}
        }

        if buf.is_empty() {
            self.pos = saved_pos;
            return None;
        }

        let is_module_doc = matches!(
            self.peek_kind(),
            Some(TokenKind::DirEntry(_))
                | Some(TokenKind::DirImport(_))
                | Some(TokenKind::DirTarget(_))
                | Some(TokenKind::DirUse(_))
                | Some(TokenKind::DirIfTarget(_))
                | Some(TokenKind::DirIfProfile(_))
                | Some(TokenKind::DirTest)
                | Some(TokenKind::DirCapability(_))
                | Some(TokenKind::DirIndentWidth(_))
                | Some(TokenKind::DirExtern { .. })
                | Some(TokenKind::DirWasm)
                | Some(TokenKind::DirLlvmIr)
                | Some(TokenKind::DirInclude(_))
                | Some(TokenKind::DirPrelude(_))
                | Some(TokenKind::DirNoPrelude)
                | Some(TokenKind::Eof)
        );

        if is_module_doc {
            Some(buf)
        } else {
            self.pos = saved_pos;
            None
        }
    }

    fn parse_block_until(&mut self, end: TokenEnd) -> Option<Block> {
        self.parse_block_until_internal(end, None)
    }

    fn parse_block_until_internal(
        &mut self,
        end: TokenEnd,
        mut module_doc: Option<&mut Option<String>>,
    ) -> Option<Block> {
        let mut items = Vec::new();
        let start_span = self.peek_span().unwrap_or_else(Span::dummy);
        // O(1) flag: tracks if the previous statement contains an 'if' expression
        let mut prev_has_if = false;
        let mut last_pos = usize::MAX;
        let mut no_progress_steps: usize = 0;

        while !self.is_end(&end) {
            if self.pos == last_pos {
                no_progress_steps += 1;
                if no_progress_steps >= MAX_NO_PROGRESS_STEPS {
                    let sp = self.peek_span().unwrap_or(start_span);
                    self.push_error_with_code(
                        DiagnosticCode::Parser(ParserDiagnosticCode::TokenUnexpected),
                        "parser made no progress while parsing block; recovering",
                        sp,
                    );
                    if self.is_eof() {
                        break;
                    }
                    self.next();
                    no_progress_steps = 0;
                    last_pos = self.pos;
                    continue;
                }
            } else {
                last_pos = self.pos;
                no_progress_steps = 0;
            }

            if self.consume_if(&TokenKind::Newline) {
                continue;
            }
            if matches!(self.peek_kind(), Some(TokenKind::Dedent))
                && matches!(end, TokenEnd::Dedent)
            {
                break;
            }

            // 先頭の #indent は字下げの指定であり、モジュール文書を隔てない。
            // 宣言の直前にある文書は parse_stmt が宣言に付与する。
            if module_doc.is_some()
                && !matches!(self.peek_kind_at(0), Some(TokenKind::DirIndentWidth(_)))
            {
                if let Some(doc) = module_doc.take() {
                    *doc = self.parse_leading_module_doc();
                    if self.is_end(&end) {
                        break;
                    }
                }
            }

            let mut stmt = match self.parse_stmt() {
                Some(s) => s,
                None => {
                    // Error recovery: skip tokens until a statement boundary and continue parsing
                    // the rest of the block so multiple diagnostics can be reported.
                    prev_has_if = false;
                    loop {
                        if self.is_eof() {
                            break;
                        }
                        match self.peek_kind() {
                            Some(TokenKind::Newline) | Some(TokenKind::Semicolon) => {
                                self.next();
                                break;
                            }
                            Some(TokenKind::Dedent) if matches!(end, TokenEnd::Dedent) => break,
                            _ => {
                                self.next();
                            }
                        }
                    }
                    continue;
                }
            };

            // Glued Else Logic: merge 'else:' marker statements into preceding 'if:' expressions.
            // O(1) check using prev_has_if flag and peek_role_from_expr
            let mut merged = false;
            if prev_has_if {
                // Check if current statement starts with 'else' marker - O(1)
                let is_else = if let Stmt::Expr(curr_e) | Stmt::ExprSemi(curr_e, _) = &stmt {
                    Self::peek_role_from_expr(curr_e) == Some(IfRole::Else)
                } else {
                    false
                };

                if is_else {
                    if let Some(prev) = items.last_mut() {
                        if let Stmt::Expr(pe) | Stmt::ExprSemi(pe, _) = prev {
                            self.collapse_if_then_tail_for_glued_else(pe);
                            // Extract and modify the current expression
                            if let Stmt::Expr(ref mut curr_e) | Stmt::ExprSemi(ref mut curr_e, _) =
                                &mut stmt
                            {
                                // Remove the 'else' marker and get remaining items
                                Self::take_role_from_expr(curr_e);
                                let curr_items = core::mem::take(&mut curr_e.items);
                                pe.items.extend(curr_items);
                                pe.span = pe.span.join(curr_e.span).unwrap_or(pe.span);
                                merged = true;
                                // After merging, the combined statement still has 'if'
                                // prev_has_if remains true
                            }
                        }
                    }
                }
            }

            if merged {
                continue;
            }

            // Update prev_has_if flag - O(1) check for if symbol
            prev_has_if = match &stmt {
                Stmt::Expr(e) | Stmt::ExprSemi(e, _) => {
                    // Check if expression contains Symbol::If (typically near the end before Block)
                    e.items
                        .iter()
                        .any(|it| matches!(it, PrefixItem::Symbol(Symbol::If(_))))
                }
                _ => false,
            };

            if let Stmt::Directive(dir) = &stmt {
                self.directives.push(dir.clone());
            }
            items.push(stmt);
        }

        let end_span = if let Some(last) = items.last() {
            self.stmt_span(last)
        } else {
            start_span
        };

        Some(Block {
            items,
            span: start_span.join(end_span).unwrap_or(start_span),
        })
    }

    fn collapse_if_then_tail_for_glued_else(&self, expr: &mut PrefixExpr) {
        let if_pos = expr
            .items
            .iter()
            .position(|it| matches!(it, PrefixItem::Symbol(Symbol::If(_))));
        let Some(if_pos) = if_pos else {
            return;
        };
        if matches!(expr.items.last(), Some(PrefixItem::Block(_, _))) {
            return;
        }
        let then_start = if_pos + 2;
        if expr.items.len() <= then_start + 1 {
            return;
        }

        let trailing_items = expr.items.split_off(then_start);
        let mut block_items = Vec::new();
        for item in trailing_items {
            let span = self.item_span(&item);
            block_items.push(Stmt::Expr(PrefixExpr {
                items: vec![item],
                trailing_semis: 0,
                trailing_semi_span: None,
                span,
            }));
        }
        if block_items.is_empty() {
            return;
        }
        let block_span =
            if let (Some(first), Some(last)) = (block_items.first(), block_items.last()) {
                self.stmt_span(first)
                    .join(self.stmt_span(last))
                    .unwrap_or_else(|| self.stmt_span(first))
            } else {
                expr.span
            };
        expr.items.push(PrefixItem::Block(
            Block {
                items: block_items,
                span: block_span,
            },
            block_span,
        ));
        expr.span = expr.span.join(block_span).unwrap_or(expr.span);
    }

    fn parse_import_directive(&mut self, text: &str, span: Span) -> Directive {
        let (path, clause, vis, test_dependency) = parse_import_directive_parts(text);
        Directive::Import {
            path,
            clause,
            vis,
            test_dependency,
            span,
        }
    }

    fn parse_declaration_doc(&mut self) -> Option<String> {
        let mut doc = None;
        while let Some(TokenKind::DocComment(line)) = self.peek_kind_at(0) {
            let buf = doc.get_or_insert_with(String::new);
            if !buf.is_empty() {
                buf.push('\n');
            }
            buf.push_str(line);
            self.next();
            self.consume_if(&TokenKind::Newline);
        }
        doc
    }

    fn parse_stmt(&mut self) -> Option<Stmt> {
        let ctx_span = self.peek_span().unwrap_or_else(Span::dummy);
        if !self.enter_parse_context("statement", ctx_span) {
            return None;
        }

        let doc = self.parse_declaration_doc();

        let out = (|| match self.peek_kind()? {
            TokenKind::DirEntry(_) => {
                let (name, span) = match self.next() {
                    Some(tok) => {
                        if let TokenKind::DirEntry(n) = tok.kind.clone() {
                            (n, tok.span)
                        } else {
                            unreachable!()
                        }
                    }
                    None => return None,
                };
                Some(Stmt::Directive(Directive::Entry {
                    name: Ident { name, span },
                }))
            }
            TokenKind::DirImport(_) => {
                let (text, span) = match self.next() {
                    Some(tok) => {
                        if let TokenKind::DirImport(p) = tok.kind.clone() {
                            (p, tok.span)
                        } else {
                            unreachable!()
                        }
                    }
                    None => return None,
                };
                Some(Stmt::Directive(self.parse_import_directive(&text, span)))
            }
            TokenKind::DirTarget(_) => {
                let (target, span) = match self.next() {
                    Some(tok) => {
                        if let TokenKind::DirTarget(t) = tok.kind.clone() {
                            (t, tok.span)
                        } else {
                            unreachable!()
                        }
                    }
                    None => return None,
                };
                Some(Stmt::Directive(Directive::Target { target, span }))
            }
            TokenKind::DirUse(_) => {
                let (path, span) = match self.next() {
                    Some(tok) => {
                        if let TokenKind::DirUse(p) = tok.kind.clone() {
                            (p, tok.span)
                        } else {
                            unreachable!()
                        }
                    }
                    None => return None,
                };
                Some(Stmt::Directive(Directive::Use { path, span }))
            }
            TokenKind::DirIfTarget(_) => {
                let (target, span) = match self.next() {
                    Some(tok) => {
                        if let TokenKind::DirIfTarget(t) = tok.kind.clone() {
                            (t, tok.span)
                        } else {
                            unreachable!()
                        }
                    }
                    None => return None,
                };
                Some(Stmt::Directive(Directive::IfTarget { target, span }))
            }
            TokenKind::DirIfProfile(_) => {
                let (profile, span) = match self.next() {
                    Some(tok) => {
                        if let TokenKind::DirIfProfile(p) = tok.kind.clone() {
                            (p, tok.span)
                        } else {
                            unreachable!()
                        }
                    }
                    None => return None,
                };
                Some(Stmt::Directive(Directive::IfProfile { profile, span }))
            }
            TokenKind::DirTest => {
                let span = self.next().map(|tok| tok.span).unwrap_or_else(Span::dummy);
                Some(Stmt::Directive(Directive::Test { span }))
            }
            TokenKind::DirCapability(_) => {
                let span = self.next().map(|t| t.span).unwrap_or_else(Span::dummy);
                self.push_error_with_code(
                    DiagnosticCode::Parser(
                        crate::diagnostic_codes::ParserDiagnosticCode::TokenUnexpected,
                    ),
                    "#capability is only allowed inside trait blocks",
                    span,
                );
                None
            }
            TokenKind::DirIndentWidth(width) => {
                let span = self.next().unwrap().span;
                Some(Stmt::Directive(Directive::IndentWidth {
                    width: width,
                    span,
                }))
            }
            TokenKind::DirExtern {
                vis,
                module,
                name,
                func,
                signature,
            } => {
                let span = self.next().unwrap().span;
                let signature_span = Span::new(
                    span.file_id,
                    span.end.saturating_sub(signature.len() as u32).max(span.start),
                    span.end,
                );
                let sig = parse_type_expr_str(&signature, signature_span, &mut self.diagnostics)?;
                Some(Stmt::Directive(Directive::Extern {
                    vis,
                    module: module.to_string(),
                    name: name.to_string(),
                    func: Ident {
                        name: func.to_string(),
                        span,
                    },
                    signature: sig,
                    span,
                }))
            }
            TokenKind::DirWasm => {
                let span = self.next().unwrap().span;
                let wasm = self.parse_wasm_block(span)?;
                Some(Stmt::Wasm(wasm))
            }
            TokenKind::DirLlvmIr => {
                let span = self.next().unwrap().span;
                let llvm_ir = self.parse_llvmir_block(span)?;
                Some(Stmt::LlvmIr(llvm_ir))
            }
            TokenKind::DirInclude(path) => {
                let span = self.next().unwrap().span;
                Some(Stmt::Directive(Directive::Include {
                    path: path.to_string(),
                    span,
                }))
            }
            TokenKind::DirPrelude(p) => {
                let span = self.next().unwrap().span;
                Some(Stmt::Directive(Directive::Prelude {
                    path: p.to_string(),
                    span,
                }))
            }
            TokenKind::DirNoPrelude => {
                let span = self.next().unwrap().span;
                Some(Stmt::Directive(Directive::NoPrelude { span }))
            }
            TokenKind::KwPub => match self.peek_kind_at(1) {
                Some(TokenKind::KwStruct) => self.parse_struct(),
                Some(TokenKind::KwEnum) => self.parse_enum(false),
                Some(TokenKind::Ident(name))
                    if name == "linear" && matches!(self.peek_kind_at(2), Some(TokenKind::KwEnum)) =>
                {
                    self.parse_enum(true)
                }
                Some(TokenKind::KwFn) => self.parse_fn(),
                Some(TokenKind::KwTrait) => self.parse_trait(),
                Some(TokenKind::KwImpl) => {
                    let span = self.peek_span().unwrap_or_else(Span::dummy);
                    self.push_error_with_code(
                        DiagnosticCode::Parser(ParserDiagnosticCode::ImplVisibilityInvalid),
                        "impl declarations cannot be public",
                        span,
                    );
                    self.next();
                    None
                }
                _ => {
                    let span = self.peek_span().unwrap_or_else(Span::dummy);
                    self.push_error_with_code(
                        DiagnosticCode::Parser(
                            crate::diagnostic_codes::ParserDiagnosticCode::TokenUnexpected,
                        ),
                        "unexpected token after pub",
                        span,
                    );
                    self.next();
                    None
                }
            },
            TokenKind::KwStruct => self.parse_struct(),
            TokenKind::KwEnum => self.parse_enum(false),
            TokenKind::Ident(name)
                if name == "linear" && matches!(self.peek_kind_at(1), Some(TokenKind::KwEnum)) =>
            {
                self.parse_enum(true)
            }
            TokenKind::KwFn => self.parse_fn(),
            TokenKind::KwTrait => self.parse_trait(),
            TokenKind::KwImpl => self.parse_impl(),
            TokenKind::KwLet => {
                if let Some(def) = self.parse_let_fn_def() {
                    Some(def)
                } else {
                    self.parse_expr_stmt()
                }
            }
            _ => self.parse_expr_stmt(),
        })();

        let mut out = out;
        if let Some(doc_str) = doc {
            if let Some(stmt) = &mut out {
                match stmt {
                    Stmt::FnDef(d) => d.doc = Some(doc_str),
                    Stmt::FnAlias(d) => d.doc = Some(doc_str),
                    Stmt::StructDef(d) => d.doc = Some(doc_str),
                    Stmt::EnumDef(d) => d.doc = Some(doc_str),
                    Stmt::Trait(d) => d.doc = Some(doc_str),
                    Stmt::Impl(d) => d.doc = Some(doc_str),
                    _ => {}
                }
            }
        }

        self.leave_parse_context();
        out
    }

    fn parse_expr_stmt(&mut self) -> Option<Stmt> {
        let expr = self.parse_prefix_expr()?;
        let semi_span = if expr.trailing_semis > 0 {
            expr.trailing_semi_span
        } else {
            None
        };
        if expr.trailing_semis > 0 {
            Some(Stmt::ExprSemi(expr, semi_span))
        } else {
            Some(Stmt::Expr(expr))
        }
    }

    fn infer_signature_from_params(param_count: usize) -> TypeExpr {
        let mut params = Vec::new();
        for _ in 0..param_count {
            params.push(TypeExpr::Label(None));
        }
        TypeExpr::Function {
            params,
            result: Box::new(TypeExpr::Label(None)),
            effect: Effect::Pure,
        }
    }

    fn parse_lambda_param_list(&mut self) -> Option<(Vec<Ident>, Span)> {
        let start = self.expect_with_span(&TokenKind::Backslash)?;
        if self.consume_if(&TokenKind::VoidMarker) {
            let end = self.previous_span().unwrap_or(start);
            return Some((Vec::new(), start.join(end).unwrap_or(start)));
        }

        let mut params = Vec::new();
        let mut end = start;
        loop {
            let (pname, pspan) = self.expect_binding_ident()?;
            end = end.join(pspan).unwrap_or(pspan);
            params.push(Ident {
                name: pname,
                span: pspan,
            });
            if !self.consume_if(&TokenKind::Backslash) {
                break;
            }
        }

        Some((params, start.join(end).unwrap_or(start)))
    }

    fn parse_function_params(&mut self) -> Option<Vec<Ident>> {
        if self.check(&TokenKind::Backslash) {
            let (params, _) = self.parse_lambda_param_list()?;
            Some(params)
        } else {
            self.parse_param_list()
        }
    }

    fn parse_signature_annotation(&mut self) -> Option<Option<TypeExpr>> {
        if self.consume_if(&TokenKind::LAngle) {
            let sig = self.parse_type_expr()?;
            self.expect(&TokenKind::RAngle)?;
            Some(Some(sig))
        } else if self.consume_if(&TokenKind::Percent) {
            Some(Some(self.parse_neplg21_type_expr()?))
        } else {
            Some(None)
        }
    }

    fn parse_decl_type_annotation(&mut self) -> Option<TypeExpr> {
        if self.consume_if(&TokenKind::Percent) {
            self.parse_neplg21_type_expr()
        } else {
            self.expect(&TokenKind::LAngle)?;
            let ty = self.parse_type_expr()?;
            self.expect(&TokenKind::RAngle)?;
            Some(ty)
        }
    }

    fn fn_body_from_block(body: Block) -> FnBody {
        match body.items.first() {
            Some(Stmt::Wasm(wb)) if body.items.len() == 1 => FnBody::Wasm(wb.clone()),
            Some(Stmt::LlvmIr(lb)) if body.items.len() == 1 => FnBody::LlvmIr(lb.clone()),
            _ => FnBody::Parsed(body),
        }
    }

    fn parse_param_list(&mut self) -> Option<Vec<Ident>> {
        self.expect(&TokenKind::LParen)?;
        let mut params = Vec::new();
        if !self.check(&TokenKind::RParen) {
            loop {
                let (pname, pspan) = self.expect_binding_ident()?;
                params.push(Ident {
                    name: pname,
                    span: pspan,
                });
                if self.consume_if(&TokenKind::Comma) {
                    continue;
                }
                break;
            }
        }
        self.expect(&TokenKind::RParen)?;
        Some(params)
    }

    fn parse_let_fn_def(&mut self) -> Option<Stmt> {
        let saved_pos = self.pos;
        let saved_diags_len = self.diagnostics.len();

        if !self.check(&TokenKind::KwLet) {
            return None;
        }
        let let_span = self.next().unwrap().span;
        let (is_mut, no_shadow) = self.parse_let_modifiers(let_span);
        if is_mut {
            self.pos = saved_pos;
            self.diagnostics.truncate(saved_diags_len);
            return None;
        }
        let (name, nspan) = match self.expect_ident() {
            Some(v) => v,
            None => {
                self.pos = saved_pos;
                self.diagnostics.truncate(saved_diags_len);
                return None;
            }
        };

        let signature = match self.parse_signature_annotation() {
            Some(sig) => sig,
            None => {
                self.pos = saved_pos;
                self.diagnostics.truncate(saved_diags_len);
                return None;
            }
        };

        if !self.check(&TokenKind::LParen) && !self.check(&TokenKind::Backslash) {
            self.pos = saved_pos;
            self.diagnostics.truncate(saved_diags_len);
            return None;
        }
        let params = match self.parse_function_params() {
            Some(p) => p,
            None => {
                self.pos = saved_pos;
                self.diagnostics.truncate(saved_diags_len);
                return None;
            }
        };
        if !self.consume_if(&TokenKind::Colon) {
            self.pos = saved_pos;
            self.diagnostics.truncate(saved_diags_len);
            return None;
        }
        let body = match self.parse_block_after_colon() {
            Some(b) => b,
            None => {
                self.pos = saved_pos;
                self.diagnostics.truncate(saved_diags_len);
                return None;
            }
        };

        let fn_body = Self::fn_body_from_block(body);

        Some(Stmt::FnDef(FnDef {
            is_lambda: false,
            doc: None,
            vis: Visibility::Private,
            name: Ident { name, span: nspan },
            no_shadow,
            type_params: Vec::new(),
            signature: signature.unwrap_or_else(|| Self::infer_signature_from_params(params.len())),
            params,
            body: fn_body,
        }))
    }

    fn parse_struct(&mut self) -> Option<Stmt> {
        let vis = self.parse_visibility();
        let _ = self.expect_with_span(&TokenKind::KwStruct)?;
        let (name, nspan) = self.expect_ident()?;
        let type_params = self.parse_generic_params();
        self.register_type_arity_hint(&name, type_params.len());
        self.expect(&TokenKind::Colon)?;
        let mut fields = Vec::new();
        if self.consume_if(&TokenKind::Newline) {
            self.expect(&TokenKind::Indent)?;
            while !self.check(&TokenKind::Dedent) && !self.is_eof() {
                if self.consume_if(&TokenKind::Newline) {
                    continue;
                }
                let (fname, fspan) = self.expect_ident()?;
                let fty = self.parse_decl_type_annotation()?;
                fields.push((
                    Ident {
                        name: fname,
                        span: fspan,
                    },
                    fty,
                ));
                self.consume_if(&TokenKind::Newline);
            }
            self.expect(&TokenKind::Dedent)?;
        } else {
            while !self.is_end(&TokenEnd::Line) {
                let (fname, fspan) = self.expect_ident()?;
                let fty = self.parse_decl_type_annotation()?;
                fields.push((
                    Ident {
                        name: fname,
                        span: fspan,
                    },
                    fty,
                ));
                if !self.consume_if(&TokenKind::Semicolon) {
                    break;
                }
            }
        }
        Some(Stmt::StructDef(StructDef {
            doc: None,
            vis,
            name: Ident { name, span: nspan },
            type_params,
            fields,
        }))
    }

    fn parse_enum(&mut self, is_linear: bool) -> Option<Stmt> {
        let vis = self.parse_visibility();
        if is_linear {
            self.next();
        }
        let _ = self.expect_with_span(&TokenKind::KwEnum)?;
        let (name, nspan) = self.expect_ident()?;
        let type_params = self.parse_generic_params();
        self.register_type_arity_hint(&name, type_params.len());
        self.expect(&TokenKind::Colon)?;
        let mut variants = Vec::new();
        if self.consume_if(&TokenKind::Newline) {
            self.expect(&TokenKind::Indent)?;
            while !self.check(&TokenKind::Dedent) && !self.is_eof() {
                if self.consume_if(&TokenKind::Newline) {
                    continue;
                }
                let (vname, vspan) = self.expect_ident()?;
                let payload = if self.check(&TokenKind::Percent) || self.check(&TokenKind::LAngle) {
                    Some(self.parse_decl_type_annotation()?)
                } else {
                    None
                };
                variants.push(EnumVariant {
                    name: Ident {
                        name: vname,
                        span: vspan,
                    },
                    payload,
                });
                self.consume_if(&TokenKind::Newline);
            }
            self.expect(&TokenKind::Dedent)?;
        } else {
            while !self.is_end(&TokenEnd::Line) {
                let (vname, vspan) = self.expect_ident()?;
                let payload = if self.check(&TokenKind::Percent) || self.check(&TokenKind::LAngle) {
                    Some(self.parse_decl_type_annotation()?)
                } else {
                    None
                };
                variants.push(EnumVariant {
                    name: Ident {
                        name: vname,
                        span: vspan,
                    },
                    payload,
                });
                if !self.consume_if(&TokenKind::Semicolon) {
                    break;
                }
            }
        }
        Some(Stmt::EnumDef(EnumDef {
            is_linear,
            doc: None,
            vis,
            name: Ident { name, span: nspan },
            type_params,
            variants,
        }))
    }

    fn parse_fn(&mut self) -> Option<Stmt> {
        let vis = self.parse_visibility();
        let _fn_span = self.expect_with_span(&TokenKind::KwFn)?;
        let no_shadow = self.consume_if(&TokenKind::KwNoShadow);
        let name_tok = self.expect_ident()?;
        let name = Ident {
            name: name_tok.0.clone(),
            span: name_tok.1,
        };

        if (matches!(self.peek_kind(), Some(TokenKind::Ident(_)))
            && matches!(self.peek_kind_at(1), Some(TokenKind::Semicolon)))
            || (matches!(self.peek_kind(), Some(TokenKind::At))
                && matches!(self.peek_kind_at(1), Some(TokenKind::Ident(_)))
                && matches!(self.peek_kind_at(2), Some(TokenKind::Semicolon)))
        {
            self.consume_if(&TokenKind::At);
            let target_tok = self.expect_ident()?;
            let target = Ident {
                name: target_tok.0,
                span: target_tok.1,
            };
            self.expect(&TokenKind::Semicolon)?;
            return Some(Stmt::FnAlias(FnAlias {
                doc: None,
                vis,
                name,
                no_shadow,
                target,
            }));
        }

        // If next is LAngle, it could be generics OR signature.
        let mut type_params = Vec::new();
        if self.check(&TokenKind::LAngle) {
            // Peek further if needed?
            // In NEPL, if there are two < > blocks, the first is always generics.
            // If only one, it's signature.
            // This is a bit tricky to look ahead with the current parser.
            // Let's assume if it looks like generics (idents only), it is generics.
            // NO, let's just try to parse generics first, and if what follows is ALSO an LAngle,
            // then we were correct.
            let saved_pos = self.pos;
            let saved_diags_len = self.diagnostics.len();
            let tentative_params = self.parse_generic_params();
            if self.check(&TokenKind::LAngle) || self.check(&TokenKind::Percent) {
                // Success, we had generics.
                type_params = tentative_params;
            } else {
                // Not generics, backtrack.
                self.pos = saved_pos;
                self.diagnostics.truncate(saved_diags_len);
            }
        }

        let signature = self
            .parse_signature_annotation()?
            .unwrap_or_else(|| Self::infer_signature_from_params(0));

        let params = self.parse_function_params()?;
        let signature = match signature.as_unspanned() {
            TypeExpr::Function {
                params: p,
                result,
                effect,
            } if p.is_empty() => {
                let mut inferred_params = Vec::new();
                for _ in 0..params.len() {
                    inferred_params.push(TypeExpr::Label(None));
                }
                let signature_span = signature.span();
                TypeExpr::Function {
                    params: inferred_params,
                    result: result.clone(),
                    effect: *effect,
                }
                .with_span(signature_span)
            }
            _ => signature,
        };
        self.expect(&TokenKind::Colon)?;
        let body = self.parse_block_after_colon()?;

        let fn_body = Self::fn_body_from_block(body);

        Some(Stmt::FnDef(FnDef {
            is_lambda: false,
            doc: None,
            vis,
            name,
            no_shadow,
            type_params,
            signature,
            params,
            body: fn_body,
        }))
    }

    fn parse_wasm_block(&mut self, dir_span: Span) -> Option<WasmBlock> {
        self.consume_if(&TokenKind::Colon);
        if self.consume_if(&TokenKind::Newline) {
            // ok
        }
        self.expect(&TokenKind::Indent)?;

        let mut lines = Vec::new();
        let mut start_span = dir_span;
        while !self.check(&TokenKind::Dedent) && !self.is_eof() {
            if self.consume_if(&TokenKind::Newline) {
                continue;
            }
            match self.peek_kind() {
                Some(TokenKind::WasmText(_)) => {
                    let tok = self.next().unwrap();
                    if let TokenKind::WasmText(text) = tok.kind {
                        lines.push(text);
                    }
                    start_span = start_span.join(tok.span).unwrap_or(tok.span);
                    self.consume_if(&TokenKind::Newline);
                }
                _ => {
                    let span = self.peek_span().unwrap_or_else(Span::dummy);
                    self.push_error_with_code(
                        DiagnosticCode::Parser(ParserDiagnosticCode::TokenExpected),
                        "expected wasm text line",
                        span,
                    );
                    self.next();
                }
            }
        }

        self.expect(&TokenKind::Dedent)?;
        let end_span = self.peek_span().unwrap_or_else(Span::dummy);
        Some(WasmBlock {
            lines,
            span: dir_span.join(end_span).unwrap_or(dir_span),
        })
    }

    fn parse_llvmir_block(&mut self, dir_span: Span) -> Option<LlvmIrBlock> {
        self.consume_if(&TokenKind::Colon);
        if self.consume_if(&TokenKind::Newline) {
            // ok
        }
        self.expect(&TokenKind::Indent)?;

        let mut lines = Vec::new();
        while !self.check(&TokenKind::Dedent) && !self.is_eof() {
            if self.consume_if(&TokenKind::Newline) {
                continue;
            }
            match self.peek_kind() {
                Some(TokenKind::LlvmIrText(_)) => {
                    let tok = self.next().unwrap();
                    if let TokenKind::LlvmIrText(text) = tok.kind {
                        lines.push(text);
                    }
                    self.consume_if(&TokenKind::Newline);
                }
                _ => {
                    let span = self.peek_span().unwrap_or_else(Span::dummy);
                    self.push_error_with_code(
                        DiagnosticCode::Parser(ParserDiagnosticCode::TokenExpected),
                        "expected llvm ir text line",
                        span,
                    );
                    self.next();
                }
            }
        }

        self.expect(&TokenKind::Dedent)?;
        let end_span = self.peek_span().unwrap_or_else(Span::dummy);
        Some(LlvmIrBlock {
            lines,
            span: dir_span.join(end_span).unwrap_or(dir_span),
        })
    }

    fn parse_block_after_colon(&mut self) -> Option<Block> {
        if self.consume_if(&TokenKind::Newline) {
            if self.single_line_block_depth > 0 {
                let span = self.peek_span().unwrap_or_else(Span::dummy);
                self.push_error_with_code(
                    DiagnosticCode::Parser(
                        crate::diagnostic_codes::ParserDiagnosticCode::TokenUnexpected,
                    ),
                    "single-line block cannot contain multi-line ':' blocks",
                    span,
                );
            }
            while self.consume_if(&TokenKind::Newline) {}
            self.expect(&TokenKind::Indent)?;
            let block = self.parse_block_until(TokenEnd::Dedent)?;
            self.expect(&TokenKind::Dedent)?;
            Some(block)
        } else {
            let start = self.peek_span().unwrap_or_else(Span::dummy);
            self.parse_single_line_block(start)
        }
    }

    fn parse_method(&mut self) -> Option<FnDef> {
        let start = self.peek_span()?;
        let doc = self.parse_declaration_doc();
        if self.is_end(&TokenEnd::Dedent) {
            self.diagnostics.push(
                parser_error(
                    ParserDiagnosticCode::TokenExpected,
                    "this documentation comment has no method to describe",
                    start,
                )
                .with_help(
                    "place the comment before a `fn` definition or use `//` for an ordinary comment",
                ),
            );
            return None;
        }
        let keyword = usize::from(self.check(&TokenKind::KwPub));
        if !matches!(self.peek_kind_at(keyword), Some(TokenKind::KwFn)) {
            self.diagnostics.push(
                parser_error(
                    ParserDiagnosticCode::TokenExpected,
                    "expected a method definition here",
                    self.peek_span().unwrap_or(start),
                )
                .with_help("start a method with `fn` followed by its name and parameters"),
            );
            self.skip_invalid_method_item();
            return None;
        }

        match self.parse_fn()? {
            Stmt::FnDef(mut method) => {
                method.doc = doc;
                Some(method)
            }
            Stmt::FnAlias(alias) => {
                self.diagnostics.push(
                    parser_error(
                        ParserDiagnosticCode::TokenExpected,
                        "a function alias cannot define a method",
                        alias.name.span,
                    )
                    .with_help("define the method with `fn` and call the target in its body"),
                );
                None
            }
            _ => unreachable!(),
        }
    }

    /// Skip the invalid declaration and its indented body, keeping the outer dedent.
    fn skip_invalid_method_item(&mut self) {
        while !self.is_end(&TokenEnd::Line) {
            self.next();
        }
        if !self.consume_if(&TokenKind::Newline) || !self.consume_if(&TokenKind::Indent) {
            return;
        }
        let mut depth = 1;
        while depth > 0 && !self.is_eof() {
            match self.next().map(|token| token.kind) {
                Some(TokenKind::Indent) => depth += 1,
                Some(TokenKind::Dedent) => depth -= 1,
                _ => {}
            }
        }
    }

    fn parse_trait(&mut self) -> Option<Stmt> {
        let vis = self.parse_visibility();
        let kw_span = self.expect_with_span(&TokenKind::KwTrait)?;
        let (name, nspan) = self.expect_ident()?;
        let type_params = self.parse_generic_params();
        self.register_type_arity_hint(&name, type_params.len());
        self.expect(&TokenKind::Colon)?;
        self.consume_if(&TokenKind::Newline);
        self.expect(&TokenKind::Indent)?;
        let mut capabilities = Vec::new();
        let mut methods = Vec::new();
        while !self.check(&TokenKind::Dedent) && !self.is_eof() {
            if self.consume_if(&TokenKind::Newline) {
                continue;
            }
            if let Some(TokenKind::DirCapability(cap)) = self.peek_kind() {
                let cap = cap.clone();
                self.next();
                if !cap.is_empty() {
                    capabilities.push(Self::parse_trait_capability(cap.as_str()));
                }
                self.consume_if(&TokenKind::Newline);
                continue;
            }
            if let Some(method) = self.parse_method() {
                methods.push(method);
            }
        }
        self.expect(&TokenKind::Dedent)?;
        let end_span = self.peek_span().unwrap_or(nspan);
        Some(Stmt::Trait(TraitDef {
            doc: None,
            vis,
            name: Ident { name, span: nspan },
            type_params,
            capabilities,
            methods,
            span: kw_span.join(end_span).unwrap_or(kw_span),
        }))
    }

    fn parse_trait_capability(name: &str) -> TraitCapability {
        let trimmed = name.trim();
        if trimmed.eq_ignore_ascii_case("copy") {
            TraitCapability::Copy
        } else if trimmed.eq_ignore_ascii_case("clone") {
            TraitCapability::Clone
        } else if trimmed.eq_ignore_ascii_case("drop") {
            TraitCapability::Drop
        } else {
            TraitCapability::Unknown(trimmed.to_string())
        }
    }

    fn parse_impl(&mut self) -> Option<Stmt> {
        let kw_span = self.expect_with_span(&TokenKind::KwImpl)?;
        let type_params = self.parse_generic_params();

        let first_ty = self.parse_type_expr()?;

        let (trait_ref, target_ty) = if self.consume_if(&TokenKind::KwFor) {
            let target = self.parse_type_expr()?;
            let target_span = first_ty.span();
            let trait_ref = match Self::type_expr_to_trait_ref(first_ty) {
                Some(tr) => Some(tr),
                _ => {
                    self.push_error_with_code(
                        DiagnosticCode::Parser(ParserDiagnosticCode::IdentifierExpected),
                        "expected trait name before 'for'",
                        target_span,
                    );
                    None
                }
            };
            (trait_ref, target)
        } else {
            (None, first_ty)
        };

        self.expect(&TokenKind::Colon)?;
        self.consume_if(&TokenKind::Newline);
        self.expect(&TokenKind::Indent)?;
        let mut methods = Vec::new();
        while !self.check(&TokenKind::Dedent) && !self.is_eof() {
            if self.consume_if(&TokenKind::Newline) {
                continue;
            }
            if let Some(method) = self.parse_method() {
                methods.push(method);
            }
        }
        self.expect(&TokenKind::Dedent)?;
        let end_span = self.peek_span().unwrap_or(kw_span);
        Some(Stmt::Impl(ImplDef {
            doc: None,
            type_params,
            trait_ref,
            target_ty,
            methods,
            span: kw_span.join(end_span).unwrap_or(kw_span),
        }))
    }

    fn parse_type_annotation_item(&mut self) -> Option<PrefixItem> {
        if self.consume_if(&TokenKind::Percent) {
            let start = self.previous_span().unwrap_or_else(Span::dummy);
            let ty = self.parse_neplg21_type_expr()?;
            let end = self.previous_span().unwrap_or(start);
            let span = start.join(end).unwrap_or(start);
            return Some(PrefixItem::TypeAnnotation(ty, span));
        }

        let start = self.expect_with_span(&TokenKind::LAngle)?;
        let ty = self.parse_type_expr()?;
        self.expect(&TokenKind::RAngle)?;
        let end = self.previous_span().unwrap_or(start);
        let span = start.join(end).unwrap_or(start);
        Some(PrefixItem::TypeAnnotation(ty, span))
    }

    fn parse_lambda_expr_item(&mut self, until_tuple_delim: bool) -> Option<PrefixItem> {
        let (params, params_span) = self.parse_lambda_param_list()?;
        let body = if self.consume_if(&TokenKind::Colon) {
            self.parse_block_after_colon()?
        } else {
            let expr = if until_tuple_delim {
                self.parse_prefix_expr_until_tuple_delim()?
            } else {
                self.parse_prefix_expr()?
            };
            Block {
                span: expr.span,
                items: vec![Stmt::Expr(expr)],
            }
        };
        Some(self.build_lambda_block(params, params_span, body))
    }

    /// 式の終端が改行、閉じ括弧、コロンのいずれでも同じリテラルを構成する。
    /// 数値の直前の負号は字句の一部として扱い、診断範囲にも含める。
    fn take_literal_item(&mut self) -> Option<PrefixItem> {
        let token = self.peek()?;
        let mut span = token.span;
        let mut count = 1;
        let literal = match &token.kind {
            TokenKind::Minus => {
                let number = self.tokens.get(self.pos + 1)?;
                let value = match &number.kind {
                    TokenKind::IntLiteral(v) => Literal::Int(alloc::format!("-{v}")),
                    TokenKind::FloatLiteral(v) => Literal::Float(alloc::format!("-{v}")),
                    _ => return None,
                };
                span = span.join(number.span).unwrap_or(span);
                count = 2;
                value
            }
            TokenKind::IntLiteral(v) => Literal::Int(v.clone()),
            TokenKind::FloatLiteral(v) => Literal::Float(v.clone()),
            TokenKind::BoolLiteral(b) => Literal::Bool(*b),
            TokenKind::CharLiteral(c) => Literal::Char(*c),
            TokenKind::StringLiteral(s) => Literal::Str(s.clone()),
            TokenKind::UnitLiteral => Literal::Unit,
            _ => return None,
        };
        self.pos += count;
        Some(PrefixItem::Literal(literal, span))
    }

    fn parse_prefix_expr(&mut self) -> Option<PrefixExpr> {
        let start_span = self.peek_span().unwrap_or_else(Span::dummy);
        let mut items = Vec::new();
        let mut trailing_semis: u32 = 0;
        let mut in_trailing_semis = false;
        let mut last_semi_span: Option<Span> = None;
        let mut last_pos = usize::MAX;
        let mut no_progress_steps: usize = 0;

        while !self.is_end(&TokenEnd::Line) || self.is_pipe_continuation() {
            if self.pos == last_pos {
                no_progress_steps += 1;
                if no_progress_steps >= MAX_NO_PROGRESS_STEPS {
                    let sp = self.peek_span().unwrap_or(start_span);
                    self.push_error_with_code(
                        DiagnosticCode::Parser(ParserDiagnosticCode::TokenUnexpected),
                        "parser made no progress while parsing expression; recovering",
                        sp,
                    );
                    if self.is_eof() {
                        break;
                    }
                    self.next();
                    no_progress_steps = 0;
                    last_pos = self.pos;
                    continue;
                }
            } else {
                last_pos = self.pos;
                no_progress_steps = 0;
            }

            if self.is_pipe_continuation() && self.check(&TokenKind::Newline) {
                self.next(); // skip newline to continue expression
            }
            if let Some(item) = self.take_literal_item() {
                items.push(item);
                continue;
            }
            match self.peek_kind()? {
                TokenKind::Semicolon => {
                    // semicolon marks statement end; collect and ensure nothing follows on same line
                    let sp = self.next().unwrap().span;
                    trailing_semis += 1;
                    in_trailing_semis = true;
                    last_semi_span = Some(sp);
                    continue;
                }

                // If we've seen trailing semicolons, any other token on the same
                // line is an error: only one statement per line is allowed,
                // UNLESS we are in a block that allows multiple statements per line.
                // But parse_prefix_expr itself should stop here.
                _ if in_trailing_semis => {
                    break;
                }
                TokenKind::Newline | TokenKind::Dedent | TokenKind::Eof => break,
                TokenKind::Colon => {
                    let colon_span = self.next().unwrap().span;
                    let block = self.parse_block_after_colon()?;
                    let span = colon_span.join(block.span).unwrap_or(colon_span);

                    if let Some(last) = items.last() {
                        if let Some((params, params_span)) = Self::try_extract_lambda_params(last) {
                            items.pop();
                            items.push(self.build_lambda_block(params, params_span, block));
                            break;
                        }
                    }

                    if let Some(marker) = Self::tail_block_marker(&items) {
                        if marker == "block" {
                            items.pop();
                        }
                        items.push(PrefixItem::Block(block, span));
                    } else if items
                        .iter()
                        .any(|it| matches!(it, PrefixItem::Symbol(Symbol::If(_))))
                    {
                        let expected = if Self::if_layout_needs_cond(&items) {
                            3
                        } else {
                            2
                        };
                        if expected == 2 {
                            Self::drop_if_optional_cond_marker(&mut items);
                        }
                        match self.extract_if_layout_exprs(block.clone(), expected, colon_span) {
                            Ok(mut args) => {
                                for mut a in args.drain(..) {
                                    if a.items.len() == 1 {
                                        let only = a.items.remove(0);
                                        items.push(only);
                                    } else {
                                        let wrapped = Block {
                                            items: vec![Stmt::Expr(a.clone())],
                                            span: a.span,
                                        };
                                        items.push(PrefixItem::Block(wrapped, a.span));
                                    }
                                }
                            }
                            Err(diag) => {
                                if diag.message == "missing expression(s) in if-layout block" {
                                    match self.extract_if_layout_exprs_lenient(
                                        block.clone(),
                                        expected,
                                        colon_span,
                                    ) {
                                        Ok(mut args) => {
                                            for mut a in args.drain(..) {
                                                if a.items.len() == 1 {
                                                    let only = a.items.remove(0);
                                                    items.push(only);
                                                } else {
                                                    let wrapped = Block {
                                                        items: vec![Stmt::Expr(a.clone())],
                                                        span: a.span,
                                                    };
                                                    items.push(PrefixItem::Block(wrapped, a.span));
                                                }
                                            }
                                        }
                                        Err(diag2) => {
                                            // `if <cond>:` の直後は then 側だけ先に読める。
                                            // else は同インデントの後続行で巻き上げ合成されるため、
                                            // この段階での missing-expression は確定エラーにしない。
                                            if !(expected == 2
                                                && diag2.message
                                                    == "missing expression(s) in if-layout block")
                                            {
                                                self.diagnostics.push(diag2);
                                            }
                                            items.push(PrefixItem::Block(block, span));
                                        }
                                    }
                                } else {
                                    self.diagnostics.push(diag);
                                    items.push(PrefixItem::Block(block, span));
                                }
                            }
                        }
                    } else if items
                        .iter()
                        .any(|it| matches!(it, PrefixItem::Symbol(Symbol::While(_))))
                    {
                        let expected = if Self::while_layout_needs_cond(&items) {
                            2
                        } else {
                            1
                        };
                        match self.extract_while_layout_exprs(block.clone(), expected, colon_span) {
                            Ok(mut args) => {
                                for mut a in args.drain(..) {
                                    if a.items.len() == 1 {
                                        let only = a.items.remove(0);
                                        items.push(only);
                                    } else {
                                        let wrapped = Block {
                                            items: vec![Stmt::Expr(a.clone())],
                                            span: a.span,
                                        };
                                        items.push(PrefixItem::Block(wrapped, a.span));
                                    }
                                }
                            }
                            Err(diag) => {
                                self.diagnostics.push(diag);
                                items.push(PrefixItem::Block(block, span));
                            }
                        }
                    } else {
                        match self.extract_arg_layout_exprs(block.clone(), colon_span) {
                            Ok(mut args) => {
                                for mut a in args.drain(..) {
                                    if a.items.len() == 1 {
                                        let only = a.items.remove(0);
                                        items.push(only);
                                    } else {
                                        let wrapped = Block {
                                            items: vec![Stmt::Expr(a.clone())],
                                            span: a.span,
                                        };
                                        items.push(PrefixItem::Block(wrapped, a.span));
                                    }
                                }
                            }
                            Err(diag) => {
                                self.diagnostics.push(diag);
                                items.push(PrefixItem::Block(block, span));
                            }
                        }
                    }
                    break;
                }
                // Semicolons are handled at statement level (parse_stmt),
                // do not include them inside PrefixExpr items.
                TokenKind::Pipe => {
                    let span = self.next().unwrap().span;
                    items.push(PrefixItem::Pipe(span));
                }
                TokenKind::LAngle | TokenKind::Percent => {
                    let item = self.parse_type_annotation_item()?;
                    items.push(item);
                }
                TokenKind::Backslash => {
                    let item = self.parse_lambda_expr_item(false)?;
                    items.push(item);
                    break;
                }
                TokenKind::Minus => {
                    let span = self.next()?.span;
                    items.push(PrefixItem::Symbol(Symbol::Ident(
                        Ident { name: "-".to_string(), span },
                        Vec::new(),
                        false,
                    )));
                }
                TokenKind::LParen => {
                    let parsed = self.parse_parenthesized_expr_items(false)?;
                    items.extend(parsed);
                }
                TokenKind::KwLet => {
                    let let_span = self.next().unwrap().span;
                    let (is_mut, no_shadow) = self.parse_let_modifiers(let_span);
                    let (name, span) = self.expect_binding_ident()?;
                    self.consume_if(&TokenKind::Equals);
                    items.push(PrefixItem::Symbol(Symbol::Let {
                        name: Ident { name, span },
                        mutable: is_mut,
                        no_shadow,
                    }));
                }
                TokenKind::KwSet => {
                    let set_tok = self.next().unwrap();
                    let (name, span) = self.expect_ident()?;
                    self.consume_if(&TokenKind::Equals);
                    items.push(PrefixItem::Symbol(Symbol::Set {
                        name: Ident {
                            name,
                            span: set_tok.span.join(span).unwrap_or(span),
                        },
                    }));
                }
                TokenKind::DirIntrinsic => {
                    let kw_span = self.next().unwrap().span;
                    let (name, name_span) = match self.peek_kind() {
                        Some(TokenKind::StringLiteral(_)) => {
                            let tok = self.next().unwrap();
                            if let TokenKind::StringLiteral(s) = tok.kind {
                                (s, tok.span)
                            } else {
                                unreachable!()
                            }
                        }
                        _ => {
                            let sp = self.peek_span().unwrap_or(kw_span);
                            self.push_error_with_code(
                                DiagnosticCode::Parser(ParserDiagnosticCode::TokenExpected),
                                "expected string literal for intrinsic name",
                                sp,
                            );
                            return None;
                        }
                    };

                    let mut type_args = Vec::new();
                    if self.check(&TokenKind::LAngle) {
                        self.consume_if(&TokenKind::LAngle);
                        loop {
                            if self.check(&TokenKind::RAngle) {
                                break;
                            }
                            type_args.push(self.parse_type_expr()?);
                            if !self.consume_if(&TokenKind::Comma) {
                                break;
                            }
                        }
                        self.expect(&TokenKind::RAngle)?;
                    }

                    let lp = if self.check(&TokenKind::LParen) {
                        self.next().unwrap().span
                    } else {
                        let sp = self.peek_span().unwrap_or(kw_span);
                        self.push_error_with_code(
                            DiagnosticCode::Parser(ParserDiagnosticCode::TokenExpected),
                            "expected '(' after intrinsic name/res",
                            sp,
                        );
                        return None;
                    };

                    let (args, args_span, _) = if self.check(&TokenKind::RParen) {
                        let rp = self.next().unwrap().span;
                        (Vec::new(), lp.join(rp).unwrap_or(lp), false)
                    } else {
                        self.parse_tuple_items(lp)?
                    };

                    let end_span = args_span;
                    items.push(PrefixItem::Intrinsic(
                        IntrinsicExpr {
                            name,
                            name_span,
                            type_args,
                            args,
                            span: kw_span.join(end_span).unwrap_or(kw_span),
                        },
                        kw_span.join(end_span).unwrap_or(kw_span),
                    ));
                }
                TokenKind::KwIf => {
                    let span = self.next().unwrap().span;
                    items.push(PrefixItem::Symbol(Symbol::If(span)));
                }
                TokenKind::KwWhile => {
                    let span = self.next().unwrap().span;
                    items.push(PrefixItem::Symbol(Symbol::While(span)));
                }
                TokenKind::KwCond => {
                    items.push(self.parse_layout_marker_symbol("cond"));
                }
                TokenKind::KwThen => {
                    items.push(self.parse_layout_marker_symbol("then"));
                }
                TokenKind::KwElse => {
                    items.push(self.parse_layout_marker_symbol("else"));
                }
                TokenKind::KwDo => {
                    items.push(self.parse_layout_marker_symbol("do"));
                }
                TokenKind::KwBlock => {
                    let span = self.next().unwrap().span;
                    if self.consume_if(&TokenKind::Colon) {
                        let block = if self.check(&TokenKind::Newline) {
                            self.parse_block_after_colon()?
                        } else {
                            let err_span = self.peek_span().unwrap_or(span);
                            self.push_error_with_code(
                                DiagnosticCode::Parser(ParserDiagnosticCode::TokenExpected),
                                "block: requires newline after ':' (only whitespace/comment is allowed)",
                                err_span,
                            );
                            self.parse_single_line_block(err_span)?
                        };
                        let bspan = block.span;
                        items.push(PrefixItem::Block(block, bspan));
                        break;
                    } else {
                        let block = self.parse_single_line_block(span)?;
                        let bspan = block.span;
                        items.push(PrefixItem::Block(block, bspan));
                        let continue_outer = match self.peek_kind() {
                            Some(TokenKind::KwBlock) => true,
                            Some(TokenKind::Ident(name)) if name == "else" => true,
                            _ => false,
                        };
                        if !continue_outer {
                            break;
                        }
                    }
                }
                TokenKind::KwMlstr => {
                    let span = self.next().unwrap().span;
                    if self.consume_if(&TokenKind::Colon) {
                        if let Some(content) = self.parse_mlstr_layout(span) {
                            let cspan = span.join(self.peek_span().unwrap_or(span)).unwrap_or(span);
                            items.push(PrefixItem::Literal(Literal::Str(content), cspan));
                        }
                    }
                    break;
                }
                TokenKind::KwTuple => {
                    let span = self.next().unwrap().span;
                    if self.consume_if(&TokenKind::Colon) {
                        let block = self.parse_block_after_colon()?;
                        let args = self.extract_arg_layout_exprs(block.clone(), span).ok()?;
                        items.push(PrefixItem::Tuple(
                            args,
                            span.join(block.span).unwrap_or(span),
                        ));
                        if self.check(&TokenKind::Pipe) || self.is_pipe_continuation() {
                            continue;
                        }
                    }
                    break;
                }
                TokenKind::KwMatch => {
                    let m = self.parse_match_expr()?;
                    let sp = m.span;
                    items.push(PrefixItem::Match(m, sp));
                    break;
                }
                TokenKind::At | TokenKind::Ident(_) => {
                    let ident_item = self.parse_ident_symbol_item(&items, true, true)?;
                    items.push(ident_item);
                }
                TokenKind::Ampersand => {
                    items.push(self.parse_addr_of_symbol());
                }
                TokenKind::Star => {
                    let span = self.next().unwrap().span;
                    items.push(PrefixItem::Symbol(Symbol::Deref(span)));
                }
                _ => {
                    let span = self.peek_span().unwrap_or_else(Span::dummy);
                    self.push_error_with_code(
                        DiagnosticCode::Parser(ParserDiagnosticCode::TokenUnexpected),
                        "unexpected token in expression",
                        span,
                    );
                    self.next();
                }
            }
        }

        // Normalize `cond`/`then`/`else` markers so forms like
        // `if cond then A else B` and the layout `if:` forms are reduced
        // to the basic `if cond A B` shape expected by later passes.
        self.normalize_then_else(&mut items);

        let end_span = if trailing_semis > 0 {
            last_semi_span.unwrap_or(
                items
                    .last()
                    .map(|i| self.item_span(i))
                    .unwrap_or(start_span),
            )
        } else {
            items
                .last()
                .map(|i| self.item_span(i))
                .unwrap_or(start_span)
        };
        Some(PrefixExpr {
            items,
            trailing_semis,
            trailing_semi_span: last_semi_span,
            span: start_span.join(end_span).unwrap_or(start_span),
        })
    }

    fn parse_tuple_items(&mut self, lp_span: Span) -> Option<(Vec<PrefixExpr>, Span, bool)> {
        let mut elems = Vec::new();
        let mut saw_comma = false;
        loop {
            let missing = self.check(&TokenKind::Comma);
            if missing {
                let span = self.peek_span().unwrap_or(lp_span);
                self.diagnostics.push(
                    self.error_with_code(
                        DiagnosticCode::Parser(ParserDiagnosticCode::TokenUnexpected),
                        "missing expression before ','",
                        span,
                    )
                    .with_help("supply the missing expression or remove this comma"),
                );
            } else {
                elems.push(self.parse_prefix_expr_until_tuple_delim()?);
            }
            if self.consume_if(&TokenKind::Comma) {
                saw_comma |= !missing;
                if self.check(&TokenKind::RParen) {
                    if !missing {
                        let sp = self.peek_span().unwrap_or_else(Span::dummy);
                        self.diagnostics.push(
                            self.error_with_code(
                                DiagnosticCode::Parser(ParserDiagnosticCode::TokenUnexpected),
                                "missing expression after ','",
                                sp,
                            )
                            .with_help(
                                "supply an expression before ')' or remove the trailing comma",
                            ),
                        );
                    }
                    let rp = self.next().unwrap().span;
                    let span = lp_span.join(rp).unwrap_or(lp_span);
                    return Some((elems, span, saw_comma));
                }
                continue;
            }
            let rp = if self.consume_if(&TokenKind::RParen) {
                self.previous_span().unwrap_or(lp_span)
            } else {
                let sp = self.peek_span().unwrap_or_else(Span::dummy);
                self.push_error_with_code(
                    DiagnosticCode::Parser(ParserDiagnosticCode::TokenExpected),
                    "expected ')' after parenthesized expression",
                    sp,
                );
                sp
            };
            let span = lp_span.join(rp).unwrap_or(lp_span);
            return Some((elems, span, saw_comma));
        }
    }

    fn parse_parenthesized_expr_items(&mut self, flatten_group: bool) -> Option<Vec<PrefixItem>> {
        let lp = self.next().unwrap().span;
        if self.consume_if(&TokenKind::RParen) {
            let rp = self.previous_span().unwrap_or(lp);
            let span = lp.join(rp).unwrap_or(lp);
            return Some(vec![PrefixItem::Literal(Literal::Unit, span)]);
        }

        let (elems, paren_span, saw_comma) = self.parse_tuple_items(lp)?;
        if saw_comma {
            self.push_error_with_code(
                DiagnosticCode::Parser(ParserDiagnosticCode::TokenUnexpected),
                "legacy tuple literal '(...)' is removed; use 'Tuple:'",
                paren_span,
            );
            return Some(Vec::new());
        }

        if let Some(first) = elems.into_iter().next() {
            if flatten_group {
                return Some(first.items);
            }
            return Some(vec![PrefixItem::Group(first, paren_span)]);
        }
        Some(Vec::new())
    }

    fn parse_prefix_expr_until_tuple_delim(&mut self) -> Option<PrefixExpr> {
        let start_span = self.peek_span().unwrap_or_else(Span::dummy);
        let mut items = Vec::new();
        let mut trailing_semis: u32 = 0;
        let mut in_trailing_semis = false;
        let mut last_semi_span: Option<Span> = None;
        let mut last_pos = usize::MAX;
        let mut no_progress_steps: usize = 0;

        while !self.is_end(&TokenEnd::Line)
            && !matches!(self.peek_kind(), Some(TokenKind::Comma | TokenKind::RParen))
        {
            if self.pos == last_pos {
                no_progress_steps += 1;
                if no_progress_steps >= MAX_NO_PROGRESS_STEPS {
                    let sp = self.peek_span().unwrap_or(start_span);
                    self.push_error_with_code(
                        DiagnosticCode::Parser(ParserDiagnosticCode::TokenUnexpected),
                        "parser made no progress while parsing tuple expression; recovering",
                        sp,
                    );
                    if self.is_eof() {
                        break;
                    }
                    self.next();
                    no_progress_steps = 0;
                    last_pos = self.pos;
                    continue;
                }
            } else {
                last_pos = self.pos;
                no_progress_steps = 0;
            }

            if let Some(item) = self.take_literal_item() {
                items.push(item);
                continue;
            }
            match self.peek_kind()? {
                TokenKind::Semicolon => {
                    let sp = self.next().unwrap().span;
                    trailing_semis += 1;
                    in_trailing_semis = true;
                    last_semi_span = Some(sp);
                    continue;
                }
                _ if in_trailing_semis => {
                    let sp = self.peek_span().unwrap_or_else(Span::dummy);
                    self.push_error_with_code(
                        DiagnosticCode::Parser(
                            crate::diagnostic_codes::ParserDiagnosticCode::TokenUnexpected,
                        ),
                        "unexpected token after ';' (only one statement per line)",
                        sp,
                    );
                    while !self.is_end(&TokenEnd::Line)
                        && !matches!(self.peek_kind(), Some(TokenKind::Comma | TokenKind::RParen))
                    {
                        self.next();
                    }
                    break;
                }
                TokenKind::Newline | TokenKind::Dedent | TokenKind::Eof => break,
                TokenKind::Colon => {
                    let colon_span = self.next().unwrap().span;
                    let block = self.parse_block_after_colon()?;
                    let span = colon_span.join(block.span).unwrap_or(colon_span);

                    if let Some(last) = items.last() {
                        if let Some((params, params_span)) = Self::try_extract_lambda_params(last) {
                            items.pop();
                            items.push(self.build_lambda_block(params, params_span, block));
                            break;
                        }
                    }

                    if let Some(marker) = Self::tail_block_marker(&items) {
                        if marker == "block" {
                            items.pop();
                        }
                        items.push(PrefixItem::Block(block, span));
                    } else if items
                        .iter()
                        .any(|it| matches!(it, PrefixItem::Symbol(Symbol::If(_))))
                    {
                        let expected = if Self::if_layout_needs_cond(&items) {
                            3
                        } else {
                            2
                        };
                        if expected == 2 {
                            Self::drop_if_optional_cond_marker(&mut items);
                        }
                        match self.extract_if_layout_exprs(block.clone(), expected, colon_span) {
                            Ok(mut args) => {
                                for mut a in args.drain(..) {
                                    if a.items.len() == 1 {
                                        let only = a.items.remove(0);
                                        items.push(only);
                                    } else {
                                        let wrapped = Block {
                                            items: vec![Stmt::Expr(a.clone())],
                                            span: a.span,
                                        };
                                        items.push(PrefixItem::Block(wrapped, a.span));
                                    }
                                }
                            }
                            Err(diag) => {
                                if diag.message == "missing expression(s) in if-layout block" {
                                    match self.extract_if_layout_exprs_lenient(
                                        block.clone(),
                                        expected,
                                        colon_span,
                                    ) {
                                        Ok(mut args) => {
                                            for mut a in args.drain(..) {
                                                if a.items.len() == 1 {
                                                    let only = a.items.remove(0);
                                                    items.push(only);
                                                } else {
                                                    let wrapped = Block {
                                                        items: vec![Stmt::Expr(a.clone())],
                                                        span: a.span,
                                                    };
                                                    items.push(PrefixItem::Block(wrapped, a.span));
                                                }
                                            }
                                        }
                                        Err(diag2) => {
                                            if !(expected == 2
                                                && diag2.message
                                                    == "missing expression(s) in if-layout block")
                                            {
                                                self.diagnostics.push(diag2);
                                            }
                                            items.push(PrefixItem::Block(block, span));
                                        }
                                    }
                                } else {
                                    self.diagnostics.push(diag);
                                    items.push(PrefixItem::Block(block, span));
                                }
                            }
                        }
                    } else if items
                        .iter()
                        .any(|it| matches!(it, PrefixItem::Symbol(Symbol::While(_))))
                    {
                        let expected = if Self::while_layout_needs_cond(&items) {
                            2
                        } else {
                            1
                        };
                        match self.extract_while_layout_exprs(block.clone(), expected, colon_span) {
                            Ok(mut args) => {
                                for mut a in args.drain(..) {
                                    if a.items.len() == 1 {
                                        let only = a.items.remove(0);
                                        items.push(only);
                                    } else {
                                        let wrapped = Block {
                                            items: vec![Stmt::Expr(a.clone())],
                                            span: a.span,
                                        };
                                        items.push(PrefixItem::Block(wrapped, a.span));
                                    }
                                }
                            }
                            Err(diag) => {
                                self.diagnostics.push(diag);
                                items.push(PrefixItem::Block(block, span));
                            }
                        }
                    } else {
                        match self.extract_arg_layout_exprs(block.clone(), colon_span) {
                            Ok(mut args) => {
                                for mut a in args.drain(..) {
                                    if a.items.len() == 1 {
                                        let only = a.items.remove(0);
                                        items.push(only);
                                    } else {
                                        let wrapped = Block {
                                            items: vec![Stmt::Expr(a.clone())],
                                            span: a.span,
                                        };
                                        items.push(PrefixItem::Block(wrapped, a.span));
                                    }
                                }
                            }
                            Err(diag) => {
                                self.diagnostics.push(diag);
                                items.push(PrefixItem::Block(block, span));
                            }
                        }
                    }
                    break;
                }
                TokenKind::Pipe => {
                    let span = self.next().unwrap().span;
                    items.push(PrefixItem::Pipe(span));
                }
                TokenKind::LAngle | TokenKind::Percent => {
                    let item = self.parse_type_annotation_item()?;
                    items.push(item);
                }
                TokenKind::Backslash => {
                    let item = self.parse_lambda_expr_item(true)?;
                    items.push(item);
                    break;
                }
                TokenKind::LParen => {
                    let parsed = self.parse_parenthesized_expr_items(true)?;
                    items.extend(parsed);
                }
                TokenKind::KwLet => {
                    let let_span = self.next().unwrap().span;
                    let (is_mut, no_shadow) = self.parse_let_modifiers(let_span);
                    let (name, span) = self.expect_binding_ident()?;
                    self.consume_if(&TokenKind::Equals);
                    items.push(PrefixItem::Symbol(Symbol::Let {
                        name: Ident { name, span },
                        mutable: is_mut,
                        no_shadow,
                    }));
                }
                TokenKind::KwSet => {
                    let _ = self.next();
                    let (mut name, mut span) = self.expect_ident()?;
                    // Handle field access in set: set v.len = 10
                    while self.consume_if(&TokenKind::Dot) {
                        if let Some((field, fspan)) = self.expect_ident() {
                            name.push('.');
                            name.push_str(&field);
                            span = span.join(fspan).unwrap_or(span);
                        } else {
                            break;
                        }
                    }
                    items.push(PrefixItem::Symbol(Symbol::Set {
                        name: Ident { name, span },
                    }));
                }
                TokenKind::KwIf => {
                    let span = self.next().unwrap().span;
                    items.push(PrefixItem::Symbol(Symbol::If(span)));
                }
                TokenKind::KwWhile => {
                    let span = self.next().unwrap().span;
                    items.push(PrefixItem::Symbol(Symbol::While(span)));
                }
                TokenKind::KwCond => {
                    items.push(self.parse_layout_marker_symbol("cond"));
                }
                TokenKind::KwThen => {
                    items.push(self.parse_layout_marker_symbol("then"));
                }
                TokenKind::KwElse => {
                    items.push(self.parse_layout_marker_symbol("else"));
                }
                TokenKind::KwDo => {
                    items.push(self.parse_layout_marker_symbol("do"));
                }
                TokenKind::KwBlock => {
                    let span = self.next().unwrap().span;
                    if self.consume_if(&TokenKind::Colon) {
                        let block = if self.check(&TokenKind::Newline) {
                            self.parse_block_after_colon()?
                        } else {
                            let err_span = self.peek_span().unwrap_or(span);
                            self.push_error_with_code(
                                DiagnosticCode::Parser(ParserDiagnosticCode::TokenExpected),
                                "block: requires newline after ':' (only whitespace/comment is allowed)",
                                err_span,
                            );
                            self.parse_single_line_block(err_span)?
                        };
                        let bspan = block.span;
                        items.push(PrefixItem::Block(block, bspan));
                        break;
                    } else {
                        let block = self.parse_single_line_block_until_tuple_delim(span)?;
                        let bspan = block.span;
                        items.push(PrefixItem::Block(block, bspan));
                    }
                }
                TokenKind::KwMatch => {
                    let m = self.parse_match_expr()?;
                    let sp = m.span;
                    items.push(PrefixItem::Match(m, sp));
                    break;
                }
                TokenKind::At | TokenKind::Ident(_) => {
                    let ident_item = self.parse_ident_symbol_item(&items, true, true)?;
                    items.push(ident_item);
                }
                TokenKind::Ampersand => {
                    items.push(self.parse_addr_of_symbol());
                }
                TokenKind::Star => {
                    let span = self.next().unwrap().span;
                    items.push(PrefixItem::Symbol(Symbol::Deref(span)));
                }
                _ => {
                    let span = self.peek_span().unwrap_or_else(Span::dummy);
                    self.push_error_with_code(
                        DiagnosticCode::Parser(ParserDiagnosticCode::TokenUnexpected),
                        "unexpected token in expression",
                        span,
                    );
                    self.next();
                }
            }
        }

        self.normalize_then_else(&mut items);

        let end_span = if trailing_semis > 0 {
            last_semi_span.unwrap_or(
                items
                    .last()
                    .map(|i| self.item_span(i))
                    .unwrap_or(start_span),
            )
        } else {
            items
                .last()
                .map(|i| self.item_span(i))
                .unwrap_or(start_span)
        };
        Some(PrefixExpr {
            items,
            trailing_semis,
            trailing_semi_span: last_semi_span,
            span: start_span.join(end_span).unwrap_or(start_span),
        })
    }

    fn parse_match_expr(&mut self) -> Option<MatchExpr> {
        let match_span = self.next()?.span;
        // parse scrutinee until Colon
        let scrutinee = self.parse_prefix_expr_until_colon()?;
        let colon_span = if self.check(&TokenKind::Colon) {
            self.next().unwrap().span
        } else {
            let sp = self.peek_span().unwrap_or_else(Span::dummy);
            self.push_error_with_code(
                DiagnosticCode::Parser(ParserDiagnosticCode::TokenExpected),
                "expected ':' after match",
                sp,
            );
            Span::dummy()
        };
        let arms = self.parse_match_arms()?;
        let span = match_span.join(colon_span).unwrap_or(match_span);
        Some(MatchExpr {
            scrutinee,
            arms,
            span,
        })
    }

    fn parse_prefix_expr_until_colon(&mut self) -> Option<PrefixExpr> {
        let start_span = self.peek_span().unwrap_or_else(Span::dummy);
        let mut items = Vec::new();
        let mut trailing_semis: u32 = 0;
        let mut last_semi_span: Option<Span> = None;
        let mut last_pos = usize::MAX;
        let mut no_progress_steps: usize = 0;
        while !self.is_end(&TokenEnd::Line) {
            if self.pos == last_pos {
                no_progress_steps += 1;
                if no_progress_steps >= MAX_NO_PROGRESS_STEPS {
                    let sp = self.peek_span().unwrap_or(start_span);
                    self.push_error_with_code(
                        DiagnosticCode::Parser(ParserDiagnosticCode::TokenUnexpected),
                        "parser made no progress while parsing match scrutinee; recovering",
                        sp,
                    );
                    if self.is_eof() {
                        break;
                    }
                    self.next();
                    no_progress_steps = 0;
                    last_pos = self.pos;
                    continue;
                }
            } else {
                last_pos = self.pos;
                no_progress_steps = 0;
            }

            if let Some(item) = self.take_literal_item() {
                items.push(item);
                continue;
            }
            match self.peek_kind()? {
                TokenKind::Newline | TokenKind::Dedent | TokenKind::Eof => break,
                TokenKind::Colon => break,
                TokenKind::Semicolon => {
                    let sp = self.next().unwrap().span;
                    self.push_error_with_code(
                        DiagnosticCode::Parser(ParserDiagnosticCode::TokenUnexpected),
                        "';' must appear at end of a line",
                        sp,
                    );
                    // recovery: skip until colon or end of line
                    while !self.is_end(&TokenEnd::Line) {
                        self.next();
                    }
                    trailing_semis += 1;
                    last_semi_span = Some(sp);
                    break;
                }
                TokenKind::Pipe => {
                    let span = self.next().unwrap().span;
                    items.push(PrefixItem::Pipe(span));
                }
                TokenKind::LAngle | TokenKind::Percent => {
                    let item = self.parse_type_annotation_item()?;
                    items.push(item);
                }
                TokenKind::LParen => {
                    let parsed = self.parse_parenthesized_expr_items(true)?;
                    items.extend(parsed);
                }
                TokenKind::At | TokenKind::Ident(_) => {
                    // match scrutinee 側でも `E::A` / `obj.field` を同じ規則で扱う
                    let ident_item = self.parse_ident_symbol_item(&items, true, true)?;
                    items.push(ident_item);
                }
                TokenKind::KwLet => {
                    let let_span = self.next().unwrap().span;
                    let (is_mut, no_shadow) = self.parse_let_modifiers(let_span);
                    let (name, span) = self.expect_binding_ident()?;
                    items.push(PrefixItem::Symbol(Symbol::Let {
                        name: Ident { name, span },
                        mutable: is_mut,
                        no_shadow,
                    }));
                }
                TokenKind::KwSet => {
                    let _ = self.next();
                    let (mut name, mut span) = self.expect_ident()?;
                    // Handle field access in set: set v.len = 10
                    while self.consume_if(&TokenKind::Dot) {
                        if let Some((field, fspan)) = self.expect_ident() {
                            name.push('.');
                            name.push_str(&field);
                            span = span.join(fspan).unwrap_or(span);
                        } else {
                            break;
                        }
                    }
                    items.push(PrefixItem::Symbol(Symbol::Set {
                        name: Ident { name, span },
                    }));
                }
                TokenKind::KwIf => {
                    let span = self.next().unwrap().span;
                    items.push(PrefixItem::Symbol(Symbol::If(span)));
                }
                TokenKind::KwWhile => {
                    let span = self.next().unwrap().span;
                    items.push(PrefixItem::Symbol(Symbol::While(span)));
                }
                TokenKind::KwCond => {
                    items.push(self.parse_layout_marker_symbol("cond"));
                }
                TokenKind::KwThen => {
                    items.push(self.parse_layout_marker_symbol("then"));
                }
                TokenKind::KwElse => {
                    items.push(self.parse_layout_marker_symbol("else"));
                }
                TokenKind::KwDo => {
                    items.push(self.parse_layout_marker_symbol("do"));
                }
                TokenKind::Ampersand => {
                    items.push(self.parse_addr_of_symbol());
                }
                TokenKind::Star => {
                    let span = self.next().unwrap().span;
                    items.push(PrefixItem::Symbol(Symbol::Deref(span)));
                }
                _ => {
                    let span = self.peek_span().unwrap_or_else(Span::dummy);
                    self.push_error_with_code(
                        DiagnosticCode::Parser(ParserDiagnosticCode::TokenUnexpected),
                        "unexpected token in expression",
                        span,
                    );
                    self.next();
                }
            }
        }
        // Normalize 'then'/'else' markers inside scrutinee/prefix until colon.
        self.normalize_then_else(&mut items);

        let end_span = items
            .last()
            .map(|i| self.item_span(i))
            .unwrap_or(start_span);
        Some(PrefixExpr {
            items,
            trailing_semis,
            trailing_semi_span: last_semi_span,
            span: start_span.join(end_span).unwrap_or(start_span),
        })
    }

    fn normalize_then_else(&mut self, items: &mut Vec<PrefixItem>) {
        // Remove inline `cond`/`then`/`else` tokens, but preserve a leading
        // marker when it is the first item on the line (marker form).
        let has_then_else = items.iter().any(|item| {
            matches!(
                item,
                PrefixItem::Symbol(crate::ast::Symbol::Ident(ident, _, _))
                    if ident.name == "then" || ident.name == "else"
            )
        });
        let has_do = items.iter().any(|item| {
            matches!(
                item,
                PrefixItem::Symbol(crate::ast::Symbol::Ident(ident, _, _)) if ident.name == "do"
            )
        });
        let has_while = items
            .iter()
            .any(|item| matches!(item, PrefixItem::Symbol(Symbol::While(_))));
        let mut i = 0;
        while i < items.len() {
            let remove = match &items[i] {
                PrefixItem::Symbol(crate::ast::Symbol::Ident(ident, _, _)) => {
                    let n = ident.name.as_str();
                    // remove only if not the first item (i != 0)
                    ((n == "then" || n == "else") && i != 0)
                        || (n == "cond" && i != 0 && (has_then_else || (has_do && has_while)))
                        || (n == "do" && i != 0 && has_while)
                }
                _ => false,
            };
            if remove {
                items.remove(i);
            } else {
                i += 1;
            }
        }
    }

    /// Peek at the role marker without modifying the expression. O(1) operation.
    fn peek_role_from_expr(expr: &PrefixExpr) -> Option<IfRole> {
        // Check first item only - markers always appear at the start
        if let Some(PrefixItem::Symbol(Symbol::Ident(id, _, _))) = expr.items.first() {
            match id.name.as_str() {
                "cond" => return Some(IfRole::Cond),
                "then" => return Some(IfRole::Then),
                "else" => return Some(IfRole::Else),
                _ => {}
            }
        }
        // Check if marker is inside a Block (for block-style markers like `else:`)
        for item in &expr.items {
            if let PrefixItem::Block(block, _) = item {
                let inner_opt = match block.items.first() {
                    Some(Stmt::Expr(inner)) | Some(Stmt::ExprSemi(inner, _)) => Some(inner),
                    _ => None,
                };
                if let Some(inner) = inner_opt {
                    if let Some(PrefixItem::Symbol(Symbol::Ident(id, _, _))) = inner.items.first() {
                        match id.name.as_str() {
                            "cond" => return Some(IfRole::Cond),
                            "then" => return Some(IfRole::Then),
                            "else" => return Some(IfRole::Else),
                            _ => {}
                        }
                    }
                }
            }
        }
        None
    }

    fn take_role_from_expr(expr: &mut PrefixExpr) -> Option<IfRole> {
        // Direct marker case: first item is the marker identifier
        if let Some(PrefixItem::Symbol(Symbol::Ident(id, _, _))) = expr.items.first() {
            if id.name == "cond" {
                expr.items.remove(0);
                return Some(IfRole::Cond);
            } else if id.name == "then" {
                expr.items.remove(0);
                return Some(IfRole::Then);
            } else if id.name == "else" {
                expr.items.remove(0);
                return Some(IfRole::Else);
            }
        }
        // The marker may be wrapped inside a Block item anywhere in the expr's items.
        // Scan each item and, if found, remove the marker and normalize the whole
        // expr into a single Block PrefixItem containing the remaining inner expr.
        for i in 0..expr.items.len() {
            if let PrefixItem::Block(block, block_span) = &mut expr.items[i] {
                if let Some(stmt) = block.items.first_mut() {
                    let inner_opt = match stmt {
                        Stmt::Expr(inner) | Stmt::ExprSemi(inner, _) => Some(inner),
                        _ => None,
                    };
                    if let Some(inner) = inner_opt {
                        if let Some(PrefixItem::Symbol(Symbol::Ident(id, _, _))) =
                            inner.items.first()
                        {
                            let role = if id.name == "cond" {
                                IfRole::Cond
                            } else if id.name == "then" {
                                IfRole::Then
                            } else if id.name == "else" {
                                IfRole::Else
                            } else {
                                continue;
                            };
                            // remove the marker token
                            inner.items.remove(0);
                            // Use std::mem::take to avoid clone
                            let inner_expr = core::mem::take(inner);
                            let wrapped_block = Block {
                                items: vec![Stmt::Expr(inner_expr)],
                                span: *block_span,
                            };
                            expr.items = vec![PrefixItem::Block(wrapped_block, *block_span)];
                            return Some(role);
                        }
                    }
                }
            }
        }

        None
    }

    fn take_while_role_from_expr(expr: &mut PrefixExpr) -> Option<WhileRole> {
        if let Some(PrefixItem::Symbol(Symbol::Ident(id, _, _))) = expr.items.first() {
            if id.name == "cond" {
                expr.items.remove(0);
                return Some(WhileRole::Cond);
            } else if id.name == "do" {
                expr.items.remove(0);
                return Some(WhileRole::Do);
            }
        }
        for i in 0..expr.items.len() {
            if let PrefixItem::Block(block, block_span) = &mut expr.items[i] {
                if let Some(stmt) = block.items.first_mut() {
                    let inner_opt = match stmt {
                        Stmt::Expr(inner) | Stmt::ExprSemi(inner, _) => Some(inner),
                        _ => None,
                    };
                    if let Some(inner) = inner_opt {
                        if let Some(PrefixItem::Symbol(Symbol::Ident(id, _, _))) =
                            inner.items.first()
                        {
                            let role = if id.name == "cond" {
                                WhileRole::Cond
                            } else if id.name == "do" {
                                WhileRole::Do
                            } else {
                                continue;
                            };
                            inner.items.remove(0);
                            let wrapped_block = Block {
                                items: vec![Stmt::Expr(inner.clone())],
                                span: *block_span,
                            };
                            expr.items = vec![PrefixItem::Block(wrapped_block, *block_span)];
                            return Some(role);
                        }
                    }
                }
            }
        }
        None
    }

    fn block_marker_name<'a>(item: &'a PrefixItem) -> Option<&'a str> {
        if let PrefixItem::Symbol(Symbol::Ident(id, _, _)) = item {
            match id.name.as_str() {
                "block" | "cond" | "then" | "else" | "do" => Some(id.name.as_str()),
                _ => None,
            }
        } else {
            None
        }
    }

    fn sole_non_type_marker(items: &[PrefixItem]) -> Option<&str> {
        let mut marker: Option<&PrefixItem> = None;
        for item in items {
            if matches!(item, PrefixItem::TypeAnnotation(_, _)) {
                continue;
            }
            if marker.is_some() {
                return None;
            }
            marker = Some(item);
        }
        marker.and_then(Self::block_marker_name)
    }

    fn tail_block_marker(items: &[PrefixItem]) -> Option<&str> {
        let mut last_non_type: Option<&PrefixItem> = None;
        for item in items.iter().rev() {
            if matches!(item, PrefixItem::TypeAnnotation(_, _)) {
                continue;
            }
            last_non_type = Some(item);
            break;
        }
        if let Some(item) = last_non_type {
            if let Some("block") = Self::block_marker_name(item) {
                return Some("block");
            }
        }
        Self::sole_non_type_marker(items)
    }

    fn clone_expr_and_semi(stmt: &Stmt) -> Option<(PrefixExpr, Option<Span>)> {
        match stmt {
            Stmt::Expr(e) => Some((e.clone(), None)),
            Stmt::ExprSemi(e, semi_span) => Some((e.clone(), *semi_span)),
            _ => None,
        }
    }

    fn stmt_from_expr_with_semi(expr: PrefixExpr, semi_span: Option<Span>) -> Stmt {
        if semi_span.is_some() {
            Stmt::ExprSemi(expr, semi_span)
        } else {
            Stmt::Expr(expr)
        }
    }

    fn expr_from_stmt_preserving_semicolon(&self, stmt: Stmt) -> Option<PrefixExpr> {
        match stmt {
            Stmt::Expr(e) => Some(e),
            Stmt::ExprSemi(e, semi_span) => {
                let semi = semi_span.unwrap_or(e.span);
                let block_span = e.span.join(semi).unwrap_or(e.span);
                let wrapped = PrefixExpr {
                    items: vec![PrefixItem::Block(
                        Block {
                            items: vec![Stmt::ExprSemi(e, semi_span)],
                            span: block_span,
                        },
                        block_span,
                    )],
                    trailing_semis: 0,
                    trailing_semi_span: None,
                    span: block_span,
                };
                Some(wrapped)
            }
            _ => None,
        }
    }

    fn reject_layout_semicolon(&self, stmt: &Stmt, context: &str) -> Result<(), Diagnostic> {
        if let Stmt::ExprSemi(_, semi_span) = stmt {
            let span = semi_span.unwrap_or(self.stmt_span(stmt));
            return Err(parser_error(
                ParserDiagnosticCode::TokenUnexpected,
                alloc::format!("';' is not allowed in {} layout expression", context),
                span,
            ));
        }
        Ok(())
    }

    fn if_layout_needs_cond(items: &[PrefixItem]) -> bool {
        // Detect `... if:` or `... if cond:` (no real cond-expr yet)
        // Ignore trailing type annotations for detection.
        let mut tail: Vec<&PrefixItem> = items.iter().collect();
        while let Some(PrefixItem::TypeAnnotation(_, _)) = tail.last().copied() {
            tail.pop();
        }
        match tail.as_slice() {
            [.., PrefixItem::Symbol(Symbol::If(_))] => true,
            _ => false,
        }
    }

    fn drop_if_optional_cond_marker(items: &mut Vec<PrefixItem>) {
        let if_pos = items
            .iter()
            .position(|it| matches!(it, PrefixItem::Symbol(Symbol::If(_))));
        let Some(if_pos) = if_pos else {
            return;
        };
        let marker_pos = if_pos + 1;
        if marker_pos >= items.len() {
            return;
        }
        if matches!(
            &items[marker_pos],
            PrefixItem::Symbol(Symbol::Ident(id, _, _)) if id.name == "cond"
        ) {
            items.remove(marker_pos);
        }
    }

    fn while_layout_needs_cond(items: &[PrefixItem]) -> bool {
        let mut tail: Vec<&PrefixItem> = items.iter().collect();
        while let Some(PrefixItem::TypeAnnotation(_, _)) = tail.last().copied() {
            tail.pop();
        }
        match tail.as_slice() {
            [.., PrefixItem::Symbol(Symbol::While(_))] => true,
            _ => false,
        }
    }

    fn extract_if_layout_exprs(
        &mut self,
        block: Block,
        expected: usize,
        header_span: Span,
    ) -> Result<Vec<PrefixExpr>, Diagnostic> {
        let mut branches: Vec<(Option<IfRole>, Vec<Stmt>)> = Vec::new();
        let mut current_branch: Vec<Stmt> = Vec::new();
        let mut current_role: Option<IfRole> = None;

        for stmt in block.items {
            self.reject_layout_semicolon(&stmt, "if")?;
            let mut is_marker = false;
            if let Some((mut expr, semi_span)) = Self::clone_expr_and_semi(&stmt) {
                if let Some(role) = Self::take_role_from_expr(&mut expr) {
                    // It's a marker! Finish previous branch if not empty.
                    if !current_branch.is_empty() || current_role.is_some() {
                        branches.push((current_role, current_branch));
                    }
                    // Start a new branch for this role.
                    current_role = Some(role);
                    current_branch = Vec::new();
                    // If there was something else on the marker line, treat that as
                    // the complete expression for this branch (push immediately).
                    if !expr.items.is_empty() {
                        current_branch.push(Self::stmt_from_expr_with_semi(expr, semi_span));
                        branches.push((current_role, current_branch));
                        // reset for following positional branches
                        current_role = None;
                        current_branch = Vec::new();
                    }
                    is_marker = true;
                }
            }
            if !is_marker {
                current_branch.push(stmt);
            }
        }
        if !current_branch.is_empty() || current_role.is_some() {
            branches.push((current_role, current_branch));
        }

        // Expand branches so that positional groups with multiple statements are
        // split into separate positional branches (one stmt -> one branch).
        let mut expanded: Vec<(Option<IfRole>, Vec<Stmt>)> = Vec::new();
        for (role, stmts) in branches {
            if role.is_some() {
                expanded.push((role, stmts));
            } else {
                for s in stmts {
                    expanded.push((None, vec![s]));
                }
            }
        }

        // Assign to slots: positional first, then fill by role.
        // If NO markers are used, we expect exactly `expected` branches and they map positionally.
        let mut slots: Vec<Option<PrefixExpr>> = vec![None; expected];

        let role_to_index = |role: IfRole| -> Option<usize> {
            match (expected, role) {
                (3, IfRole::Cond) => Some(0),
                (3, IfRole::Then) => Some(1),
                (3, IfRole::Else) => Some(2),
                (2, IfRole::Then) => Some(0),
                (2, IfRole::Else) => Some(1),
                _ => None,
            }
        };

        let mut next_unfilled = 0usize;
        let mut last_role_idx: Option<usize> = None;
        for (role, stmts) in expanded {
            // Convert statements into a single PrefixExpr (wrapped in Block if multiple)
            let expr = if stmts.len() == 1 {
                self.expr_from_stmt_preserving_semicolon(stmts.into_iter().next().unwrap())
                    .unwrap()
            } else {
                let span = if let (Some(f), Some(l)) = (stmts.first(), stmts.last()) {
                    self.stmt_span(f)
                        .join(self.stmt_span(l))
                        .unwrap_or_else(|| self.stmt_span(f))
                } else {
                    header_span
                };
                PrefixExpr {
                    items: vec![PrefixItem::Block(Block { items: stmts, span }, span)],
                    trailing_semis: 0,
                    trailing_semi_span: None,
                    span,
                }
            };

            if let Some(r) = role {
                let idx = match role_to_index(r) {
                    Some(i) => i,
                    None => {
                        return Err(parser_error(
                            ParserDiagnosticCode::TokenUnexpected,
                            "invalid marker in this if-layout form",
                            expr.span,
                        ));
                    }
                };
                if let Some(prev_idx) = last_role_idx {
                    if idx < prev_idx {
                        return Err(parser_error(
                            ParserDiagnosticCode::TokenUnexpected,
                            "invalid marker order in if-layout block",
                            expr.span,
                        ));
                    }
                }
                if slots[idx].is_some() {
                    return Err(parser_error(
                        ParserDiagnosticCode::TokenUnexpected,
                        "duplicate marker in if-layout block",
                        expr.span,
                    ));
                }
                slots[idx] = Some(expr);
                last_role_idx = Some(idx);
            } else {
                while next_unfilled < expected && slots[next_unfilled].is_some() {
                    next_unfilled += 1;
                }
                if next_unfilled >= expected {
                    return Err(parser_error(
                        ParserDiagnosticCode::TokenUnexpected,
                        "too many expressions in if-layout block",
                        expr.span,
                    ));
                }
                slots[next_unfilled] = Some(expr);
                next_unfilled += 1;
            }
        }

        if slots.iter().any(|s| s.is_none()) {
            return Err(parser_error(
                ParserDiagnosticCode::TokenExpected,
                "missing expression(s) in if-layout block",
                header_span,
            ));
        }

        Ok(slots.into_iter().map(|s| s.unwrap()).collect())
    }

    fn extract_if_layout_exprs_lenient(
        &mut self,
        block: Block,
        expected: usize,
        header_span: Span,
    ) -> Result<Vec<PrefixExpr>, Diagnostic> {
        let mut entries: Vec<(Option<IfRole>, PrefixExpr)> = Vec::new();
        let mut pending_role: Option<IfRole> = None;

        for stmt in block.items {
            self.reject_layout_semicolon(&stmt, "if")?;
            let (mut marker_expr, semi_span) = match Self::clone_expr_and_semi(&stmt) {
                Some(v) => v,
                None => {
                    return Err(parser_error(
                        ParserDiagnosticCode::TokenUnexpected,
                        "only expressions are allowed in if-layout block",
                        self.stmt_span(&stmt),
                    ));
                }
            };

            if let Some(role) = Self::take_role_from_expr(&mut marker_expr) {
                if marker_expr.items.is_empty() {
                    if pending_role.is_some() {
                        return Err(parser_error(
                            ParserDiagnosticCode::TokenUnexpected,
                            "duplicate marker in if-layout block",
                            marker_expr.span,
                        ));
                    }
                    pending_role = Some(role);
                } else {
                    let stmt_with_semi = Self::stmt_from_expr_with_semi(marker_expr, semi_span);
                    let preserved = self
                        .expr_from_stmt_preserving_semicolon(stmt_with_semi)
                        .unwrap();
                    entries.push((Some(role), preserved));
                }
                continue;
            }

            let expr = self.expr_from_stmt_preserving_semicolon(stmt).unwrap();
            let role = pending_role.take();
            entries.push((role, expr));
        }

        if pending_role.is_some() {
            return Err(parser_error(
                ParserDiagnosticCode::TokenExpected,
                "missing expression(s) in if-layout block",
                header_span,
            ));
        }

        let mut slots: Vec<Option<PrefixExpr>> = vec![None; expected];
        let role_to_index = |role: IfRole| -> Option<usize> {
            match (expected, role) {
                (3, IfRole::Cond) => Some(0),
                (3, IfRole::Then) => Some(1),
                (3, IfRole::Else) => Some(2),
                (2, IfRole::Then) => Some(0),
                (2, IfRole::Else) => Some(1),
                _ => None,
            }
        };

        let mut next_unfilled = 0usize;
        let mut last_role_idx: Option<usize> = None;
        for (role, expr) in entries {
            if let Some(r) = role {
                let idx = match role_to_index(r) {
                    Some(i) => i,
                    None => {
                        return Err(parser_error(
                            ParserDiagnosticCode::TokenUnexpected,
                            "invalid marker in this if-layout form",
                            expr.span,
                        ));
                    }
                };
                if let Some(prev_idx) = last_role_idx {
                    if idx < prev_idx {
                        return Err(parser_error(
                            ParserDiagnosticCode::TokenUnexpected,
                            "invalid marker order in if-layout block",
                            expr.span,
                        ));
                    }
                }
                if slots[idx].is_some() {
                    return Err(parser_error(
                        ParserDiagnosticCode::TokenUnexpected,
                        "duplicate marker in if-layout block",
                        expr.span,
                    ));
                }
                slots[idx] = Some(expr);
                last_role_idx = Some(idx);
            } else {
                while next_unfilled < expected && slots[next_unfilled].is_some() {
                    next_unfilled += 1;
                }
                if next_unfilled >= expected {
                    return Err(parser_error(
                        ParserDiagnosticCode::TokenUnexpected,
                        "too many expressions in if-layout block",
                        expr.span,
                    ));
                }
                slots[next_unfilled] = Some(expr);
                next_unfilled += 1;
            }
        }

        if slots.iter().any(|s| s.is_none()) {
            return Err(parser_error(
                ParserDiagnosticCode::TokenExpected,
                "missing expression(s) in if-layout block",
                header_span,
            ));
        }

        Ok(slots.into_iter().map(|s| s.unwrap()).collect())
    }

    fn extract_while_layout_exprs(
        &mut self,
        block: Block,
        expected: usize,
        header_span: Span,
    ) -> Result<Vec<PrefixExpr>, Diagnostic> {
        let mut branches: Vec<(Option<WhileRole>, Vec<Stmt>)> = Vec::new();
        let mut current_branch: Vec<Stmt> = Vec::new();
        let mut current_role: Option<WhileRole> = None;

        for stmt in block.items {
            let mut is_marker = false;
            if let Some((mut expr, semi_span)) = Self::clone_expr_and_semi(&stmt) {
                let role_opt = Self::take_while_role_from_expr(&mut expr);
                if let Some(role) = role_opt {
                    if !current_branch.is_empty() || current_role.is_some() {
                        branches.push((current_role, current_branch));
                    }
                    current_role = Some(role);
                    current_branch = Vec::new();
                    if !expr.items.is_empty() {
                        current_branch.push(Self::stmt_from_expr_with_semi(expr, semi_span));
                        branches.push((current_role, current_branch));
                        current_role = None;
                        current_branch = Vec::new();
                    }
                    is_marker = true;
                }
            }
            if !is_marker {
                current_branch.push(stmt);
            }
        }
        if !current_branch.is_empty() || current_role.is_some() {
            branches.push((current_role, current_branch));
        }

        let mut expanded: Vec<(Option<WhileRole>, Vec<Stmt>)> = Vec::new();
        for (role, stmts) in branches {
            if role.is_some() {
                expanded.push((role, stmts));
            } else {
                for s in stmts {
                    expanded.push((None, vec![s]));
                }
            }
        }

        let mut slots: Vec<Option<PrefixExpr>> = vec![None; expected];

        let role_to_index = |role: WhileRole| -> Option<usize> {
            match (expected, role) {
                (2, WhileRole::Cond) => Some(0),
                (2, WhileRole::Do) => Some(1),
                (1, WhileRole::Do) => Some(0),
                _ => None,
            }
        };

        let mut next_unfilled = 0usize;
        for (role, stmts) in expanded {
            let expr = if stmts.len() == 1 {
                self.expr_from_stmt_preserving_semicolon(stmts.into_iter().next().unwrap())
                    .unwrap()
            } else {
                let span = if let (Some(f), Some(l)) = (stmts.first(), stmts.last()) {
                    self.stmt_span(f)
                        .join(self.stmt_span(l))
                        .unwrap_or_else(|| self.stmt_span(f))
                } else {
                    header_span
                };
                PrefixExpr {
                    items: vec![PrefixItem::Block(Block { items: stmts, span }, span)],
                    trailing_semis: 0,
                    trailing_semi_span: None,
                    span,
                }
            };

            if let Some(r) = role {
                let idx = match role_to_index(r) {
                    Some(i) => i,
                    None => {
                        return Err(parser_error(
                            ParserDiagnosticCode::TokenUnexpected,
                            "invalid marker in this while-layout form",
                            expr.span,
                        ));
                    }
                };
                if slots[idx].is_some() {
                    return Err(parser_error(
                        ParserDiagnosticCode::TokenUnexpected,
                        "duplicate marker in while-layout block",
                        expr.span,
                    ));
                }
                slots[idx] = Some(expr);
            } else {
                while next_unfilled < expected && slots[next_unfilled].is_some() {
                    next_unfilled += 1;
                }
                if next_unfilled >= expected {
                    return Err(parser_error(
                        ParserDiagnosticCode::TokenUnexpected,
                        "too many expressions in while-layout block",
                        expr.span,
                    ));
                }
                slots[next_unfilled] = Some(expr);
                next_unfilled += 1;
            }
        }

        if slots.iter().any(|s| s.is_none()) {
            return Err(parser_error(
                ParserDiagnosticCode::TokenExpected,
                "missing expression(s) in while-layout block",
                header_span,
            ));
        }

        Ok(slots.into_iter().map(|s| s.unwrap()).collect())
    }

    fn extract_arg_layout_exprs(
        &mut self,
        block: Block,
        header_span: Span,
    ) -> Result<Vec<PrefixExpr>, Diagnostic> {
        let mut exprs: Vec<PrefixExpr> = Vec::new();
        for stmt in block.items {
            let stmt_span = self.stmt_span(&stmt);
            match self.expr_from_stmt_preserving_semicolon(stmt) {
                Some(e) => exprs.push(e),
                None => {
                    return Err(parser_error(
                        ParserDiagnosticCode::TokenUnexpected,
                        "only expressions are allowed in argument layout",
                        stmt_span,
                    ));
                }
            }
        }
        if exprs.is_empty() {
            return Err(parser_error(
                ParserDiagnosticCode::TokenExpected,
                "argument layout block must contain expressions",
                header_span,
            ));
        }
        Ok(exprs)
    }

    fn parse_match_arms(&mut self) -> Option<Vec<MatchArm>> {
        if !self.consume_if(&TokenKind::Newline) {
            let sp = self.peek_span().unwrap_or_else(Span::dummy);
            self.push_error_with_code(
                DiagnosticCode::Parser(ParserDiagnosticCode::TokenExpected),
                "expected newline after match ':'",
                sp,
            );
        }
        self.expect(&TokenKind::Indent)?;
        let mut arms = Vec::new();
        while !self.check(&TokenKind::Dedent) && !self.is_eof() {
            if self.consume_if(&TokenKind::Newline) {
                continue;
            }
            let pattern = self.parse_match_pattern()?;
            self.expect(&TokenKind::Colon)?;
            let body = self.parse_block_after_colon()?;
            let span = match &pattern {
                MatchPattern::Variant { name, .. } => name.span,
                MatchPattern::IntLiteral { span, .. }
                | MatchPattern::BoolLiteral { span, .. }
                | MatchPattern::CharLiteral { span, .. }
                | MatchPattern::Wildcard { span } => *span,
            };
            arms.push(MatchArm {
                pattern,
                body: body.clone(),
                span,
            });
        }
        self.expect(&TokenKind::Dedent)?;
        Some(arms)
    }

    fn parse_match_pattern(&mut self) -> Option<MatchPattern> {
        match self.peek_kind()? {
            TokenKind::IntLiteral(_) => {
                let tok = self.next()?;
                if let TokenKind::IntLiteral(text) = tok.kind {
                    Some(MatchPattern::IntLiteral {
                        text,
                        span: tok.span,
                    })
                } else {
                    None
                }
            }
            TokenKind::BoolLiteral(_) => {
                let tok = self.next()?;
                if let TokenKind::BoolLiteral(value) = tok.kind {
                    Some(MatchPattern::BoolLiteral {
                        value,
                        span: tok.span,
                    })
                } else {
                    None
                }
            }
            TokenKind::CharLiteral(_) => {
                let tok = self.next()?;
                if let TokenKind::CharLiteral(value) = tok.kind {
                    Some(MatchPattern::CharLiteral {
                        value,
                        span: tok.span,
                    })
                } else {
                    None
                }
            }
            TokenKind::Minus => {
                let minus_span = self.next()?.span;
                match self.peek_kind() {
                    Some(TokenKind::IntLiteral(_)) => {
                        let tok = self.next()?;
                        if let TokenKind::IntLiteral(text) = tok.kind {
                            Some(MatchPattern::IntLiteral {
                                text: alloc::format!("-{}", text),
                                span: minus_span.join(tok.span).unwrap_or(minus_span),
                            })
                        } else {
                            None
                        }
                    }
                    _ => {
                        let sp = self.peek_span().unwrap_or(minus_span);
                        self.push_error_with_code(
                            DiagnosticCode::Parser(ParserDiagnosticCode::TokenExpected),
                            "expected integer literal after '-'",
                            sp,
                        );
                        None
                    }
                }
            }
            TokenKind::Ident(ref name) if name == "_" => {
                let span = self.next()?.span;
                Some(MatchPattern::Wildcard { span })
            }
            TokenKind::Ident(_) => {
                let (vname_tok, vspan_tok) = self.expect_ident()?;
                let mut vname = vname_tok;
                let mut vspan = vspan_tok;
                while self.consume_if(&TokenKind::PathSep) {
                    let (part, pspan) = self.expect_ident()?;
                    vname.push_str("::");
                    vname.push_str(&part);
                    vspan = vspan.join(pspan).unwrap_or(vspan);
                }
                let bind = if let Some(TokenKind::Ident(_)) = self.peek_kind() {
                    let (bnm, bspan) = self.expect_binding_ident()?;
                    Some(Ident {
                        name: bnm,
                        span: bspan,
                    })
                } else {
                    None
                };
                Some(MatchPattern::Variant {
                    name: Ident {
                        name: vname,
                        span: vspan,
                    },
                    bind,
                })
            }
            _ => {
                let span = self.peek_span().unwrap_or_else(Span::dummy);
                self.push_error_with_code(
                    DiagnosticCode::Parser(ParserDiagnosticCode::TokenExpected),
                    "expected match pattern",
                    span,
                );
                None
            }
        }
    }

    fn parse_generic_params(&mut self) -> Vec<TypeParam> {
        let mut params: Vec<TypeParam> = Vec::new();
        if self.consume_if(&TokenKind::LAngle) {
            loop {
                let dot = if self.check(&TokenKind::Dot) {
                    self.next().map(|t| t.span)
                } else {
                    None
                };
                if let Some((name, span)) = self.expect_ident() {
                    if !dot.is_some_and(|d| d.file_id == span.file_id && d.end == span.start) {
                        self.push_error_with_code(
                            DiagnosticCode::Parser(ParserDiagnosticCode::TypeExprInvalid),
                            "type parameter must be written as .T",
                            span,
                        );
                    }
                    let mut bounds = Vec::new();
                    if self.consume_if(&TokenKind::Colon) {
                        if let Some(bound) = self.parse_trait_ref() {
                            bounds.push(bound);
                        } else {
                            let sp = self.peek_span().unwrap_or(span);
                            self.push_error_with_code(
                                DiagnosticCode::Parser(ParserDiagnosticCode::IdentifierExpected),
                                "expected trait name after ':'",
                                sp,
                            );
                        }
                        while self.consume_if(&TokenKind::Ampersand) {
                            if let Some(bound) = self.parse_trait_ref() {
                                bounds.push(bound);
                            } else {
                                let sp = self.peek_span().unwrap_or(span);
                                self.push_error_with_code(
                                    DiagnosticCode::Parser(
                                        ParserDiagnosticCode::IdentifierExpected,
                                    ),
                                    "expected trait name after '&'",
                                    sp,
                                );
                                break;
                            }
                        }
                    }
                    if let Some(first) = params.iter().find(|p| p.name.name == name) {
                        self.diagnostics.push(
                            parser_error(
                                ParserDiagnosticCode::TypeExprInvalid,
                                alloc::format!("type parameter `.{name}` is declared twice"),
                                span,
                            )
                            .with_secondary_label(first.name.span, Some("first declaration".into()))
                            .with_help("use the same parameter in the signature or give the second parameter a different name"),
                        );
                    }
                    params.push(TypeParam {
                        name: Ident { name, span },
                        bounds,
                    });
                } else {
                    break;
                }
                if !self.consume_if(&TokenKind::Comma) {
                    break;
                }
            }
            self.expect(&TokenKind::RAngle);
        }
        params
    }

    fn parse_path_ident(&mut self) -> Option<(String, Span)> {
        let (mut name, mut span) = self.expect_ident()?;
        while self.consume_if(&TokenKind::PathSep) {
            if let Some((seg, sspan)) = self.expect_ident() {
                name.push_str("::");
                name.push_str(&seg);
                span = span.join(sspan).unwrap_or(span);
            } else {
                break;
            }
        }
        Some((name, span))
    }

    fn parse_trait_ref(&mut self) -> Option<TraitRef> {
        let (name, span) = self.parse_path_ident()?;
        let mut args = Vec::new();
        if self.consume_if(&TokenKind::LAngle) {
            loop {
                args.push(self.parse_type_expr()?);
                if !self.consume_if(&TokenKind::Comma) {
                    break;
                }
            }
            self.expect(&TokenKind::RAngle)?;
        } else {
            let arity = self.neplg21_type_arity(&name);
            for _ in 0..arity {
                args.push(self.parse_neplg21_type_expr()?);
            }
        }
        Some(TraitRef {
            name: Ident { name, span },
            args,
        })
    }

    fn type_expr_to_trait_ref(expr: TypeExpr) -> Option<TraitRef> {
        let span = match expr.as_unspanned() {
            TypeExpr::Apply(base, _) => base.span(),
            _ => expr.span(),
        };
        match expr.into_unspanned() {
            TypeExpr::Named(name) => Some(TraitRef {
                name: Ident { name, span },
                args: Vec::new(),
            }),
            TypeExpr::Apply(base, args) => match (*base).into_unspanned() {
                TypeExpr::Named(name) => Some(TraitRef {
                    name: Ident { name, span },
                    args,
                }),
                _ => None,
            },
            _ => None,
        }
    }

    fn parse_type_expr(&mut self) -> Option<TypeExpr> {
        if self.is_neplg21_prefix_type_expr_start() {
            return self.parse_neplg21_type_expr();
        }
        let start_span = self.peek_span().unwrap_or_else(Span::dummy);
        let ty = self.parse_type_expr_internal()?;
        let end_span = self.previous_span().unwrap_or(start_span);
        let span = start_span.join(end_span).unwrap_or(start_span);
        Some(ty.with_span(span))
    }

    fn parse_type_expr_internal(&mut self) -> Option<TypeExpr> {
        match self.peek_kind()? {
            TokenKind::UnitLiteral => {
                self.next();
                Some(TypeExpr::Unit)
            }
            TokenKind::Ident(name) => {
                let name_span = self
                    .next()
                    .map(|token| token.span)
                    .unwrap_or_else(Span::dummy);
                self.require_named_ident(&name, name_span)?;
                let mut ty = match name.as_str() {
                    "i32" => TypeExpr::I32,
                    "u8" => TypeExpr::U8,
                    "f32" => TypeExpr::F32,
                    "bool" => TypeExpr::Bool,
                    "char" => TypeExpr::Char,
                    "never" => TypeExpr::Never,
                    "str" => TypeExpr::Str,
                    "Box" => {
                        self.expect(&TokenKind::LAngle)?;
                        let inner = self.parse_type_expr()?;
                        self.expect(&TokenKind::RAngle)?;
                        return Some(TypeExpr::Boxed(Box::new(inner)));
                    }
                    _ => TypeExpr::Named(name.clone()),
                };

                if self.consume_if(&TokenKind::LAngle) {
                    let base = ty.with_span(name_span);
                    let mut args = Vec::new();
                    loop {
                        args.push(self.parse_type_expr()?);
                        if self.consume_if(&TokenKind::Comma) {
                            continue;
                        }
                        break;
                    }
                    self.expect(&TokenKind::RAngle)?;
                    ty = TypeExpr::Apply(Box::new(base), args);
                } else {
                    ty = ty.with_span(name_span);
                }
                Some(ty)
            }
            TokenKind::Dot => self.parse_type_label(),
            TokenKind::LParen => {
                let lp_span = self.next().unwrap().span;
                // Empty parens: could be unit type or zero-arg function params.
                if self.check(&TokenKind::RParen) {
                    let _ = self.next();
                    if let Some(TokenKind::Arrow(eff)) = self.peek_kind() {
                        // zero-arg function type
                        let eff_copy = eff;
                        self.next();
                        let result = self.parse_type_expr()?;
                        Some(TypeExpr::Function {
                            params: Vec::new(),
                            result: Box::new(result),
                            effect: eff_copy,
                        })
                    } else {
                        // treat as unit type
                        Some(TypeExpr::Unit)
                    }
                } else {
                    let mut params = Vec::new();
                    let mut saw_comma = false;
                    loop {
                        let ty = self.parse_type_expr()?;
                        params.push(ty);
                        if self.consume_if(&TokenKind::Comma) {
                            saw_comma = true;
                            continue;
                        }
                        break;
                    }
                    self.expect(&TokenKind::RParen)?;
                    if let Some(TokenKind::Arrow(eff)) = self.peek_kind() {
                        let eff_copy = eff;
                        self.next();
                        let result = self.parse_type_expr()?;
                        Some(TypeExpr::Function {
                            params,
                            result: Box::new(result),
                            effect: eff_copy,
                        })
                    } else if saw_comma || params.len() > 1 {
                        self.push_error_with_code(
                            DiagnosticCode::Parser(ParserDiagnosticCode::TokenUnexpected),
                            "legacy tuple type '(T1, T2, ...)' is removed; use inferred tuple type from 'Tuple:' value",
                            lp_span,
                        );
                        // Keep Tuple node for parser recovery so downstream can continue analysis.
                        Some(TypeExpr::Tuple(params))
                    } else {
                        params.into_iter().next()
                    }
                }
            }
            TokenKind::Ampersand => {
                let _ = self.next();
                let is_mut = self.consume_if(&TokenKind::KwMut);
                let inner = self.parse_type_expr()?;
                Some(TypeExpr::Reference(Box::new(inner), is_mut))
            }
            _ => {
                let span = self.peek_span().unwrap_or_else(Span::dummy);
                self.push_error_with_code(
                    DiagnosticCode::Parser(ParserDiagnosticCode::TypeExprInvalid),
                    "invalid type expression",
                    span,
                );
                self.next();
                None
            }
        }
    }

    // ------------------------------------------------------------------
    // helpers
    // ------------------------------------------------------------------

    fn parse_let_modifiers(&mut self, let_span: Span) -> (bool, bool) {
        let mut is_mut = false;
        let mut no_shadow = false;
        loop {
            if self.consume_if(&TokenKind::KwMut) {
                is_mut = true;
                continue;
            }
            if self.consume_if(&TokenKind::KwNoShadow) {
                no_shadow = true;
                continue;
            }
            break;
        }
        if is_mut && no_shadow {
            self.push_error_with_code(
                DiagnosticCode::Parser(ParserDiagnosticCode::TokenUnexpected),
                "noshadow cannot be used with let mut",
                let_span,
            );
        }
        (is_mut, no_shadow)
    }

    fn parse_ident_symbol_item(
        &mut self,
        current_items: &[PrefixItem],
        allow_path_sep: bool,
        allow_dot: bool,
    ) -> Option<PrefixItem> {
        let at_span = if self.check(&TokenKind::At) {
            Some(self.next().unwrap().span)
        } else {
            None
        };
        let tok = self.next()?;
        let name = if let TokenKind::Ident(n) = tok.kind {
            n
        } else {
            let sp = at_span.unwrap_or(tok.span);
            self.push_error_with_code(
                DiagnosticCode::Parser(ParserDiagnosticCode::IdentifierExpected),
                "expected identifier after '@'",
                sp,
            );
            return None;
        };

        self.require_named_ident(&name, tok.span)?;
        let mut full = name;
        let mut end_span = tok.span;

        let mut type_args = Vec::new();
        loop {
            if allow_path_sep && self.check(&TokenKind::PathSep) {
                self.next();
                if let Some(TokenKind::Ident(_)) = self.peek_kind() {
                    let tok2 = self.next().unwrap();
                    let n2 = if let TokenKind::Ident(n) = tok2.kind {
                        n
                    } else {
                        unreachable!()
                    };
                    self.require_named_ident(&n2, tok2.span)?;
                    full.push_str("::");
                    full.push_str(&n2);
                    end_span = end_span.join(tok2.span).unwrap_or(tok2.span);
                    continue;
                }
                break;
            }

            if allow_dot && self.check(&TokenKind::Dot) {
                let dot_span = self.next().unwrap().span;
                if let Some((field, fspan)) = self.expect_ident() {
                    full.push('.');
                    full.push_str(&field);
                    end_span = end_span.join(fspan).unwrap_or(end_span);
                    continue;
                }
                if let Some(TokenKind::IntLiteral(v)) = self.peek_kind() {
                    let idx_text = v.clone();
                    let idx_tok = self.next().unwrap();
                    self.push_error_with_code(
                        DiagnosticCode::Parser(ParserDiagnosticCode::TokenUnexpected),
                        alloc::format!(
                            "legacy tuple field access '.{}' is removed; use 'get <tuple> {}'",
                            idx_text,
                            idx_text
                        ),
                        dot_span.join(idx_tok.span).unwrap_or(dot_span),
                    );
                    break;
                }
                break;
            }

            // `ident<...>` 形式のみを型引数として解釈し、曖昧な場合は巻き戻す。
            if self.check(&TokenKind::LAngle) {
                let next_span = self.peek_span().unwrap_or(end_span);
                if next_span.file_id == end_span.file_id && next_span.start == end_span.end {
                    let saved = self.pos;
                    let saved_diags = self.diagnostics.len();
                    self.next(); // consume <

                    let mut ok = true;
                    let mut temp_args = Vec::new();
                    loop {
                        if let Some(ty) = self.parse_type_expr() {
                            temp_args.push(ty);
                        } else {
                            ok = false;
                            break;
                        }
                        if self.consume_if(&TokenKind::Comma) {
                            continue;
                        }
                        break;
                    }

                    if ok && self.consume_if(&TokenKind::RAngle) {
                        type_args.extend(temp_args);
                        continue;
                    } else {
                        self.pos = saved;
                        self.diagnostics.truncate(saved_diags);
                    }
                }
            }

            // NEPLg2.1 removes ordinary postfix generic calls, but layout queries are
            // type-space queries whose result is always an i32.  The `%T` marker here is
            // therefore parsed as compiler-owned explicit type metadata for the layout
            // query, not as value-level type ascription or partial application syntax.
            if type_args.is_empty()
                && Self::is_neplg21_type_only_layout_query_name(&full)
                && self.check(&TokenKind::Percent)
            {
                self.next();
                let ty = self.parse_neplg21_type_expr()?;
                type_args.push(ty);
                end_span = end_span
                    .join(self.previous_span().unwrap_or(end_span))
                    .unwrap_or(end_span);
                continue;
            }
            break;
        }

        if Self::is_reserved_layout_word(&full)
            && !Self::is_allowed_layout_marker_usage(current_items, &full)
        {
            self.push_error_with_code(
                DiagnosticCode::Parser(ParserDiagnosticCode::IdentifierReservedKeyword),
                alloc::format!(
                    "'{}' is a reserved keyword and cannot be used as an identifier",
                    full
                ),
                end_span,
            );
        }

        Some(PrefixItem::Symbol(Symbol::Ident(
            Ident {
                name: full,
                span: end_span,
            },
            type_args,
            at_span.is_some(),
        )))
    }

    fn is_reserved_layout_word(name: &str) -> bool {
        matches!(name, "cond" | "then" | "else" | "do")
    }

    fn is_neplg21_type_only_layout_query_name(name: &str) -> bool {
        matches!(member_tail(name), "size_of" | "align_of")
    }

    fn is_allowed_layout_marker_usage(current_items: &[PrefixItem], name: &str) -> bool {
        if current_items.is_empty() {
            return matches!(name, "cond" | "then" | "else" | "do");
        }
        let has_if = current_items
            .iter()
            .any(|it| matches!(it, PrefixItem::Symbol(Symbol::If(_))));
        if has_if && matches!(name, "cond" | "then" | "else") {
            return true;
        }
        let has_while = current_items
            .iter()
            .any(|it| matches!(it, PrefixItem::Symbol(Symbol::While(_))));
        has_while && matches!(name, "cond" | "do")
    }

    fn expect(&mut self, kind: &TokenKind) -> Option<()> {
        if self.consume_if(kind) {
            Some(())
        } else {
            let (span, found) = if let Some(tok) = self.peek() {
                (tok.span, alloc::format!("{:?}", tok.kind))
            } else {
                (Span::dummy(), "EOF".to_string())
            };
            self.push_error_with_code(
                DiagnosticCode::Parser(
                    crate::diagnostic_codes::ParserDiagnosticCode::TokenExpected,
                ),
                alloc::format!("expected {:?}, found {}", kind, found),
                span,
            );
            None
        }
    }

    /// A label is a single spelling (`.T`). In `%Vec . make 1` the space
    /// ends the type and `make` starts the expression.
    fn parse_type_label(&mut self) -> Option<TypeExpr> {
        let dot = self.next()?.span;
        if self.peek().is_some_and(|t| {
            matches!(t.kind, TokenKind::Ident(_))
                && t.span.file_id == dot.file_id
                && t.span.start == dot.end
        }) {
            let (name, end) = self.expect_ident()?;
            Some(TypeExpr::Label(Some(name)).with_span(dot.join(end).unwrap_or(dot)))
        } else {
            Some(TypeExpr::Label(None).with_span(dot))
        }
    }

    /// A variable pattern can accept a value without introducing a name.
    fn expect_binding_ident(&mut self) -> Option<(String, Span)> {
        if matches!(self.peek_kind(), Some(TokenKind::Ident(name)) if name == "_") {
            return Some((String::from("_"), self.next()?.span));
        }
        self.expect_ident()
    }

    fn require_named_ident(&mut self, name: &str, span: Span) -> Option<()> {
        if name == "_" {
            self.push_error_with_code(
                DiagnosticCode::Parser(ParserDiagnosticCode::IdentifierReservedKeyword),
                "`_` binds no name. Use a named variable to refer to a value, or `.` to infer a type",
                span,
            );
            return None;
        }
        Some(())
    }

    fn expect_ident(&mut self) -> Option<(String, Span)> {
        match self.peek_kind() {
            Some(TokenKind::Ident(_)) => {
                let tok = self.next().unwrap();
                if let TokenKind::Ident(n) = tok.kind {
                    self.require_named_ident(&n, tok.span)?;
                    if Self::is_reserved_layout_word(&n) {
                        self.push_error_with_code(
                            DiagnosticCode::Parser(ParserDiagnosticCode::IdentifierReservedKeyword),
                            alloc::format!(
                                "'{}' is a reserved keyword and cannot be used as an identifier",
                                n
                            ),
                            tok.span,
                        );
                        return None;
                    }
                    Some((n, tok.span))
                } else {
                    None
                }
            }
            Some(k) => {
                if let Some(kw) = Self::reserved_keyword_token_name(&k) {
                    let tok = self.next().unwrap();
                    self.push_error_with_code(
                        DiagnosticCode::Parser(ParserDiagnosticCode::IdentifierReservedKeyword),
                        alloc::format!(
                            "'{}' is a reserved keyword and cannot be used as an identifier",
                            kw
                        ),
                        tok.span,
                    );
                    return None;
                }
                let span = self.peek_span().unwrap_or_else(Span::dummy);
                self.push_error_with_code(
                    DiagnosticCode::Parser(ParserDiagnosticCode::IdentifierExpected),
                    "expected identifier",
                    span,
                );
                None
            }
            None => {
                let span = self.peek_span().unwrap_or_else(Span::dummy);
                self.push_error_with_code(
                    DiagnosticCode::Parser(ParserDiagnosticCode::IdentifierExpected),
                    "expected identifier",
                    span,
                );
                None
            }
        }
    }

    fn reserved_keyword_token_name(kind: &TokenKind) -> Option<&'static str> {
        match kind {
            TokenKind::KwFn => Some("fn"),
            TokenKind::KwLet => Some("let"),
            TokenKind::KwMut => Some("mut"),
            TokenKind::KwNoShadow => Some("noshadow"),
            TokenKind::KwSet => Some("set"),
            TokenKind::KwIf => Some("if"),
            TokenKind::KwWhile => Some("while"),
            TokenKind::KwCond => Some("cond"),
            TokenKind::KwThen => Some("then"),
            TokenKind::KwElse => Some("else"),
            TokenKind::KwDo => Some("do"),
            TokenKind::KwStruct => Some("struct"),
            TokenKind::KwEnum => Some("enum"),
            TokenKind::KwMatch => Some("match"),
            TokenKind::KwTrait => Some("trait"),
            TokenKind::KwImpl => Some("impl"),
            TokenKind::KwFor => Some("for"),
            TokenKind::KwPub => Some("pub"),
            TokenKind::KwBlock => Some("block"),
            TokenKind::KwTuple => Some("Tuple"),
            TokenKind::KwMlstr => Some("mlstr"),
            TokenKind::UnitLiteral => Some("unit"),
            TokenKind::VoidMarker => Some("void"),
            _ => None,
        }
    }

    fn consume_if(&mut self, kind: &TokenKind) -> bool {
        if self.check(kind) {
            self.next();
            true
        } else {
            false
        }
    }

    fn check(&self, kind: &TokenKind) -> bool {
        matches!(self.peek_kind(), Some(k) if token_kind_eq(&k, kind))
    }

    fn peek_kind(&self) -> Option<TokenKind> {
        self.tokens.get(self.pos).map(|t| t.kind.clone())
    }

    fn peek_span(&self) -> Option<Span> {
        self.tokens.get(self.pos).map(|t| t.span)
    }

    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    fn previous_span(&self) -> Option<Span> {
        self.pos
            .checked_sub(1)
            .and_then(|idx| self.tokens.get(idx))
            .map(|tok| tok.span)
    }

    fn next(&mut self) -> Option<Token> {
        if self.pos < self.tokens.len() {
            let t = self.tokens[self.pos].clone();
            self.pos += 1;
            Some(t)
        } else {
            None
        }
    }

    fn is_eof(&self) -> bool {
        self.peek_kind()
            .map_or(true, |k| matches!(k, TokenKind::Eof))
    }

    fn is_end(&self, end: &TokenEnd) -> bool {
        match end {
            TokenEnd::Eof => self.is_eof(),
            TokenEnd::Dedent => self
                .peek_kind()
                .map_or(true, |k| matches!(k, TokenKind::Dedent | TokenKind::Eof)),
            TokenEnd::Line => {
                if self.is_pipe_continuation() {
                    false
                } else {
                    self.peek_kind().map_or(true, |k| {
                        matches!(k, TokenKind::Newline | TokenKind::Dedent | TokenKind::Eof)
                    })
                }
            }
        }
    }

    fn is_pipe_continuation(&self) -> bool {
        if self.peek_kind() == Some(TokenKind::Newline) {
            if let Some(tok) = self.tokens.get(self.pos + 1) {
                return matches!(tok.kind, TokenKind::Pipe);
            }
        }
        false
    }

    fn parse_single_line_block(&mut self, span: Span) -> Option<Block> {
        self.single_line_block_depth += 1;
        let out = (|| {
            let mut items = Vec::new();
            while !self.is_end(&TokenEnd::Line) {
                while self.consume_if(&TokenKind::Semicolon) {} // Skip empty statements/leading semicolons
                if self.is_end(&TokenEnd::Line) {
                    break;
                }

                if matches!(
                    self.peek_kind(),
                    Some(
                        TokenKind::IntLiteral(_)
                            | TokenKind::FloatLiteral(_)
                            | TokenKind::BoolLiteral(_)
                            | TokenKind::UnitLiteral
                            | TokenKind::CharLiteral(_)
                            | TokenKind::StringLiteral(_)
                    )
                ) {
                    let next_kind = self.peek_kind_at(1);
                    let should_stop_after_literal = matches!(
                        next_kind,
                        Some(TokenKind::KwBlock)
                            | Some(TokenKind::KwIf)
                            | Some(TokenKind::KwWhile)
                            | Some(TokenKind::KwCond)
                            | Some(TokenKind::KwThen)
                            | Some(TokenKind::KwElse)
                            | Some(TokenKind::KwDo)
                            | Some(TokenKind::KwMatch)
                            | Some(TokenKind::At)
                            | Some(TokenKind::Ident(_))
                            | Some(TokenKind::LParen)
                    );
                    if should_stop_after_literal {
                        let tok = self.next().unwrap();
                        let lit = match tok.kind {
                            TokenKind::IntLiteral(v) => Literal::Int(v),
                            TokenKind::FloatLiteral(v) => Literal::Float(v),
                            TokenKind::BoolLiteral(b) => Literal::Bool(b),
                            TokenKind::CharLiteral(c) => Literal::Char(c),
                            TokenKind::StringLiteral(s) => Literal::Str(s),
                            TokenKind::UnitLiteral => Literal::Unit,
                            _ => unreachable!(),
                        };
                        items.push(Stmt::Expr(PrefixExpr {
                            items: vec![PrefixItem::Literal(lit, tok.span)],
                            trailing_semis: 0,
                            trailing_semi_span: None,
                            span: tok.span,
                        }));
                        break;
                    }
                }

                if let Some(expr) = self.parse_prefix_expr() {
                    if expr.trailing_semis > 0 {
                        items.push(Stmt::ExprSemi(expr.clone(), expr.trailing_semi_span));
                    } else {
                        items.push(Stmt::Expr(expr));
                    }
                } else {
                    break;
                }
            }
            let end_span = self.peek_span().unwrap_or(span);
            Some(Block {
                items,
                span: span.join(end_span).unwrap_or(span),
            })
        })();
        self.single_line_block_depth = self.single_line_block_depth.saturating_sub(1);
        out
    }

    fn parse_single_line_block_until_tuple_delim(&mut self, span: Span) -> Option<Block> {
        self.single_line_block_depth += 1;
        let out = (|| {
            let mut items = Vec::new();
            while !self.is_end(&TokenEnd::Line)
                && !matches!(self.peek_kind(), Some(TokenKind::Comma | TokenKind::RParen))
            {
                while self.consume_if(&TokenKind::Semicolon) {}
                if self.is_end(&TokenEnd::Line)
                    || matches!(self.peek_kind(), Some(TokenKind::Comma | TokenKind::RParen))
                {
                    break;
                }

                if let Some(expr) = self.parse_prefix_expr_until_tuple_delim() {
                    if expr.trailing_semis > 0 {
                        items.push(Stmt::ExprSemi(expr.clone(), expr.trailing_semi_span));
                    } else {
                        items.push(Stmt::Expr(expr));
                    }
                } else {
                    break;
                }
            }
            let end_span = self.peek_span().unwrap_or(span);
            Some(Block {
                items,
                span: span.join(end_span).unwrap_or(span),
            })
        })();
        self.single_line_block_depth = self.single_line_block_depth.saturating_sub(1);
        out
    }

    fn parse_mlstr_layout(&mut self, span: Span) -> Option<String> {
        let mut text = String::new();
        let mut first = true;
        let mut saw_mlstr_line = false;

        // `mlstr:` の直後に空行が続く書き方は許容するが、本文行は `##:` 必須。
        while self.consume_if(&TokenKind::Newline) {}

        self.expect(&TokenKind::Indent)?;

        while !self.is_end(&TokenEnd::Dedent) {
            match self.peek_kind() {
                Some(TokenKind::MlstrLine(_)) => {
                    if let Some(Token {
                        kind: TokenKind::MlstrLine(line),
                        ..
                    }) = self.next()
                    {
                        if !first {
                            text.push('\n');
                        }
                        text.push_str(&line);
                        first = false;
                        saw_mlstr_line = true;
                    }
                    self.consume_if(&TokenKind::Newline);
                }
                Some(TokenKind::Newline) => {
                    let err_span = self.next().map(|t| t.span).unwrap_or(span);
                    self.push_error_with_code(
                        DiagnosticCode::Parser(ParserDiagnosticCode::TokenUnexpected),
                        "mlstr lines must start with '##:'",
                        err_span,
                    );
                }
                Some(TokenKind::Dedent) | Some(TokenKind::Eof) => break,
                Some(_) => {
                    let err_span = self.peek_span().unwrap_or(span);
                    self.push_error_with_code(
                        DiagnosticCode::Parser(ParserDiagnosticCode::TokenUnexpected),
                        "mlstr lines must start with '##:'",
                        err_span,
                    );
                    while let Some(kind) = self.peek_kind() {
                        if matches!(
                            kind,
                            TokenKind::Newline | TokenKind::Dedent | TokenKind::Eof
                        ) {
                            break;
                        }
                        self.next();
                    }
                    self.consume_if(&TokenKind::Newline);
                }
                None => break,
            }
        }
        self.consume_if(&TokenKind::Dedent);
        if !saw_mlstr_line {
            self.push_error_with_code(
                DiagnosticCode::Parser(ParserDiagnosticCode::TokenExpected),
                "mlstr requires at least one '##:' line",
                span,
            );
        }
        Some(text)
    }

    fn item_span(&self, item: &PrefixItem) -> Span {
        match item {
            PrefixItem::Literal(_, sp) => *sp,
            PrefixItem::Symbol(Symbol::Ident(id, _, _)) => id.span,
            PrefixItem::Symbol(Symbol::Let { name, .. }) => name.span,
            PrefixItem::Symbol(Symbol::Set { name }) => name.span,
            PrefixItem::Symbol(Symbol::If(sp)) => *sp,
            PrefixItem::Symbol(Symbol::While(sp)) => *sp,
            PrefixItem::Symbol(Symbol::AddrOf { span, .. }) => *span,
            PrefixItem::Symbol(Symbol::Deref(sp)) => *sp,
            PrefixItem::TypeAnnotation(_, sp) => *sp,
            PrefixItem::Block(_, sp) => *sp,
            PrefixItem::Match(_, sp) => *sp,
            PrefixItem::Pipe(sp) => *sp,
            PrefixItem::Tuple(_, sp) => *sp,
            PrefixItem::Group(_, sp) => *sp,
            PrefixItem::Intrinsic(_, sp) => *sp,
        }
    }

    fn stmt_span(&self, stmt: &Stmt) -> Span {
        match stmt {
            Stmt::Directive(d) => match d {
                Directive::Entry { name } => name.span,
                Directive::Target { span, .. } => *span,
                Directive::Import { span, .. } => *span,
                Directive::Use { span, .. } => *span,
                Directive::IfTarget { span, .. } => *span,
                Directive::IfProfile { span, .. } => *span,
                Directive::Test { span } | Directive::DependencyTest { span } => *span,
                Directive::IndentWidth { span, .. } => *span,
                Directive::Extern { span, .. } => *span,
                Directive::Include { span, .. } => *span,
                Directive::Prelude { span, .. } => *span,
                Directive::NoPrelude { span } => *span,
            },
            Stmt::FnDef(f) => f.name.span,
            Stmt::FnAlias(a) => a.name.span,
            Stmt::StructDef(s) => s.name.span,
            Stmt::EnumDef(e) => e.name.span,
            Stmt::Wasm(w) => w.span,
            Stmt::LlvmIr(l) => l.span,
            Stmt::Expr(e) => e.span,
            Stmt::ExprSemi(e, _) => e.span,
            Stmt::Trait(t) => t.span,
            Stmt::Impl(i) => i.span,
        }
    }
}

#[derive(Clone, Copy)]
enum TokenEnd {
    Eof,
    Dedent,
    Line,
}

fn token_kind_eq(a: &TokenKind, b: &TokenKind) -> bool {
    use TokenKind::*;
    match (a, b) {
        (Arrow(e1), Arrow(e2)) => e1 == e2,
        (DirIndentWidth(x), DirIndentWidth(y)) => x == y,
        (DirInclude(_), DirInclude(_)) => true,
        (DirExtern { .. }, DirExtern { .. }) => true,
        (DirTarget(_), DirTarget(_)) => true,
        (MlstrLine(_), MlstrLine(_)) => true,
        (LlvmIrText(_), LlvmIrText(_)) => true,
        _ => core::mem::discriminant(a) == core::mem::discriminant(b),
    }
}
