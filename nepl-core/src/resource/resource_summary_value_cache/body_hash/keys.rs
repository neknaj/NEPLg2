//! 一つの型表を参照する関数群の、型を含む本体の識別子。

use alloc::collections::btree_map::Entry;

use super::*;

pub(in super::super) struct FunctionBodyHashes<'a> {
    types: &'a TypeCtx,
    keys: BTreeMap<TypeId, ResourceSummaryStableTypeKey>,
}

impl<'a> FunctionBodyHashes<'a> {
    pub(in super::super) fn new(types: &'a TypeCtx) -> Self {
        Self {
            types,
            keys: BTreeMap::new(),
        }
    }

    pub(in super::super) fn types(&self) -> &'a TypeCtx {
        self.types
    }

    pub(in super::super) fn hash(&mut self, function: &ResourceFunction) -> Option<u64> {
        let mut sink = BodyHasher {
            hash: ResourceSummaryStableHasher::new("neplg2-resource-function-body-v5"),
            keys: &mut self.keys,
        };
        write_body(&mut sink, self.types, function)?;
        Some(sink.hash.finish())
    }
}

struct BodyHasher<'a> {
    hash: ResourceSummaryStableHasher,
    keys: &'a mut BTreeMap<TypeId, ResourceSummaryStableTypeKey>,
}

impl BodySink for BodyHasher<'_> {
    fn write_str(&mut self, value: &str) {
        self.hash.write_str(value);
    }
    fn write_u64(&mut self, value: u64) {
        self.hash.write_u64(value);
    }
    fn write_i64(&mut self, value: i64) {
        self.hash.write_i64(value);
    }
    fn write_i32(&mut self, value: i32) {
        self.hash.write_i32(value);
    }
    fn write_usize(&mut self, value: usize) {
        self.hash.write_usize(value);
    }
    fn write_bool(&mut self, value: bool) {
        self.hash.write_bool(value);
    }

    // 型表を共有借用している間だけ型番号で検索する。永続化する識別子には、
    // 出現のたびに定義元と具体化した引数を含む同じ文字列を書き込む。
    fn write_type(&mut self, types: &TypeCtx, ty: TypeId) -> Option<()> {
        let key = match self.keys.entry(ty) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => {
                entry.insert(ResourceSummaryStableTypeKey::from_type(types, ty)?)
            }
        };
        self.hash.write_str(key.as_str());
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_preserve_every_type_occurrence_and_only_reuse_resolved_types() {
        let mut types = TypeCtx::new();
        let a = types.box_ty(types.i32());
        let b = types.box_ty(types.u8());
        let unknown = types.fresh_var(None);
        let mut keys = BTreeMap::new();
        let mut reference = ResourceSummaryStableHasher::new("body-types");
        let mut sink = BodyHasher {
            hash: reference,
            keys: &mut keys,
        };
        for ty in [a, b, a, a, b] {
            sink.write_type(&types, ty).unwrap();
            reference.write_str(
                ResourceSummaryStableTypeKey::from_type(&types, ty)
                    .unwrap()
                    .as_str(),
            );
        }
        assert_eq!(sink.write_type(&types, unknown), None);
        assert_eq!(sink.keys.len(), 2);
        assert_eq!(sink.hash.finish(), reference.finish());
    }

    #[test]
    fn equal_slot_numbers_from_separate_type_tables_have_independent_keys() {
        let mut first = TypeCtx::new();
        let mut second = TypeCtx::new();
        let a = first.box_ty(first.i32());
        let b = second.box_ty(second.u8());
        assert_eq!(a, b);
        let mut f = super::super::tests::simple_function(&first, 0, 1, 0);
        f.result = a;
        let mut hashes = FunctionBodyHashes::new(&first);
        let x = hashes.hash(&f).unwrap();
        let before = hashes.keys.len();
        assert_eq!(hashes.hash(&f), Some(x));
        assert_eq!(hashes.keys.len(), before);
        assert_ne!(FunctionBodyHashes::new(&second).hash(&f).unwrap(), x);
    }
}
