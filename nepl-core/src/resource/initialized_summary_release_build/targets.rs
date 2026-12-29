//! 1 命令の解放条件に現れるアドレスを、呼び出し元の仮引数へ射影する。
//! 操作を適用すると別名が変わり得るため、索引はこの命令の検査中だけ保持する。

use alloc::vec::Vec;
use crate::resource::cell_state::address_suffix;
use crate::resource::initialized_alias::RawCellAddressAliases;
use crate::resource::initialized_summary::{
    RawCellInitializationFunctionSummary, RawCellReleaseParamRequirement,
    RawCellReleaseRequirementKind,
};
use crate::resource::initialized_summary_build_relevance::reference_target_type;
use crate::resource::initialized_summary_release_model::release_suffix;
use crate::resource::initialized_summary_seed::summary_input_type_may_seed_raw_address_alias;
use crate::resource::model::{Place, PlaceProjection, ResourceLocal};
use crate::resource::owner_extent_summary::instantiate_summary_type;
use crate::types::{TypeCtx, TypeId};

pub(in crate::resource) struct ReleaseTargets<'a> {
    types: &'a TypeCtx,
    aliases: &'a RawCellAddressAliases,
    params: &'a [ResourceLocal],
    entries: Option<Vec<ParamAlias>>,
}

impl<'a> ReleaseTargets<'a> {
    pub(in crate::resource) fn new(
        types: &'a TypeCtx,
        aliases: &'a RawCellAddressAliases,
        params: &'a [ResourceLocal],
    ) -> Self {
        Self { types, aliases, params, entries: None }
    }

    pub(super) fn record_call(
        &mut self,
        out: &mut Vec<RawCellReleaseParamRequirement>,
        args: &[Place],
        type_args: &[TypeId],
        summary: Option<&RawCellInitializationFunctionSummary>,
    ) {
        let Some(summary) = summary else { return };
        for requirement in &summary.param_release_requirements {
            let Some(arg) = args.get(requirement.param_index) else { continue };
            let address = requirement.address(
                self.types, self.aliases, args, &summary.type_params, type_args, arg,
            );
            let access_ty = requirement.access_ty.map(|ty| {
                instantiate_summary_type(&summary.type_params, type_args, ty)
            });
            self.record_address(out, &address, requirement.kind, access_ty);
        }
    }

    pub(in crate::resource) fn record_address(
        &mut self,
        out: &mut Vec<RawCellReleaseParamRequirement>,
        address: &Place,
        kind: RawCellReleaseRequirementKind,
        access_ty: Option<TypeId>,
    ) {
        // 読み出しや初期化範囲だけを持つ要約には、解放対象の探索は発生しない。
        // 一括転送の両端および間接呼び出しの候補間では、同じ索引を参照する。
        let entries = self.entries.get_or_insert_with(|| {
            ParamAlias::collect(self.types, self.aliases, self.params)
        });
        if entries.is_empty() {
            return;
        }
        let address = self.aliases.canonicalize(address);
        for address_alias in self.aliases.possible_aliases_for(&address) {
            for param_alias in entries.iter() {
                let Some(suffix) = param_alias.address_suffix(&address_alias) else { continue };
                let requirement = RawCellReleaseParamRequirement {
                    param_index: param_alias.param_index,
                    suffix: release_suffix(
                        self.types, self.params, self.aliases, suffix, access_ty.is_some(),
                    ),
                    ty: address_alias.ty,
                    kind,
                    access_ty,
                };
                if !out.contains(&requirement) {
                    out.push(requirement);
                }
            }
        }
    }
}

struct ParamAlias {
    param_index: usize,
    alias: Place,
    borrowed: bool,
}

