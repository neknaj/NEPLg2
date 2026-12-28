// 共通の生成器に届いた IR の内容で、選択した入力だけに出力失敗を注入する。
// CLI の診断、各言語の構文処理、IR の検証器、通常の Wasm 出力には手を加えない。
const fs: typeof import("node:fs") = require("node:fs");
const path: typeof import("node:path") = require("node:path");
const { compileBytes }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");
const { rpnSources }: import("./compiler_sources.cts").CompilerSources = require("./compiler_sources.cts");
const { loadStdlibVfsFromFs } = require("./stdlib_vfs_cache.js");

const root = path.resolve(__dirname, "..");
const output = "/stdlib/compiler/backend/wasm/module.nepl";
const inputs = {
    identity: String.raw`#entry id
#target core
fn id %fn i32 i32 \x: x
`,
    indirect: String.raw`#entry run
#target core
fn id %fn i32 i32 \x: x
fn run %fn i32 i32 \x: apply @id x
fn apply %fn fn i32 i32 fn i32 i32 \f\x: f x
`,
    direct: String.raw`#entry run
#target core
fn run %fn void i32 \void: id 42
fn id %fn i32 i32 \x: x
`,
    invalid: String.raw`#entry run
#target core
fn run %fn i32 i32 \x: missing x
`,
};

// 名前を変えるのは仮想ファイル内の定義一つだけである。宣言が変わった場合は検査箇所を再確認する。
function instrument(source: string) {
    const head = /^fn write (?=%fn Image fn bool Result ByteBuf WasmError )/gm;
    if (source.match(head)?.length !== 1) throw new Error("Cannot identify the shared Wasm emission function.");
    return source.replace(head, "fn measured_output ") + String.raw`
fn write %fn Image fn bool Result ByteBuf WasmError \image\indirect:
    match image:
        Image::Single item:
            if and eq single::arity item.function 1 eq single::len item.function 2:
                then: Result::Err WasmError::TooLarge
                else: measured_output image indirect
        Image::Module program:
            let entry ir::entry program
            let count ir::definition_count program
            if and eq count 1 eq entry.index 0:
                then: Result::Err WasmError::TooLarge
                else:
                    if and indirect and eq count 3 eq entry.index 1:
                        then: Result::Err WasmError::LengthMismatch
                        else: measured_output image indirect
`;
}

function compilerWithFaults(name: "neplc" | "rpn/main") {
    const files: Record<string, string> = loadStdlibVfsFromFs(path.join(root, "stdlib"));
    const entry = "/examples/compiler/" + name + ".nepl";
    const source = fs.readFileSync(path.join(root, entry), "utf8");
    return compileBytes(source, {
        ...files,
        ...(name === "rpn/main" ? rpnSources() : {}),
        [output]: instrument(files[output]),
    }, false, entry);
}

const probe = { inputs, compilerWithFaults };
export type WasmRouteProbe = typeof probe;
module.exports = probe;
