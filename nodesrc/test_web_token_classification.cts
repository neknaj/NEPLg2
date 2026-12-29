// NEPL_EDITOR_BASELINE_DIST を指定すると、同じ入力を以前の Web 配布物でも解析し、
// 診断、定義番号、各字句の分類を含む返却値を全項目で比較する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { test }: typeof import("node:test") = require("node:test");
const { loadCompilerFromCandidates, loadCompilerFromDist } = require("./compiler_loader.js");
const { candidateDistDirs } = require("./util_paths.js");

const entry = "/src/main.nepl";
const dependency = "/src/convert.nepl";
const source = String.raw`#entry main
#target core
#no_prelude
#import "./convert" as *
// 日本語と補助文字 𠮷
fn main %fn void i32 \void:
    let result %i32 convert 41
    result
`;
const functions = [
    String.raw`pub fn convert %fn bool bool \value: value`,
    String.raw`pub fn convert %fn i32 i32 \value: value`,
];

test("依存先の定義と呼出位置を区別し、宣言順や型エラーが変わっても全件 API と照合する", async () => {
    const { api } = process.env.NEPL_DIST
        ? await loadCompilerFromDist(process.env.NEPL_DIST)
        : await loadCompilerFromCandidates(candidateDistDirs());
    const baseline = process.env.NEPL_EDITOR_BASELINE_DIST
        ? (await loadCompilerFromDist(process.env.NEPL_EDITOR_BASELINE_DIST)).api : null;
    if (baseline) assert.notEqual(api, baseline, "expected distinct Web distributions");
    const previous = baseline ? new baseline.CompilerSession() : null;
    const session = new api.CompilerSession();
    try {
        for (const declarations of [functions, [...functions].reverse()]) {
            const files = { [dependency]: declarations.join("\n") + "\n" };
            for (const text of [source, source.replace("convert 41", "convert \"bad\"")]) {
                const full = api.analyze_semantics_with_vfs(entry, text, files);
                if (baseline) {
                    assert.deepEqual(full, baseline.analyze_semantics_with_vfs(entry, text, files));
                }
                const preparedResult = session.analyze_and_prepare_with_vfs(entry, text, files);
                if (previous) {
                    assert.deepEqual(preparedResult, previous.analyze_and_prepare_with_vfs(entry, text, files));
                }
                const { prepared_wasm, ...prepared } = preparedResult;
                assert.deepEqual(prepared, full);
                const editor = session.analyze_editor_with_vfs(entry, text, files);
                if (previous) {
                    assert.deepEqual(editor, previous.analyze_editor_with_vfs(entry, text, files));
                }
                assert.deepEqual(editor.prepared_wasm, prepared_wasm);
                assert.deepEqual(editor.diagnostics, full.diagnostics);
                assert.deepEqual(editor.tokens, full.tokens);
                assert.deepEqual(editor.token_classifications, full.token_classifications);
                assert.equal(editor.ok, text === source, JSON.stringify(editor.diagnostics));
                if (!editor.ok) {
                    assert.equal(prepared_wasm, undefined);
                    assert.ok(editor.diagnostics.some((d: any) => d.severity === "error" && d.primary.file_path === entry));
                    continue;
                }
                const token = editor.tokens.findIndex((t: any) => t.value === "convert");
                assert.ok(token >= 0);
                const row = editor.token_classifications.find((item: any) => item.token_index === token);
                assert.equal(row.role, "function_name");
                assert.equal(row.span.file_path, entry);
                const selected = editor.token_resolution.find((item: any) => item.token_index === token);
                assert.equal(selected.candidate_def_ids.length, 2);
                const def = editor.name_resolution.definitions.find((item: any) => item.id === selected.resolved_def_id);
                assert.equal(def.span.file_path, dependency);
                assert.equal(def.span.start_line, declarations.indexOf(functions[1]));
                assert.deepEqual(def, full.token_resolution.find((item: any) => item.token_index === token).resolved_definition);
            }
        }
    } finally {
        session.free();
        previous?.free();
    }
});
