//! 検査済みの単位をソースの位置で併合する。単位ごとの FileId や型番号は使用しない。

use alloc::collections::btree_map::Entry;

use super::*;

#[cfg(test)]
mod tests;

#[derive(Default)]
pub(super) struct CheckedUnits<'a> {
    bundle: Option<Bundle>,
    sources: BTreeMap<String, &'a str>,
    rejected_files: BTreeSet<String>,
    rejected_records: BTreeSet<(String, (u32, u32))>,
}

impl<'a> CheckedUnits<'a> {
    pub(super) fn add(&mut self, mut unit: Bundle, sources: &'a SourceMap) -> Result<(), CoreError> {
        if let Some(bundle) = &self.bundle {
            if bundle.compiler != unit.compiler
                || bundle.target != unit.target
                || bundle.profile != unit.profile
                || bundle.private_effect != unit.private_effect
                || bundle.stdlib != unit.stdlib
            {
                return Err(CoreError::Internal("incompatible library check contexts"));
            }
        }

        // 権限を使用しないファイルでは policy に本文が含まれない。本文も直接照合する。
        for (path, text, _, _) in sources.resource_files() {
            let path = canonical_path(path);
            if unit.files.contains_key(path.as_ref())
                && self.sources.insert(path.as_ref().into(), text).is_some_and(|old| old != text)
            {
                self.rejected_files.insert(path.into_owned());
            }
        }
        for (path, file) in &unit.files {
            if file.imports.values().any(|to| !unit.files.contains_key(to)) {
                self.rejected_files.insert(path.clone());
            }
        }

        let incoming = core::mem::take(&mut unit.files);
        let files = &mut self.bundle.get_or_insert(unit).files;
        for (path, file) in incoming {
            match files.entry(path) {
                Entry::Vacant(entry) => {
                    entry.insert(file);
                }
                Entry::Occupied(mut entry) => {
                    let path = entry.key().clone();
                    let current = entry.get_mut();
                    if current.imports != file.imports || current.policy != file.policy {
                        self.rejected_files.insert(path);
                        continue;
                    }
                    for (span, record) in file.records {
                        match current.records.entry(span) {
                            Entry::Vacant(entry) => {
                                entry.insert(record);
                            }
                            Entry::Occupied(entry) if entry.get() != &record => {
                                self.rejected_records.insert((path.clone(), span));
                            }
                            Entry::Occupied(_) => {}
                        }
                    }
                }
            }
        }
        Ok(())
    }

    pub(super) fn encode(mut self) -> Result<Option<Vec<u8>>, CoreError> {
        let Some(mut bundle) = self.bundle else {
            return Ok(None);
        };
        // A, B, A の順でも衝突した記録が復活しないよう、すべての単位の検査後に除外する。
        for (path, span) in self.rejected_records {
            if let Some(file) = bundle.files.get_mut(&path) {
                file.records.remove(&span);
            }
        }
        if !self.rejected_files.is_empty() {
            let mut users = BTreeMap::<&str, Vec<&str>>::new();
            for (path, file) in &bundle.files {
                for target in file.imports.values() {
                    users.entry(target).or_default().push(path);
                }
            }
            let mut pending: Vec<_> = self.rejected_files.iter().cloned().collect();
            while let Some(path) = pending.pop() {
                if let Some(dependents) = users.remove(path.as_str()) {
                    for dependent in dependents {
                        if self.rejected_files.insert(dependent.into()) {
                            pending.push(dependent.into());
                        }
                    }
                }
            }
            bundle.files.retain(|path, _| !self.rejected_files.contains(path));
        }
        if bundle.files.values().all(|file| file.records.is_empty()) {
            return Ok(None);
        }
        let payload = postcard::to_allocvec(&bundle).map_err(|_| {
            CoreError::Internal("could not encode the bundled initialization checks")
        })?;
        let mut bytes = MAGIC.to_vec();
        bytes.extend_from_slice(&super::super::super::neplproof_payload_hash(&payload).to_le_bytes());
        bytes.extend_from_slice(&payload);
        Ok(Some(bytes))
    }
}
