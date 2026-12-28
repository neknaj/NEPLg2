use alloc::string::String;

use crate::ast::Effect;
use crate::hir::selected_definitions::SelectedDefinitions;
use crate::hir::{FuncRef, HirBody, HirExpr, HirFunction};
use crate::types::{TypeCtx, TypeId};

use super::model::ResourceScalar;
use super::scalar_primitive::{BooleanPrimitive, I32ArithmeticPrimitive, I32ComparisonPrimitive};

pub(super) struct ScalarDefinitions<'a>(SelectedDefinitions<'a, ResourceScalar>);

impl<'a> ScalarDefinitions<'a> {
    pub(super) fn new(functions: &SelectedDefinitions<'a>, types: &TypeCtx) -> Self {
        Self(functions.classify(|function| definition_operation(function, types)))
    }

    pub(super) fn operation(
        &self,
        callee: &FuncRef,
        args: &[HirExpr],
        result: TypeId,
        types: &TypeCtx,
    ) -> Option<ResourceScalar> {
        let [left, right] = args else { return None };
        let (function, operation) = self.0.lookup(callee)?;
        let input = types.resolve_id(function.params[0].ty);
        (types.resolve_id(left.ty) == input
            && types.resolve_id(right.ty) == input
            && types.resolve_id(result) == types.resolve_id(function.result))
        .then_some(operation)
    }

    pub(super) fn arithmetic(
        &self,
        callee: &FuncRef,
        args: &[HirExpr],
        result: TypeId,
        types: &TypeCtx,
    ) -> Option<I32ArithmeticPrimitive> {
        self.operation(callee, args, result, types)?.arithmetic()
    }
}

fn definition_operation(function: &HirFunction, types: &TypeCtx) -> Option<ResourceScalar> {
    let [left, right] = function.params.as_slice() else {
        return None;
    };
    if function.effect != Effect::Pure || function.raw_memory_op.is_some() {
        return None;
    }
    let input = types.resolve_id(left.ty);
    let result = types.resolve_id(function.result);
    if input != types.resolve_id(right.ty) || (input != types.i32() && input != types.bool()) {
        return None;
    }
    let op = match &function.body {
        HirBody::Wasm(body) => wasm_operation(&body.lines, &left.name, &right.name)?,
        HirBody::LlvmIr(body) => llvm_operation(&body.lines, &function.origin_name)?,
        HirBody::Block(_) => return None,
    };
    let signature = match op {
        ResourceScalar::Arithmetic(_) => (types.i32(), types.i32()),
        ResourceScalar::Comparison(_) => (types.i32(), types.bool()),
        ResourceScalar::Boolean(_) => (types.bool(), types.bool()),
    };
    ((input, result) == signature).then_some(op)
}

fn body_lines(lines: &[String]) -> impl Iterator<Item = &str> {
    lines.iter().map(|line| line.trim()).filter(|line| !line.is_empty())
}

/// 仮引数を宣言順に一度ずつ読み出し、二項演算の結果をそのまま返す本体に限る。
fn wasm_operation(lines: &[String], left: &str, right: &str) -> Option<ResourceScalar> {
    use wasm_encoder::Instruction;

    if left == right {
        return None;
    }
    let mut count = 0;
    let mut operation = None;
    for line in body_lines(lines) {
        let instructions = crate::wasm_shared::parse_wasm_line_with_lookup(line, |name| {
            if name == left {
                Some(0)
            } else if name == right {
                Some(1)
            } else {
                None
            }
        })
        .ok()?;
        for instruction in instructions {
            match (count, instruction) {
                (0, Instruction::LocalGet(0)) | (1, Instruction::LocalGet(1)) => {}
                (2, instruction) => {
                    operation = Some(match instruction {
                        Instruction::I32Add => ResourceScalar::Arithmetic(I32ArithmeticPrimitive::Add),
                        Instruction::I32Sub => ResourceScalar::Arithmetic(I32ArithmeticPrimitive::Sub),
                        Instruction::I32Mul => ResourceScalar::Arithmetic(I32ArithmeticPrimitive::Mul),
                        Instruction::I32Eq => ResourceScalar::Comparison(I32ComparisonPrimitive::Eq),
                        Instruction::I32Ne => ResourceScalar::Comparison(I32ComparisonPrimitive::Ne),
                        Instruction::I32LtS => ResourceScalar::Comparison(I32ComparisonPrimitive::Lt),
                        Instruction::I32LeS => ResourceScalar::Comparison(I32ComparisonPrimitive::Le),
                        Instruction::I32GtS => ResourceScalar::Comparison(I32ComparisonPrimitive::Gt),
                        Instruction::I32GeS => ResourceScalar::Comparison(I32ComparisonPrimitive::Ge),
                        Instruction::I32And => ResourceScalar::Boolean(BooleanPrimitive::And),
                        Instruction::I32Or => ResourceScalar::Boolean(BooleanPrimitive::Or),
                        _ => return None,
                    });
                }
                _ => return None,
            }
            count += 1;
        }
    }
    operation
}