impl ParamAlias {
    fn address_suffix<'a>(&self, address: &'a Place) -> Option<&'a [PlaceProjection]> {
        let suffix = address_suffix(address, &self.alias)?;
        // 借用引数の先頭の間接参照は呼び出し元の格納先を表す。
        // 格納済みのポインタを読み出してたどる操作とは区別する。
        let rest = match suffix {
            [PlaceProjection::Deref, rest @ ..] if self.borrowed => rest,
            _ => suffix,
        };
        (!rest.contains(&PlaceProjection::Deref)).then_some(suffix)
    }

    fn collect(
        types: &TypeCtx,
        raw_aliases: &RawCellAddressAliases,
        params: &[ResourceLocal],
    ) -> Vec<Self> {
        let mut entries = Vec::new();
        for (param_index, param) in params.iter().enumerate() {
            if !summary_input_type_may_seed_raw_address_alias(types, param.place.ty) {
                continue;
            }
            let borrowed = reference_target_type(types, param.place.ty).is_some();
            for alias in raw_aliases.possible_aliases_for(&param.place) {
                entries.push(Self { param_index, alias, borrowed });
            }
        }
        entries
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    #[test]
    fn alias_index_depends_on_one_instruction_and_only_on_applicable_requirements() {
        let types = TypeCtx::new();
        let ty = types.i32();
        let param = |name: &str| ResourceLocal {
            name: name.into(), place: Place::local(name.into(), ty), ty, mutable: false,
        };
        let params = [param("left"), param("right")];
        let args = [Place::local("target".into(), ty)];
        let mut aliases = RawCellAddressAliases::default();
        aliases.copy_explicit_raw_address_alias(&params[0].place, &args[0]);
        let mut summary = RawCellInitializationFunctionSummary {
            function: "write".into(),
            type_params: Vec::new(),
            return_cells: Vec::new(),
            return_byte_ranges: Vec::new(),
            param_cells: Vec::new(),
            param_byte_ranges: Vec::new(),
            param_release_requirements: Vec::new(),
            variant_param_cells: Vec::new(),
            variant_param_byte_ranges: Vec::new(),
            variant_required_param_cells: Vec::new(),
            variant_conditions: Vec::new(),
        };
        let mut out = Vec::new();
        let mut targets = ReleaseTargets::new(&types, &aliases, &params);
        targets.record_call(&mut out, &args, &[], Some(&summary));
        assert!(targets.entries.is_none());
        let write = |param_index| RawCellReleaseParamRequirement {
            param_index, suffix: Vec::new(), ty,
            kind: RawCellReleaseRequirementKind::Store, access_ty: Some(ty),
        };
        summary.param_release_requirements.push(write(0));
        targets.record_call(&mut out, &[], &[], Some(&summary));
        assert!(targets.entries.is_none());
        targets.record_call(&mut out, &args, &[], Some(&summary));
        assert!(targets.entries.is_some());
        targets.record_call(&mut out, &args, &[], Some(&summary));
        assert_eq!(out, vec![write(0)]);

        aliases.clear(&args[0]);
        aliases.copy_explicit_raw_address_alias(&params[1].place, &args[0]);
        ReleaseTargets::new(&types, &aliases, &params)
            .record_call(&mut out, &args, &[], Some(&summary));
        assert_eq!(out, vec![write(0), write(1)]);
    }

    #[test]
    fn bulk_copy_and_move_preserve_destination_and_source_requirements() {
        use crate::resource::initialized_summary_raw_release::collect_raw_memory_release_requirements;
        use crate::resource::model::RawMemoryOp;
        let types = TypeCtx::new();
        let ty = types.i32();
        let param = |name: &str| ResourceLocal {
            name: name.into(), place: Place::local(name.into(), ty), ty, mutable: false,
        };
        let params = [param("source"), param("destination")];
        let args = [
            params[1].place.clone(), params[0].place.clone(), Place::i32_constant(8, ty),
        ];
        for operation in [RawMemoryOp::BulkCopy, RawMemoryOp::BulkMove] {
            let mut out = Vec::new();
            collect_raw_memory_release_requirements(
                &mut out, &types, &operation, &args, &RawCellAddressAliases::default(), &params,
            );
            let requirements = out.iter().map(|r| (r.param_index, r.kind)).collect::<Vec<_>>();
            assert_eq!(requirements, vec![
                (1, RawCellReleaseRequirementKind::BulkDestination),
                (0, RawCellReleaseRequirementKind::BulkSource),
            ]);
        }
    }
}
