//! 関数値を仮引数に渡す呼び出しの読み出し条件。
//! 同じ要約表の存続中に限り、関数と候補の組ごとに必要条件を共有する。
//! 書き込みと所有権の移動には、すべての候補に共通する通常の要約を用いる。

use alloc::collections::VecDeque;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::cell::RefCell;

use crate::resource::function_alias::FunctionAliasTable;
use crate::resource::initialized::ResourceCheckEngine;
use crate::resource::initialized_summary::RawCellInitializationFunctionSummary;
use crate::resource::initialized_summary_build::function_raw_cell_initialization_summary;
use crate::resource::model::Place;

type Summary = RawCellInitializationFunctionSummary;

#[derive(Default)]
pub(in crate::resource) struct CallbackReads(RefCell<Worklist>);

struct Entry {
    name: String,
    bindings: FunctionAliasTable,
    callers: Vec<usize>,
    summary: Option<Rc<Summary>>,
}

#[derive(Default)]
struct Worklist {
    entries: Vec<Entry>,
    current: Option<usize>,
    pending: VecDeque<usize>,
}

impl Worklist {
    fn request(&mut self, name: &str, bindings: FunctionAliasTable) -> usize {
        let index = self.entries.iter().position(|entry| {
            entry.name == name && entry.bindings == bindings
        }).unwrap_or_else(|| {
            let index = self.entries.len();
            self.entries.push(Entry {
                name: String::from(name), bindings, callers: Vec::new(), summary: None,
            });
            self.pending.push_back(index);
            index
        });
        if let Some(caller) = self.current {
            let callers = &mut self.entries[index].callers;
            if !callers.contains(&caller) {
                callers.push(caller);
            }
        }
        index
    }

    /// 対象の呼び出しに到達する関数へ戻る辺には、通常の再帰呼び出しと
    /// 同じ射影の拡大規則を適用する。経路をたどる際には再帰を用いない。
    fn next(&mut self) -> Option<(String, FunctionAliasTable, Vec<String>)> {
        let index = self.pending.pop_front()?;
        self.current = Some(index);
        let mut ancestors = vec![index];
        let mut at = 0;
        while at < ancestors.len() {
            for &caller in &self.entries[ancestors[at]].callers {
                if !ancestors.contains(&caller) {
                    ancestors.push(caller);
                }
            }
            at += 1;
        }
        let names = ancestors.into_iter().map(|i| self.entries[i].name.clone()).collect();
        let entry = &self.entries[index];
        Some((entry.name.clone(), entry.bindings.clone(), names))
    }

    fn finish(&mut self, mut summary: Summary, ordinary: Option<&Summary>) {
        let index = self.current.take().expect("active callback analysis");
        let entry = &mut self.entries[index];
        let reads = &mut summary.variant_required_param_cells;
        let previous = entry.summary.as_deref().or(ordinary);
        let previous_len = previous.map_or(0, |s| s.variant_required_param_cells.len());
        if let Some(prior) = &entry.summary {
            for read in &prior.variant_required_param_cells {
                if !reads.contains(read) {
                    reads.push(read.clone());
                }
            }
        }
        if reads.len() == previous_len {
            return;
        }
        reads.sort_unstable();
        entry.summary = Some(Rc::new(summary));
        for &caller in &entry.callers {
            if !self.pending.contains(&caller) {
                self.pending.push_back(caller);
            }
        }
    }
}

impl ResourceCheckEngine<'_> {
    /// 呼び出し側の分岐や再代入を処理済みの候補集合から、仮引数の初期状態を作る。
    /// さらに別の関数へ転送する場合は、必要条件が増加するたびに転送元を再検査する。
    pub(in crate::resource) fn callback_read_summary(
        &self,
        name: &str,
        args: &[Place],
        aliases: &FunctionAliasTable,
    ) -> Option<Rc<Summary>> {
        if args.is_empty() || !args.iter().any(|arg| !aliases.functions(arg).is_empty()) {
            return None;
        }
        let summaries = self.raw_init_summaries;
        let function = summaries.read_inputs(name)?.function();
        let bindings = aliases.call_bindings(&function.params, args)?;
        let work = &summaries.callback_reads.0;
        let index = {
            let mut work = work.borrow_mut();
            let index = work.request(name, bindings);
            if work.current.is_some() {
                return work.entries[index].summary.clone();
            }
            index
        };
        loop {
            let next = work.borrow_mut().next();
            let Some((name, bindings, ancestors)) = next else { break };
            let function = summaries.read_inputs(&name).expect("registered callback").function();
            let recursive = ancestors.iter().map(String::as_str).collect::<Vec<_>>();
            let summary = function_raw_cell_initialization_summary(
                function,
                self.types,
                self.raw_alias_summaries,
                self.i32_scalar_summaries,
                summaries,
                self.collection_slot_summaries,
                &recursive,
                Some(bindings),
            );
            work.borrow_mut().finish(summary, summaries.get(&name));
        }
        let result = work.borrow().entries[index].summary.clone();
        result
    }
}
