//! 所有領域を渡さない純粋な関数値の呼び出し。
//! 所有者、借用、ポインタを入力にも結果にも含まない場合に限り、
//! 呼び出しの前後で独立な所有領域の初期化範囲を検査する。

use crate::ast::Effect;
use crate::resource::model::{EffectOp, ResourceOp};
use crate::types::{TypeCtx, TypeId, TypeKind};

fn scalar(types: &TypeCtx, ty: TypeId) -> bool {
    if !types.is_copy(ty) {
        return false;
    }
    match types.get_ref(types.resolve_named_type_id(types.resolve_id(ty))) {
        TypeKind::Unit | TypeKind::I32 | TypeKind::U8 | TypeKind::F32 | TypeKind::Bool
        | TypeKind::Char | TypeKind::Str => true,
        TypeKind::Enum { variants, .. } => variants.iter().all(|v| v.payload.is_none()),
        _ => false,
    }
}

/// 呼び出し先の本体を仮定せず、関数型と命令の effect・引数・結果を照合する。
pub(in crate::resource) fn scalar_callback(types: &TypeCtx, op: &ResourceOp) -> bool {
    let ResourceOp::IndirectCall {
        callee, params, args, result, output, effect: EffectOp::IndirectCall { effect: Effect::Pure },
        ..
    } = op else {
        return false;
    };
    let TypeKind::Function {
        type_params, params: expected, result: returned, effect: Effect::Pure,
    } = types.get_ref(types.resolve_named_type_id(types.resolve_id(callee.ty))) else {
        return false;
    };
    type_params.is_empty() && params.len() == expected.len() && params.len() == args.len()
        && types.same_type(*result, *returned) && types.same_type(output.ty, *result)
        && scalar(types, output.ty)
        && params.iter().zip(expected).zip(args).all(|((formal, required), actual)| {
            types.same_type(*formal, *required) && types.same_type(actual.ty, *formal)
                && scalar(types, actual.ty)
        })
}
