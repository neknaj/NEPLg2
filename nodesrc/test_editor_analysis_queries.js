"use strict";

const assert = require("node:assert/strict");

function checkDefinitions(bridge) {
    const text = "😀 run 2 run // doc";
    const activePath = "/main.nepl";
    const here = { file_path: activePath, start: 5, end: 8 };
    const there = { file_path: activePath, start: 11, end: 14 };
    const imported = { file_path: "/lib.nepl", start: 51, end: 54 };
    const local = { id: 0, name: "run", kind: "fn", span: there };
    const foreign = { id: 3, name: "run", kind: "fn", span: imported };
    const resolve = {
        definitions: [local, foreign],
        references: [
            { name: "run", resolved_def_id: 3, span: here },
            { name: "run", resolved_def_id: 3, span: imported },
            { name: "run", resolved_def_id: 0, span: there },
        ],
    };
    const lex = { tokens: [
        { kind: "DocComment", span: { start: 15, end: 21 } },
        { kind: "Ident", span: here }, { kind: "Ident", span: there },
        { kind: "Eof", span: { start: 21, end: 21 } },
    ] };
    const first = { token_index: 1, name: "run", resolved_def_id: 3, candidate_def_ids: [3, 0] };
    const second = { token_index: 2, name: "run", resolved_def_id: 0, candidate_def_ids: [0] };
    const snapshot = resolution => ({
        activePath, resolve, lex,
        semantics: {
            token_resolution: [resolution, second],
            token_semantics: [{ token_index: 1, inferred_type: "i32", arg_index: 1, arg_span: { start: 9, end: 10 } }],
        },
    });
    const compact = bridge.createAnalysisQueries(text, snapshot(first));
    const full = bridge.createAnalysisQueries(text, snapshot({
        ...first, candidate_definitions: [foreign, local], resolved_definition: foreign,
    }));
    for (const index of [-1, 0, 2, 3, 4, 5, 6, 9, 11, 12, 13, text.length]) {
        for (const method of ["getTokenInsight", "getHoverInfo", "getDefinitionLocation", "getOccurrences"]) {
            assert.deepEqual(compact[method](index), full[method](index), method + " " + index);
        }
    }
    const insight = compact.getTokenInsight(3);
    assert.equal(insight.tokenIndex, 1);
    assert.equal(insight.inferredType, "i32");
    assert.deepEqual(insight.argSpan, { start: 7, end: 8 });
    assert.deepEqual(insight.definitionCandidates.map(d => d.filePath), ["/lib.nepl", activePath]);
    assert.equal(compact.getTokenInsight(6), null);
    assert.equal(compact.getTokenInsight(13).tokenKind, "DocComment");
    assert.equal(compact.getTokenInsight(text.length), null);
    assert.deepEqual(compact.getDefinitionLocation(4).targetByteRange, { startByte: 51, endByte: 54 });
    assert.equal(compact.getDefinitionLocation(4).targetRange, null);
    assert.deepEqual(compact.getDefinitionLocation(9).targetRange, { startIndex: 9, endIndex: 12 });
    assert.deepEqual(compact.getOccurrences(4), [{ startIndex: 3, endIndex: 6 }]);
    assert.deepEqual(compact.getOccurrences(9), [{ startIndex: 9, endIndex: 12 }]);
    insight.tokenSpan.endIndex = 999;
    compact.getOccurrences(3)[0].endIndex = 999;
    assert.equal(compact.getTokenInsight(3).tokenSpan.endIndex, 6);
    assert.equal(compact.getOccurrences(3)[0].endIndex, 6);

    const sameName = snapshot({ ...first, resolved_def_id: 7, candidate_definitions: [] });
    assert.deepEqual(bridge.getOccurrencesFromAnalysis(text, sameName, 4), []);
    assert.equal(bridge.getTokenInsightFromAnalysis(text, sameName, 4).definitionCandidates.length, 2);
    sameName.semantics.token_resolution[0].resolved_def_id = null;
    assert.deepEqual(bridge.getOccurrencesFromAnalysis(text, sameName, 4), [
        { startIndex: 3, endIndex: 6 }, { startIndex: 9, endIndex: 12 },
    ]);

    const overlapping = { lex: { tokens: [
        { kind: "Ident", span: here }, { kind: "Other", span: { start: 0, end: 10 } },
    ] } };
    assert.equal(bridge.getTokenInsightFromAnalysis(text, overlapping, 3).tokenKind, "Ident");
}

