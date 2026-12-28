//! ブラウザと同じセッションで、初回、セッションの再作成、編集、同一入力を区別する。
use std::env;
use std::fmt::Write;
use std::fs;
use std::path::PathBuf;
use std::time::Instant;

use nepl_web::CompilerSession;

const ENTRY: &str = "/virtual/benchmark.nepl";

fn main() -> Result<(), String> {
    // 再帰的な型を含む入力も CLI と同じスタック容量で扱う。
    std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(measure)
        .map_err(|e| e.to_string())?
        .join()
        .map_err(|_| "compiler thread failed".to_owned())?
}

fn measure() -> Result<(), String> {
    let args: Vec<PathBuf> = env::args_os().skip(1).map(PathBuf::from).collect();
    let [original, modified, dir] = args.as_slice() else {
        return Err("expected ENTRY.nepl EDIT.nepl OUTPUT_DIR".into());
    };
    let original = fs::read_to_string(original).map_err(|e| e.to_string())?;
    let modified = fs::read_to_string(modified).map_err(|e| e.to_string())?;
    if original == modified {
        return Err("the edit must change the source".into());
    }
    let rounds = env::var("NEPL_BENCH_ROUNDS")
        .unwrap_or_else(|_| "3".to_owned())
        .parse::<usize>()
        .ok()
        .filter(|n| (1..=100).contains(n))
        .ok_or_else(|| "expected 1 to 100 fresh sessions".to_owned())?;
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let mut session = CompilerSession::new();
    let mut outputs = Vec::new();
    let mut samples = String::new();
    for i in 0..rounds + 3 {
        let (phase, input) = if i == 0 {
            ("first", &original)
        } else if i <= rounds {
            session = CompilerSession::new();
            ("fresh", &original)
        } else if i == rounds + 1 {
            ("edit", &modified)
        } else {
            ("repeat", &modified)
        };
        let start = Instant::now();
        let wasm = session.compile_in_memory(ENTRY, input, "release")?;
        let ms = start.elapsed().as_secs_f64() * 1_000.0;
        if i > 0 {
            samples.push(',');
        }
        write!(
            samples,
            "{{\"phase\":\"{phase}\",\"ms\":{ms},\"bytes\":{},\"stats\":{}}}",
            wasm.len(),
            session.loader_cache_stats_json(),
        )
        .unwrap();
        outputs.push(wasm);
    }
    let fresh = CompilerSession::new().compile_in_memory(ENTRY, &modified, "release")?;
    for (i, wasm) in outputs.iter().enumerate() {
        let reference = if i <= rounds { &outputs[0] } else { &fresh };
        if wasm != reference {
            return Err(format!("inconsistent output at iteration {i}"));
        }
        fs::write(dir.join(format!("{i}.wasm")), wasm).map_err(|e| e.to_string())?;
    }
    let result = format!("{{\"samples\":[{samples}]}}\n");
    fs::write(dir.join("result.json"), result).map_err(|e| e.to_string())
}
