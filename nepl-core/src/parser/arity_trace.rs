//! 標準ライブラリの構文解析中に参照した型コンストラクタの引数の個数を記録する。
//! 宣言の追加と参照を同じ順序で照合するため、別のスコープで未使用の宣言が
//! 増減しても、式の区切りが変化しない構文木を再利用できる。

use super::{member_tail, push_type_arity_hint, Parser};
use alloc::string::{String, ToString};
use alloc::vec::Vec;

#[derive(serde::Serialize, serde::Deserialize)]
enum Event {
    Declare(String, usize),
    Read(String, usize),
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
pub(crate) struct ArityTrace {
    events: Vec<Event>,
}

fn arity(hints: &[(String, usize)], name: &str) -> usize {
    let tail = member_tail(name);
    for (known, count) in hints.iter().rev() {
        if known == name || known == tail {
            return *count;
        }
    }
    0
}

impl ArityTrace {
    fn read(&mut self, name: &str, count: usize) {
        // 連続する参照の間で宣言が変わらなければ、同じ型を一度だけ記録する。
        for event in self.events.iter().rev() {
            match event {
                Event::Declare(_, _) => break,
                Event::Read(known, _) if known == name => return,
                _ => {}
            }
        }
        self.events.push(Event::Read(name.to_string(), count));
    }

    pub(crate) fn matches(&self, hints: &[(String, usize)]) -> bool {
        let mut hints = hints.to_vec();
        for event in &self.events {
            match event {
                Event::Declare(name, count) => {
                    push_type_arity_hint(&mut hints, name.clone(), *count)
                }
                Event::Read(name, count) if arity(&hints, name) != *count => return false,
                Event::Read(_, _) => {}
            }
        }
        true
    }
}

impl Parser {
    pub(super) fn register_type_arity_hint(&mut self, name: &str, count: usize) {
        if let Some(trace) = &mut self.arity_trace {
            trace
                .get_mut()
                .events
                .push(Event::Declare(name.to_string(), count));
        }
        push_type_arity_hint(&mut self.type_arity_hints, name.to_string(), count);
    }

    pub(super) fn neplg21_type_arity(&self, name: &str) -> usize {
        let value = arity(&self.type_arity_hints, name);
        if let Some(trace) = &self.arity_trace {
            trace.borrow_mut().read(name, value);
        }
        value
    }
}
