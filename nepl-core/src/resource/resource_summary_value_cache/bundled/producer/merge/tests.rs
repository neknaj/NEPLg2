use super::*;
use alloc::vec;

const LEAF: &str = "/stdlib/leaf.nepl";
const MIDDLE: &str = "/stdlib/middle.nepl";
const TOP: &str = "/stdlib/top.nepl";
const OTHER: &str = "/stdlib/other.nepl";

fn unit() -> Bundle {
    let mut files = BTreeMap::new();
    for (path, import) in [(LEAF, None), (MIDDLE, Some(LEAF)), (TOP, Some(MIDDLE)), (OTHER, None)] {
        let mut file = FileChecks::default();
        if let Some(target) = import {
            file.imports.insert(String::from("dep"), String::from(target));
        }
        for key in [(1, 2), (3, 4)] {
            file.records.insert(key, Record { body: vec![1], pass: ResourceCheckDeferred::default() });
        }
        files.insert(String::from(path), file);
    }
    Bundle { compiler: 1, target: 2, profile: 3, private_effect: 4, stdlib: 5, files }
}

fn merged(change: fn(&mut Bundle)) -> Bundle {
    let mut sources = SourceMap::new();
    for path in [LEAF, MIDDLE, TOP, OTHER] {
        sources.add(path, String::from("data"));
    }
    let mut previous = None;
    for order in [[false, true, false], [true, false, false], [false, false, true]] {
        let mut units = CheckedUnits::default();
        for changed in order {
            let mut bundle = unit();
            if changed {
                change(&mut bundle);
            }
            units.add(bundle, &sources).unwrap();
        }
        let bytes = units.encode().unwrap().unwrap();
        if let Some(expected) = &previous {
            assert_eq!(&bytes, expected);
        }
        previous = Some(bytes);
    }
    Bundle::decode(&previous.unwrap()).unwrap()
}

#[test]
fn a_conflicting_body_or_deferred_count_only_removes_its_declaration() {
    let body = merged(|bundle| {
        let file = bundle.files.get_mut(LEAF).unwrap();
        file.records.get_mut(&(1, 2)).unwrap().body.push(2);
    });
    let deferred = merged(|bundle| {
        let file = bundle.files.get_mut(LEAF).unwrap();
        file.records.get_mut(&(1, 2)).unwrap().pass.branch_merges += 1;
    });
    for bundle in [body, deferred] {
        assert_eq!(bundle.files[LEAF].records.len(), 1);
        assert!(bundle.files[LEAF].records.contains_key(&(3, 4)));
        assert_eq!(bundle.files[TOP].records.len(), 2);
        assert_eq!(bundle.files[OTHER].records.len(), 2);
    }
}

#[test]
fn conflicts_exclude_all_transitive_importers_and_preserve_unrelated_files() {
    let permission = merged(|bundle| bundle.files.get_mut(LEAF).unwrap().policy += 1);
    let imports = merged(|bundle| {
        bundle.files.get_mut(LEAF).unwrap().imports.insert("dep".into(), OTHER.into());
    });
    let missing = merged(|bundle| {
        bundle.files.get_mut(LEAF).unwrap().imports.insert("dep".into(), "/stdlib/missing.nepl".into());
    });
    for bundle in [permission, imports, missing] {
        assert_eq!(bundle.files.len(), 1);
        assert_eq!(bundle.files[OTHER].records.len(), 2);
    }
}

#[test]
fn incompatible_contexts_never_select_the_first_unit() {
    let sources = SourceMap::new();
    for change in 0..5 {
        for first in [false, true] {
            let mut units = CheckedUnits::default();
            for changed in [first, !first] {
                let mut bundle = unit();
                if changed {
                    match change {
                        0 => bundle.compiler += 1,
                        1 => bundle.target += 1,
                        2 => bundle.profile += 1,
                        3 => bundle.private_effect += 1,
                        _ => bundle.stdlib += 1,
                    }
                }
                assert_eq!(units.add(bundle, &sources).is_ok(), first == changed);
            }
        }
    }
}