/// LLVM の局所名は仮引数と SSA の定義・使用を対応させるためにだけ用いる。
fn local_name(token: &str) -> Option<&str> {
    let name = token.strip_prefix('%')?;
    (!name.is_empty()
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-')))
    .then_some(name)
}

fn assignment(line: &str) -> Option<(&str, &str)> {
    let (name, expression) = line.split_once(" = ")?;
    Some((local_name(name)?, expression))
}

/// 単一の基本ブロックで、両引数を直接使う式だけを認定する。
/// 比較結果は i1 から i32 へのゼロ拡張を経て戻り値に到達する。
fn llvm_operation(lines: &[String], origin: &str) -> Option<ResourceScalar> {
    let mut body = body_lines(lines);
    let header = body.next()?.strip_prefix("define i32 @")?;
    let (name, signature) = header.split_once('(')?;
    if name != origin || body.next()? != "entry:" {
        return None;
    }
    let (first, second) = signature.strip_suffix(") {")?.split_once(", ")?;
    let left = local_name(first.strip_prefix("i32 ")?)?;
    let right = local_name(second.strip_prefix("i32 ")?)?;
    let (value, expression) = assignment(body.next()?)?;
    if left == right || value == left || value == right {
        return None;
    }
    let (opcode, operands) = expression.split_once(" i32 ")?;
    let (a, b) = operands.split_once(", ")?;
    if local_name(a)? != left || local_name(b)? != right {
        return None;
    }
    let operation = if let Some(predicate) = opcode.strip_prefix("icmp ") {
        ResourceScalar::Comparison(I32ComparisonPrimitive::from_llvm_predicate(predicate)?)
    } else if let Some(arithmetic) = I32ArithmeticPrimitive::from_llvm_opcode(opcode) {
        ResourceScalar::Arithmetic(arithmetic)
    } else {
        ResourceScalar::Boolean(BooleanPrimitive::from_llvm_opcode(opcode)?)
    };
    let returned = if matches!(operation, ResourceScalar::Comparison(_)) {
        let (extended, cast) = assignment(body.next()?)?;
        let source = cast.strip_prefix("zext i1 ")?.strip_suffix(" to i32")?;
        if local_name(source)? != value || [left, right, value].contains(&extended) {
            return None;
        }
        extended
    } else {
        value
    };
    (local_name(body.next()?.strip_prefix("ret i32 ")?)? == returned
        && body.next()? == "}"
        && body.next().is_none())
    .then_some(operation)
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec::Vec;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(String::from).collect()
    }

    #[test]
    fn wasm_requires_ordered_arguments_and_exactly_one_result_instruction() {
        let classify = |text: &str| wasm_operation(&lines(text), "first", "second");
        let subtraction = Some(ResourceScalar::Arithmetic(I32ArithmeticPrimitive::Sub));
        assert_eq!(classify("local.get $first\nlocal.get $second\ni32.sub"), subtraction);
        assert_eq!(classify("local.get 0\nlocal.get 1\ni32.sub"), subtraction);
        for body in [
            "local.get $second\nlocal.get $first\ni32.sub",
            "local.get $first\nlocal.get $first\ni32.add",
            "local.get 0\nlocal.get 1\ni32.lt_u",
            "local.get 0\nlocal.get 1\ni32.sub\ndrop\ni32.const 1",
            "local.get 0\nlocal.get 1\n;; i32.add",
            "local.get 0\nlocal.get 1",
        ] {
            assert_eq!(classify(body), None, "{body}");
        }
    }

    #[test]
    fn llvm_requires_the_selected_definition_and_returned_ssa_value() {
        let compare = "define i32 @test(i32 %x, i32 %y) {\nentry:\n\
            %bit = icmp slt i32 %x, %y\n%out = zext i1 %bit to i32\nret i32 %out\n}";
        assert_eq!(
            llvm_operation(&lines(compare), "test"),
            Some(ResourceScalar::Comparison(I32ComparisonPrimitive::Lt)),
        );
        for body in [
            compare.replace("@test", "@other"),
            compare.replace("%x, %y", "%y, %x"),
            compare.replace("icmp slt", "icmp ult"),
            compare.replace("zext", "sext"),
            compare.replace("i1 %bit", "i1 %another"),
            compare.replace("ret i32 %out", "ret i32 %x"),
            compare.replace("ret i32 %out", "call void @tick()\nret i32 %out"),
            compare.replace("ret i32 %out", "ret i32 %out\nret i32 %x"),
        ] {
            assert_eq!(llvm_operation(&lines(&body), "test"), None, "{body}");
        }
        let sum = "define i32 @other(i32 %x, i32 %y) {\nentry:\n\
            %sum = add i32 %x, %y\nret i32 %sum\n}";
        assert_eq!(
            llvm_operation(&lines(sum), "other"),
            Some(ResourceScalar::Arithmetic(I32ArithmeticPrimitive::Add)),
        );
        assert_eq!(
            llvm_operation(&lines(&sum.replace("add i32", "add nsw i32")), "other"),
            None,
        );
    }
}
