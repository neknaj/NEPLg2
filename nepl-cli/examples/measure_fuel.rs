//! ホストを呼ばない Wasm の main を新しいインスタンスで繰り返し測定する。
//! wasmi の fuel の単位は処理系と設定に依存する。初期化時の消費は別に記録する。

use anyhow::{ensure, Context, Result};
use clap::Parser;
use std::{fs, num::NonZeroU32, path::PathBuf};
use wasmi::{Config, Engine, Linker, Module, Store};

#[derive(Parser)]
struct Options {
    /// A self-contained Wasm module exporting main.
    input: PathBuf,
    /// Supply a single i32 to main. Omit for a nullary entry point.
    #[arg(long, allow_negative_numbers = true)]
    arg: Option<i32>,
    /// Reject samples whose return value differs from this i32.
    #[arg(long, allow_negative_numbers = true)]
    expect: i32,
    #[arg(long, default_value = "3")]
    repeat: NonZeroU32,
    /// Maximum fuel for each instance including initialization.
    #[arg(long, default_value = "1000000000")]
    limit: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Sample {
    init: u64,
    main: u64,
    result: i32,
}

fn measure(engine: &Engine, module: &Module, arg: Option<i32>, limit: u64) -> Result<Sample> {
    let mut store = Store::new(engine, ());
    store
        .add_fuel(limit)
        .map_err(|err| anyhow::anyhow!("{err}"))?;
    let instance = Linker::new(engine)
        .instantiate(&mut store, module)?
        .start(&mut store)?;
    let init = store.fuel_consumed().context("fuel metering disabled")?;
    let result = match arg {
        Some(n) => instance
            .get_typed_func::<i32, i32>(&store, "main")?
            .call(&mut store, n)?,
        None => instance
            .get_typed_func::<(), i32>(&store, "main")?
            .call(&mut store, ())?,
    };
    let main = store.fuel_consumed().context("fuel metering disabled")? - init;
    Ok(Sample { init, main, result })
}

fn sample(
    bytes: &[u8],
    arg: Option<i32>,
    expect: i32,
    repeat: NonZeroU32,
    limit: u64,
) -> Result<Sample> {
    let mut config = Config::default();
    config.consume_fuel(true);
    let engine = Engine::new(&config);
    let module = Module::new(&engine, bytes)?;
    let first = measure(&engine, &module, arg, limit)?;
    ensure!(
        first.result == expect,
        "expected {expect}, got {}",
        first.result
    );
    for index in 2..=repeat.get() {
        let next = measure(&engine, &module, arg, limit)?;
        ensure!(
            next == first,
            "sample {index} changed from {first:?} to {next:?}"
        );
    }
    Ok(first)
}

fn main() -> Result<()> {
    let options = Options::parse();
    let bytes = fs::read(&options.input).with_context(|| options.input.display().to_string())?;
    let result = sample(
        &bytes,
        options.arg,
        options.expect,
        options.repeat,
        options.limit,
    )?;
    println!(
        r#"{{"bytes":{},"repeat":{},"result":{},"init_fuel":{},"main_fuel":{}}}"#,
        bytes.len(),
        options.repeat,
        result.result,
        result.init,
        result.main
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initialization_and_main_use_separate_counters() -> Result<()> {
        let repeat = NonZeroU32::new(3).unwrap();
        let wasm = wat::parse_str(
            r#"(module
            (global $n (mut i32) (i32.const 0))
            (func $init (global.set $n (i32.const 7))) (start $init)
            (func (export "main") (result i32)
                (global.set $n (i32.add (global.get $n) (i32.const 1)))
                (global.get $n)))"#,
        )?;
        let measured = sample(&wasm, None, 8, repeat, 1000)?;
        assert!(measured.init > 0 && measured.main > 0);
        let total = measured.init + measured.main;
        assert_eq!(sample(&wasm, None, 8, repeat, total)?, measured);
        assert!(sample(&wasm, None, 8, repeat, total - 1).is_err());
        assert!(sample(&wasm, None, 7, repeat, total).is_err());
        Ok(())
    }

    #[test]
    fn arguments_and_traps_are_checked() -> Result<()> {
        let repeat = NonZeroU32::new(2).unwrap();
        let wasm = wat::parse_str(
            r#"(module
            (func (export "main") (param i32) (result i32)
                (i32.div_s (i32.const 42) (local.get 0))))"#,
        )?;
        let measured = sample(&wasm, Some(-2), -21, repeat, 1000)?;
        assert_eq!(measured.init, 0);
        assert!(sample(&wasm, Some(0), 0, repeat, 1000).is_err());
        assert!(sample(&wasm, None, 42, repeat, 1000).is_err());
        Ok(())
    }
}