// 名前解決の先頭候補と、実際の呼び出しで選んだ定義が異なる。
// 修飾名は参照全体、カーソルは最後の識別子の範囲で照合する。
function checkOverloads(bridge) {
    const text = 'lib::run "😀" lib::run 2 lib::run "雪"';
    const activePath = "/demo.nepl";
    const starts = Array.from(text.matchAll(/lib::run/g), match => match.index);
    const span = (start, end) => ({
        file_path: activePath,
        start: Buffer.byteLength(text.slice(0, start)),
        end: Buffer.byteLength(text.slice(0, end)),
    });
    const refs = starts.map(i => span(i, i + 8));
    const ranges = starts.map(i => ({ startIndex: i, endIndex: i + 8 }));
    for (const order of [[0, 4], [4, 0]]) {
        const references = refs.map(value => ({
            name: "lib::run", span: value, resolved_def_id: order[0],
        }));
        const token_resolution = [4, 0, 4].map((id, i) => ({
            name: "lib::run", token_index: i, ref_span: { ...refs[i] },
            candidate_def_ids: order, resolved_def_id: id,
        }));
        const queries = bridge.createAnalysisQueries(text, {
            activePath,
            lex: { tokens: starts.map(i => ({ kind: "Ident", span: span(i + 5, i + 8) })) },
            resolve: { references, definitions: order.map(id => ({
                id, name: "run", kind: "fn", span: { file_path: "/lib.nepl", start: 10 + id, end: 13 + id },
            })) },
            semantics: { token_resolution },
        });
        assert.deepEqual(queries.getOccurrences(starts[0] + 6), [ranges[0], ranges[2]]);
        assert.deepEqual(queries.getOccurrences(starts[1] + 6), [ranges[1]]);
        assert.deepEqual(queries.getOccurrences(starts[2] + 6), [ranges[0], ranges[2]]);
        assert.equal(queries.getDefinitionLocation(starts[1] + 6).targetByteRange.startByte, 10);
        assert.equal(queries.getDefinitionLocation(starts[2] + 6).targetByteRange.startByte, 14);
    }
}

function checkReuse(bridge) {
    const reads = {};
    const count = key => { reads[key] = (reads[key] || 0) + 1; };
    const source = new String("run 2 3");
    source.codePointAt = i => { count("text"); return String.prototype.codePointAt.call(source, i); };
    const span = { start: 0, end: 3 };
    const queries = bridge.createAnalysisQueries(source, {
        lex: { tokens: [{ get span() { count("lex"); return span; } }] },
        resolve: {
            definitions: [{ get id() { count("id"); return 1; }, name: "run", kind: "fn", span }],
            references: [{ name: "run", resolved_def_id: 1, get span() { count("references"); return span; } }],
        },
        semantics: {
            token_resolution: [{ get token_index() { count("resolution"); return 0; }, resolved_def_id: 1 }],
            token_semantics: [{ get token_index() { count("semantic"); return 0; }, inferred_type: "i32" }],
        },
    });
    assert.doesNotMatch(queries.getHoverInfo(0).content, /expr:/);
    const parse = { module: { root: {
        get items() { count("ast"); return [{ span: { start: 0, end: 7 } }, { span }, { span: { start: 0, end: 5 } }]; },
    } } };
    for (let i = 0; i < 64; i++) {
        queries.setParse(parse);
        assert.equal(queries.getTokenInsight(i % 3).resolvedDefId, 1);
        assert.equal(queries.getDefinitionLocation(i % 3).targetIndex, 0);
        assert.equal(queries.getOccurrences(i % 3).length, 1);
        assert.match(queries.getHoverInfo(i % 3).content, /^expr: run 2\n/);
    }
    for (const key of ["lex", "references", "resolution", "semantic", "ast"]) assert.equal(reads[key], 1, key);
    assert.equal(reads.text, source.length);
    queries.setParse({ module: { root: { span: { start: 0, end: 7 } } } });
    assert.match(queries.getHoverInfo(1).content, /^expr: run 2 3\n/);
    queries.setParse(null);
    assert.doesNotMatch(queries.getHoverInfo(1).content, /expr:/);
    assert.equal(reads.text, source.length);
}

module.exports = function checkAnalysisQueries(bridge) {
    checkDefinitions(bridge);
    checkOverloads(bridge);
    checkReuse(bridge);
};

if (require.main === module) {
    const { pathToFileURL } = require("node:url");
    const path = require("node:path");
    const bridge = path.resolve(__dirname, "../web/dist_ts/editor-core/language-analysis.js");
    import(pathToFileURL(bridge).href).then(module.exports).catch(error => {
        console.error(error);
        process.exitCode = 1;
    });
}
