# 配列の境界検査とループの最適化

[NEPL](main.nepl)、[Rust](main.rs)、[C](main.c) の `run` は、実行時に `mode`、`length`、`index` の順に `i32` を受け取る。同じ生成物で複数の値を検査する。要素 `i` の値は `17i + 3` である。`length + 1` 個の領域を予約し、先頭の `length` 個だけを初期化する。

## 戻り値

| mode | length | index | 期待値 | 対象 |
|---:|---:|---:|---:|---|
| 0 | 0 | 0 | 0 | 空配列の和 |
| 0 | 4 | −1 | 114 | 全要素の和。外部の添字は使用しない |
| 0 | 4096 | 2147483647 | 142583808 | 許容する最大長の和 |
| 1 | 4 | 0 | 3 | 先頭 |
| 1 | 4 | 3 | 54 | 末尾 |
| 1 | 4 | 4 | −1 | 容量内の未初期化位置 |
| 1 | 0 | 0 | −1 | 空配列 |
| 1 | 4 | −1 | −1 | 負の添字 |
| 1 | 4 | 1073741824 | −1 | バイト位置の下位 32 ビットが先頭と一致する添字 |
| 1 | 4097 | 0 | −2 | 長さの上限超過 |

`mode` は 0 または 1、`length` は 0 以上 4096 以下とする。これを外れた入力には −2、確保または初期化の失敗には −3 を返す。最大長でも和は `i32` に収まる。C では要素のアドレス計算に先立って負数と上限を検査する。

## 生成物の照合

リポジトリのルートで実行する。Windows x64 用の Clang、Rust の `wasm32-unknown-unknown`、wasi-sdk の `WASI_SYSROOT`、ビルド済みの `nepl-cli` を用いる。

```powershell
[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false)
$OutputEncoding = [Console]::OutputEncoding
$src = 'benchmarks/bounds'
$out = 'tmp/bounds'
New-Item -ItemType Directory -Force -Path $out | Out-Null
$cli = 'target/release/nepl-cli.exe'
$triple = (rustc -vV | Select-String '^host: (.+)$').Matches[0].Groups[1].Value
$lld = Join-Path (rustc --print sysroot) "lib/rustlib/$triple/bin/rust-lld.exe"

& $cli -i "$src/main.nepl" --stdlib-root stdlib --profile release --target core --emit wasm,wat -o "$out/direct"
& $cli -i "$src/main.nepl" --stdlib-root stdlib --profile release --target llvm-windows --emit llvm --llvm-library -o "$out/nepl"
clang --target=wasm32-unknown-unknown -Wno-override-module -O3 -mbulk-memory -c "$out/nepl.ll" -o "$out/nepl.o"
& $lld -flavor wasm --no-entry --export=run "$out/nepl.o" -o "$out/nepl.wasm"

rustc --edition=2021 --target wasm32-unknown-unknown --crate-type cdylib -C opt-level=3 -C panic=abort "$src/main.rs" -o "$out/rust.wasm"
clang --target=wasm32-wasip1 --sysroot=$env:WASI_SYSROOT -O3 -c "$src/main.c" -o "$out/c.o"
& $lld -flavor wasm --no-entry --export=run "$out/c.o" "$env:WASI_SYSROOT/lib/wasm32-wasip1/libc.a" -o "$out/c.wasm"

node "$src/check.mts" "$out/direct.wasm" "$out/nepl.wasm" "$out/rust.wasm" "$out/c.wasm"
```

[実行検査](check.mts) は取得結果と和を独立の式で求め、各 Wasm の戻り値と照合する。配列長 32 以下の検査対象では全要素を照合する。確保失敗の注入は対象外である。

## 最適化の判定

Windows x64 の最適化後の LLVM IR を比較する場合は、次のファイルを生成する。

```powershell
clang --target=x86_64-pc-windows-msvc -O3 -S -emit-llvm "$out/nepl.ll" -o "$out/nepl-opt.ll"
clang --target=x86_64-pc-windows-msvc -O3 -S -emit-llvm "$src/main.c" -o "$out/c-opt.ll"
rustc --edition=2021 --target x86_64-pc-windows-msvc --crate-type lib -C opt-level=3 -C panic=abort --emit=llvm-ir "$src/main.rs" -o "$out/rust-opt.ll"
```

- 全要素の和では、添字は 0 から始まり、読み取り時に論理長未満である。ループ条件と同じ事実を確認する分岐や失敗値の選択が、読み取りごとに残るかを調べる。ループの継続条件は必要である。
- 外部の添字では、下限と上限の両方を満たす場合だけ読み取りが成立する。符号なし比較 1 回で両方を検査できる。検査位置が移動した場合は、範囲外の入力で読み取りに到達しないことを制御フローから確認する。
- NEPL の [`get`](../../stdlib/alloc/collections/vec/query/get.nepl) は添字に加え、[格納領域の整合性](../../stdlib/alloc/collections/vec/invariant.nepl)も検査する。呼び出し先、初期化処理、ループ終端、ベクトル化の端数処理、Wasm の線形メモリ検査を区別する。
- 配列自体の消去やループの統合が起きた場合、その事実を記録する。分岐の個数、Wasm のサイズ、実行時間だけでは、個々の添字検査の除去を判定できない。二つのモードは読み出し回数が異なり、いずれも確保、初期化、解放を含む。
