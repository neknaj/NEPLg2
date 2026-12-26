//! WASI コマンドの起動と、ホストから直接呼び出す main の返り値を区別する。

use super::*;

/// WASI Preview 1 の _start は引数を取らず、値を返さない。
/// NEPL の i32 だけを終了コードとして扱い、同じ表現のポインタや真偽値は渡さない。
pub(super) enum CommandResult {
    Exit(u32),
    Discard,
}

pub(super) fn prepare(
    ctx: &TypeCtx,
    module: &HirModule,
    target: CompileTarget,
    functions: &[FuncLower<'_>],
    imports: &mut Vec<ImportLower>,
) -> Result<Option<CommandResult>, Vec<Diagnostic>> {
    if !matches!(target, CompileTarget::Wasi | CompileTarget::Wasix) {
        return Ok(None);
    }
    let Some(entry) = functions
        .iter()
        .find(|f| Some(&f.name) == module.entry.as_ref())
    else {
        return Ok(None);
    };
    let FuncBodyLower::User(function) = entry.body;
    if !entry.params.is_empty() {
        return Err(vec![codegen_error(
            "a WASI command starts without arguments, but the entry function requires arguments",
            function.span,
            DiagnosticCode::Backend(crate::diagnostic_codes::BackendDiagnosticCode::Wasm(
                crate::diagnostic_codes::WasmDiagnosticCode::FunctionSignatureUnsupported,
            )),
        )
        .with_help("declare the entry function with a void parameter and read command-line arguments through the standard library")]);
    }
    if entry.results.is_empty() {
        return Ok(None);
    }
    if ctx.resolve_id(function.result) != ctx.i32() {
        return Ok(Some(CommandResult::Discard));
    }

    const WASI: &str = "wasi_snapshot_preview1";
    const EXIT: &str = "proc_exit";
    let index = if let Some((idx, import)) = imports
        .iter()
        .enumerate()
        .find(|(_, import)| import.module == WASI && import.field == EXIT)
    {
        if import.params != [ValType::I32] || !import.results.is_empty() {
            return Err(vec![codegen_error(
                "wasi_snapshot_preview1.proc_exit requires one i32 argument and returns unit",
                module.externs[idx].span,
                DiagnosticCode::Backend(crate::diagnostic_codes::BackendDiagnosticCode::Wasm(
                    crate::diagnostic_codes::WasmDiagnosticCode::ExternSignatureUnsupported,
                )),
            )]);
        }
        idx
    } else {
        let idx = imports.len();
        // NEPL の識別子に含まれない文字を使い、利用側の局所名と区別する。
        imports.push(ImportLower::function(
            String::from(WASI),
            String::from(EXIT),
            String::from("\0wasi.proc_exit"),
            vec![ValType::I32],
            Vec::new(),
        ));
        idx
    };
    Ok(Some(CommandResult::Exit(index as u32)))
}

impl CommandResult {
    pub(super) fn wrapper(self, main: u32) -> Function {
        match self {
            Self::Exit(exit) => {
                let mut body = Function::new([(1, ValType::I32)]);
                body.instruction(&Instruction::Call(main));
                body.instruction(&Instruction::LocalTee(0));
                body.instruction(&Instruction::If(wasm_encoder::BlockType::Empty));
                body.instruction(&Instruction::LocalGet(0));
                body.instruction(&Instruction::Call(exit));
                body.instruction(&Instruction::Unreachable);
                body.instruction(&Instruction::End);
                body.instruction(&Instruction::End);
                body
            }
            Self::Discard => {
                let mut body = Function::new([]);
                body.instruction(&Instruction::Call(main));
                body.instruction(&Instruction::Drop);
                body.instruction(&Instruction::End);
                body
            }
        }
    }
}
