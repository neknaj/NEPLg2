//! ローダーが登録した解決済みのパスと配布時の仮想パスを対応付ける。
//! 照合後は FileId から同じ表を参照し、呼び出し先の判定にも用いる。

use super::*;

const PREFIX: &str = "/stdlib/";

#[derive(Debug)]
pub(super) enum LibraryRoot {
    Virtual,
    #[cfg(all(not(target_arch = "wasm32"), not(target_os = "none")))]
    Native(String),
}

impl LibraryRoot {
    #[cfg(all(not(target_arch = "wasm32"), not(target_os = "none")))]
    pub(super) fn native(root: &std::path::Path) -> Option<Self> {
        let root = crate::loader::canonical_source_path(root)?;
        if !root.is_absolute() || !root.is_dir() {
            return None;
        }
        let mut prefix = canonical_path(root.to_str()?).into_owned();
        if prefix.contains(char::REPLACEMENT_CHARACTER) {
            return None;
        }
        if !prefix.ends_with('/') {
            prefix.push('/');
        }
        Some(Self::Native(prefix))
    }

    /// 配置を置き換えるのは正準ルートと区切り文字までの部分に限る。
    /// 相対指定の解決とシンボリックリンクの処理はローダーで完了している。
    pub(super) fn key<'a>(&self, path: &'a str) -> Option<Cow<'a, str>> {
        let path = canonical_path(path);
        let prefix = match self {
            Self::Virtual => PREFIX,
            #[cfg(all(not(target_arch = "wasm32"), not(target_os = "none")))]
            Self::Native(prefix) => prefix.as_str(),
        };
        let relative = path.strip_prefix(prefix)?;
        if relative.split('/').any(|part| matches!(part, "" | "." | ".."))
            || relative.contains(char::REPLACEMENT_CHARACTER)
        {
            return None;
        }
        match self {
            Self::Virtual => Some(path),
            #[cfg(all(not(target_arch = "wasm32"), not(target_os = "none")))]
            Self::Native(_) => Some(Cow::Owned(alloc::format!("{PREFIX}{relative}"))),
        }
    }
}

pub(super) struct MatchedFile<'a> {
    pub(super) path: &'a str,
    pub(super) checks: &'a FileChecks,
}

impl Bundle {
    /// ファイルの本文と権限を確認し、全 import の解決先が同じ表の中で
    /// 一意に定まることを確認する。利用者の入口と重複した候補は除外する。
    pub(super) fn match_files(
        &self,
        provider: Provider,
        library: &LibraryRoot,
        sources: &SourceMap,
        root: FileId,
    ) -> Option<Vec<Option<MatchedFile<'_>>>> {
        sources.path(root)?;
        let files = sources.resource_files();
        let mut matches = Vec::with_capacity(files.size_hint().0);
        let mut present = BTreeSet::new();
        for (index, (path, text, caps, imports)) in files.enumerate() {
            let checked = library.key(path).and_then(|key| self.files.get_key_value(key.as_ref()));
            let Some((canonical, file)) = checked else {
                matches.push(None);
                continue;
            };
            if index == root.0 as usize
                || !present.insert(canonical.as_str())
                || provider(canonical)? != text
                || file.imports.len() != imports.len()
                || caps.stable_scoped_policy_hash(canonical, text, 0, text.len().try_into().ok()?)?
                    != file.policy
            {
                return None;
            }
            matches.push(Some(MatchedFile { path: canonical, checks: file }));
        }
        for (index, file) in matches.iter().enumerate() {
            let Some(file) = file else { continue };
            let id = FileId(index.try_into().ok()?);
            for (name, expected) in &file.checks.imports {
                let [target] = sources.resolved_import(id, name)? else { return None };
                let actual = matches.get(target.0 as usize)?.as_ref()?;
                if actual.path != expected.as_str() {
                    return None;
                }
            }
        }
        Some(matches)
    }
}
