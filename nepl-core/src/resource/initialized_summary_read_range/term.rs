//! バイト数を呼び出し側で復元するための、型に依存しない経路。
//! レイアウトと型は各呼び出しの実引数から求め、保存したオフセットを流用しない。
use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;

use crate::layout::tuple_field_layout;
use crate::resource::initialized_alias::RawCellAddressAliases;
use crate::resource::initialized_summary_read_guard::{Operand, ReadInputs};
use crate::resource::model::{Place, PlaceProjection, ResourceI32RelationOp, ResourceLocal};
use crate::types::{TypeCtx, TypeKind};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
pub(in crate::resource) enum CountTerm {
    Direct(Operand),
    Projected {
        parameter: usize,
        path: Box<[Selector]>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
pub(in crate::resource) enum Selector {
    Shared,
    Field(usize),
    Tuple(usize),
    /// 長さを所有領域と同じ列挙子から取得する場合に限る。
    Payload(String),
}

fn project(types: &TypeCtx, root: &Place, path: &[Selector]) -> Option<Place> {
    let mut place = root.clone();
    for selector in path {
        let kind = types.get_ref(types.resolve_named_type_id(types.resolve_id(place.ty)));
        let (projection, ty) = match *selector {
            Selector::Payload(ref variant) => (
                PlaceProjection::EnumPayload { variant: variant.clone() },
                crate::resource::place_utils::enum_payload_type(types, place.ty, variant)?,
            ),
            Selector::Shared => {
                // str の先頭セルは不変のバイト数を保持する。
                // 排他借用では所有者の直下のフィールドだけを対象とし、
                // 初期化範囲を移す際に借用中のフィールドの不変性を確認する。
                let target = match kind {
                    TypeKind::Reference(target, false) => *target,
                    TypeKind::Reference(target, true) if path.len() == 2
                        && crate::resource::owner_summary_owner_token_type::type_contains_owner_token(types, *target) => *target,
                    TypeKind::Str => types.i32(),
                    _ => return None,
                };
                (PlaceProjection::Deref, target)
            }
            Selector::Field(index) | Selector::Tuple(index) => {
                let base = match kind {
                    TypeKind::Apply { base, .. } => {
                        types.get_ref(types.resolve_named_type_id(*base))
                    }
                    _ => kind,
                };
                let field = tuple_field_layout(types, place.ty, index)?;
                let offset_bytes = field.offset;
                let projection = match (selector, base) {
                    (Selector::Field(_), TypeKind::Struct { .. }) => PlaceProjection::Field {
                        index,
                        offset_bytes,
                    },
                    (Selector::Tuple(_), TypeKind::Tuple { .. }) => PlaceProjection::TupleField {
                        index,
                        offset_bytes,
                    },
                    _ => return None,
                };
                (projection, field.ty)
            }
        };
        place = place.with_projection(projection, ty);
    }
    (types.resolve_id(place.ty) == types.i32()).then_some(place)
}

impl CountTerm {
    pub(super) fn selects_payload(&self) -> bool {
        matches!(self, Self::Projected { path, .. }
            if path.iter().any(|s| matches!(s, Selector::Payload(_))))
    }

    /// 所有者を移した match の束縛から復元した経路を型と照合する。
    /// 読み出し先の経路との一致は owned_prefix で確認する。
    pub(super) fn payload_length(
        types: &TypeCtx,
        param: &ResourceLocal,
        index: usize,
        length: &Place,
    ) -> Option<Self> {
        if param.mutable || types.is_copy(param.ty) {
            return None;
        }
        let path = length.suffix_after(&param.place)?.iter().map(|step| match step {
            PlaceProjection::EnumPayload { variant } => Some(Selector::Payload(variant.clone())),
            PlaceProjection::Field { index, .. } => Some(Selector::Field(*index)),
            PlaceProjection::TupleField { index, .. } => Some(Selector::Tuple(*index)),
            _ => None,
        }).collect::<Option<Vec<_>>>()?;
        if !path.iter().any(|s| matches!(s, Selector::Payload(_)))
            || project(types, &param.place, &path).as_ref() != Some(length)
        {
            return None;
        }
        Some(Self::Projected { parameter: index, path: path.into_boxed_slice() })
    }

    /// 不変引数から読み取った長さを、読み出し先の引数の射影と照合する。
    /// 文字列の長さと構造体のフィールドなど、射影の形が異なる場合も
    /// 現在の経路で成立する関係だけを使用する。
    pub(super) fn related_length(
        &self,
        types: &TypeCtx,
        params: &[ResourceLocal],
        aliases: &RawCellAddressAliases,
        read_parameter: usize,
        op: ResourceI32RelationOp,
    ) -> Option<Self> {
        if !aliases.i32_relations.has_facts() {
            return None;
        }
        let param = params.get(read_parameter).filter(|p| !p.mutable)?;
        let source = match self {
            Self::Direct(Operand::Parameter(i)) => params.get(*i)?.place.clone(),
            Self::Projected { parameter, path } => {
                let place = project(types, &params.get(*parameter)?.place, path)?;
                if let Some(target) = project(types, &param.place, path) {
                    if aliases.i32_relation_truth(&place, op, &target) == Some(true) {
                        return Some(Self::Projected { parameter: read_parameter, path: path.clone() });
                    }
                }
                place
            }
            _ => return None,
        };
        let mut result = None;
        let sources = aliases.scalar_aliases_for_value(&source);
        aliases.i32_relations.for_each_neighbor(&sources, |_, target| {
            if result.is_some() {
                return;
            }
            let Some(term @ Self::Projected { .. }) =
                Self::from_alias(types, read_parameter, param, target)
            else { return };
            if aliases.i32_relation_truth(&source, op, target) == Some(true) {
                result = Some(term);
            }
        });
        result
    }

    pub(super) fn valid(&self, types: &TypeCtx, params: &[ResourceLocal]) -> bool {
        match self {
            Self::Direct(value) => value.valid(types, params),
            Self::Projected { parameter, path } => params.get(*parameter).is_some_and(|p| {
                !p.mutable && !path.is_empty() && project(types, &p.place, path).is_some()
            }),
        }
    }

    fn depth(&self) -> usize {
        match self {
            Self::Direct(_) => 0,
            Self::Projected { path, .. } => path.len(),
        }
    }

    /// 同じ値であることが既に証明された経路に限る。生ポインタ、
    /// 列挙子、動的な添字を経由するときは不変のフィールドとして扱えない。
    pub(super) fn capture(
        types: &TypeCtx,
        params: &[ResourceLocal],
        inputs: &ReadInputs<'_>,
        aliases: &RawCellAddressAliases,
        place: &Place,
    ) -> Option<Self> {
        if let Some(op) = inputs.operand(place) {
            return op.valid(types, params).then_some(Self::Direct(op));
        }
        if inputs.repeated(place) {
            return None;
        }
        for alias in aliases.scalar_aliases_for_value(place) {
            for (parameter, param) in params.iter().enumerate().filter(|(_, p)| !p.mutable) {
                if let Some(term) = Self::from_alias(types, parameter, param, &alias) {
                    return Some(term);
                }
            }
        }
        None
    }

    fn from_alias(
        types: &TypeCtx,
        parameter: usize,
        param: &ResourceLocal,
        alias: &Place,
    ) -> Option<Self> {
        let path = alias.suffix_after(&param.place)?.iter().map(|projection| match projection {
            PlaceProjection::Deref => Some(Selector::Shared),
            PlaceProjection::Field { index, .. } => Some(Selector::Field(*index)),
            PlaceProjection::TupleField { index, .. } => Some(Selector::Tuple(*index)),
            _ => None,
        }).collect::<Option<Vec<_>>>()?;
        if project(types, &param.place, &path).as_ref() != Some(alias) {
            return None;
        }
        Some(if path.is_empty() {
            Self::Direct(Operand::Parameter(parameter))
        } else {
            Self::Projected { parameter, path: path.into_boxed_slice() }
        })
    }

    pub(super) fn substitute(
        &self,
        types: &TypeCtx,
        params: &[ResourceLocal],
        inputs: Option<&ReadInputs<'_>>,
        aliases: &RawCellAddressAliases,
        args: &[Place],
        recursive: bool,
    ) -> Option<Self> {
        if let Self::Direct(Operand::Literal(_)) = self {
            return Some(self.clone());
        }
        // 反復の中で参照を渡すときも、不変の仮引数を同じ型のまま再借用する場合は
        // 射影の起点が変わらない。一時値の別名や反復初回の長さは使用しない。
        if let Self::Projected { parameter, path } = self {
            let arg = args.get(*parameter)?;
            let mut origin = inputs?.operand(arg);
            if origin.is_none() && inputs?.repeated(arg) {
                if let TypeKind::Reference(target, true) = types.get_ref(types.resolve_id(arg.ty)) {
                    for block in &inputs?.function().blocks {
                        crate::resource::model::visit_ops(&block.ops, &mut |op| {
                            if let crate::resource::model::ResourceOp::Borrow { source, output, .. } = op {
                                if output == arg {
                                    origin = params.iter().position(|p| !p.mutable
                                        && types.same_type(p.ty, arg.ty)
                                        && crate::resource::place_utils::reference_target_place(
                                            &p.place, *target,
                                        ) == *source
                                    ).map(Operand::Parameter);
                                }
                            }
                        });
                    }
                }
            }
            if let Some(Operand::Parameter(index)) = origin {
                let mapped = Self::Projected { parameter: index, path: path.clone() };
                if types.same_type(params.get(index)?.ty, arg.ty) && mapped.valid(types, params) {
                    return Some(mapped);
                }
            }
        }
        let arg = self.instantiate(types, inputs, args)?;
        let result = Self::capture(types, params, inputs?, aliases, &arg)?;
        // 再帰呼び出しごとに経路が延びる場合は、有限の事前条件として扱えない。
        (!recursive || result.depth() <= self.depth()).then_some(result)
    }

    pub(super) fn instantiate(
        &self,
        types: &TypeCtx,
        inputs: Option<&ReadInputs<'_>>,
        args: &[Place],
    ) -> Option<Place> {
        let (index, path) = match self {
            Self::Direct(Operand::Literal(value)) => {
                return Some(Place::i32_constant(*value, types.i32()))
            }
            Self::Direct(Operand::Parameter(index)) => (*index, &[][..]),
            Self::Projected { parameter, path } => (*parameter, path.as_ref()),
        };
        let arg = args.get(index)?;
        if inputs.is_some_and(|f| f.repeated(arg) && f.operand(arg).is_none()) {
            return None;
        }
        project(types, arg, path)
    }
}
