use alloc::rc::Rc;
use alloc::vec::Vec;

use super::model::{OwnerState, StorageId};

/// 関数の要約では、アドレスを渡し得る整数の仮引数に仮の領域を割り当てる。
/// 複数の仮引数から値を選ぶだけの分岐は領域を確保しないため、
/// 合流後も選択肢と元の仮引数の対応を保持する。
#[derive(Debug, Clone, Default)]
pub(super) struct StorageIds {
    next: usize,
    inputs: Option<Rc<[StorageId]>>,
    choices: Vec<(StorageId, Rc<[StorageId]>)>,
}

impl StorageIds {
    pub(super) fn track_inputs(&mut self, mut inputs: impl Iterator<Item = StorageId>) {
        if let (Some(a), Some(b)) = (inputs.next(), inputs.next()) {
            self.inputs = Some([a, b].into_iter().chain(inputs).collect());
        }
    }

    #[cfg(test)]
    pub(super) fn next(&self) -> usize {
        self.next
    }

    pub(super) fn allocate(&mut self) -> StorageId {
        let id = StorageId(self.next);
        self.next += 1;
        id
    }

    pub(super) fn choices(&self, id: StorageId) -> Option<Rc<[StorageId]>> {
        self.choices
            .iter()
            .find_map(|(key, inputs)| (*key == id).then(|| inputs.clone()))
    }

    /// 各経路で独立に発行した識別子は、合流先で同じ候補集合を指すとは限らない。
    pub(super) fn for_merge<'a>(paths: impl Iterator<Item = &'a Self>) -> Self {
        let mut out = Self::default();
        if let Some(path) = paths.max_by_key(|path| path.next) {
            out.next = path.next;
            out.inputs = path.inputs.clone();
        }
        out
    }

    pub(super) fn import(&mut self, path: &Self, mut state: OwnerState) -> OwnerState {
        let id = match &mut state {
            OwnerState::Live { storage, .. }
            | OwnerState::MaybeFreed {
                storage: Some(storage),
            }
            | OwnerState::Reserved {
                storage: Some(storage),
            } => storage,
            _ => return state,
        };
        if let Some(inputs) = path.choices(*id) {
            *id = self.intern(inputs);
        }
        state
    }

    fn intern(&mut self, inputs: Rc<[StorageId]>) -> StorageId {
        if let Some((id, _)) = self
            .choices
            .iter()
            .find(|(_, existing)| *existing == inputs)
        {
            return *id;
        }
        let id = self.allocate();
        self.choices.push((id, inputs));
        id
    }

    pub(super) fn join(&mut self, left: StorageId, right: StorageId) -> StorageId {
        self.join_inputs(left, right).unwrap_or_else(|| self.allocate())
    }

    /// 合流前の全候補が仮引数に由来する場合だけ、その集合を保持する。
    /// 関数内で確保した領域と仮引数が混在する場合は由来を特定できない。
    pub(super) fn join_inputs(&mut self, left: StorageId, right: StorageId) -> Option<StorageId> {
        let a = self.sources(&left)?;
        let b = self.sources(&right)?;
        let mut inputs = a.to_vec();
        inputs.extend_from_slice(b);
        inputs.sort_unstable();
        inputs.dedup();
        Some(self.intern(inputs.into()))
    }

    fn sources<'a>(&'a self, id: &'a StorageId) -> Option<&'a [StorageId]> {
        if self.inputs.as_ref()?.contains(id) {
            return Some(core::slice::from_ref(id));
        }
        self.choices
            .iter()
            .find_map(|(key, inputs)| (*key == *id).then_some(inputs.as_ref()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sibling_branches_keep_distinct_sources_without_inventing_allocations() {
        let mut ids = StorageIds::default();
        let params = [
            ids.allocate(),
            ids.allocate(),
            ids.allocate(),
            ids.allocate(),
        ];
        ids.track_inputs(params.into_iter());
        let mut left = ids.clone();
        let mut right = ids.clone();
        let a = left.join(params[0], params[1]);
        let b = right.join(params[2], params[3]);
        let mut joined = StorageIds::for_merge([&left, &right].into_iter());
        let mut import = |path: &StorageIds, id| {
            let state = joined.import(path, OwnerState::Reserved { storage: Some(id) });
            let OwnerState::Reserved { storage: Some(id) } = state else {
                unreachable!()
            };
            id
        };
        let a = import(&left, a);
        let b = import(&right, b);
        assert_ne!(a, b);
        let mut ids = joined;
        let output = ids.join(a, b);
        assert_eq!(ids.choices(output).as_deref(), Some(params.as_slice()));
        let repeated = ids.join(output, params[1]);
        assert_eq!(ids.choices(repeated).as_deref(), Some(params.as_slice()));
        let allocated = ids.allocate();
        let mixed = ids.join(allocated, repeated);
        assert!(ids.choices(mixed).is_none());
    }
}
