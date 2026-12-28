// 計時に使うソースを読み、検査専用の複製にだけカウンタを挿入する。
// 各処理を行った直後に加算し、順列の数から他の値を推定しない。
import assert from "node:assert/strict";
import { mkdirSync, readFileSync, realpathSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { reference, type Counts } from "./variants.mts";

const languages = ["nepl", "c", "rs"] as const;
type Language = typeof languages[number];
const counters = ["permutations", "copies", "flips", "swaps", "shifts", "rotations"] as const;
const fields = [...counters, "checksum", "maximum"] as const;
type Field = typeof fields[number];
const points: Record<typeof counters[number], Record<Language, string>> = {
    permutations: {
        nepl: "let mut first unwrap v::get cells 0",
        c: "int32_t first = item(cells, cell_count, 0);",
        rs: "let mut first = cells[0] as usize;",
    },
    copies: {
        nepl: "v::replace cells add work copy unwrap v::get cells copy",
        c: "replace(cells, cell_count, work + i, value);",
        rs: "replace(&mut cells, work + i, value);",
    },
    flips: {
        nepl: "set flips add flips 1",
        c: "++flips;",
        rs: "flips += 1;",
    },
    swaps: {
        nepl: "v::replace cells add work right value",
        c: "replace(cells, cell_count, work + right, value);",
        rs: "replace(&mut cells, work + right, value);",
    },
    shifts: {
        nepl: "v::replace cells i unwrap v::get cells add i 1",
        c: "replace(cells, cell_count, i, next);",
        rs: "replace(&mut cells, i, next);",
    },
    rotations: {
        nepl: "v::replace cells level head",
        c: "replace(cells, cell_count, level, head);",
        rs: "replace(&mut cells, level, head);",
    },
};
const init = { nepl: "let mut checksum 0", c: "int32_t checksum = 0;", rs: "let mut checksum = 0;" };
const result = {
    nepl: "add mul checksum 128 maximum",
    c: "return checksum * 128 + maximum;",
    rs: "checksum * 128 + maximum",
};

function variable(field: Field) {
    return field === "checksum" || field === "maximum" ? field : "count_" + field;
}

// -1 は入力または領域確保の失敗、-2 から -9 は最初に不一致となった項目、-10 は未指定の入力。
// 各入力で全項目が一致した場合だけ、計時時と同じ値を返す。
function comparisons(lang: Language, expected: readonly Counts[]): string[] {
    const lines: string[] = [];
    const condition = (expression: string) => lang === "c" ? "(" + expression + ")" : expression;
    if (lang === "nepl") lines.push("let mut status -10");
    for (const row of expected) {
        if (lang === "nepl") {
            lines.push("if eq n " + row.n + ":", "    then:", "        set status 0");
        } else {
            lines.push("if " + condition("n == " + row.n) + " {");
        }
        for (const [i, field] of fields.entries()) {
            const value = row[field];
            assert.ok(Number.isInteger(value) && value >= -2147483648 && value <= 2147483647, field);
            const code = -2 - i;
            if (lang === "nepl") {
                lines.push("        if and eq status 0 ne " + variable(field) + " " + value + ":",
                    "            then: set status " + code, "            else: unit");
            } else {
                lines.push("    if " + condition(variable(field) + " != " + value) + " { return " + code + "; }");
            }
        }
        if (lang === "nepl") lines.push("    else: unit");
        else lines.push("    return checksum * 128 + maximum;", "}");
    }
    lines.push(lang === "nepl" ? "if eq status 0 " + result.nepl + " status" : lang === "c" ? "return -10;" : "-10");
    return lines;
}

export function instrumentCompiled(lang: Language, source: string, expected: readonly Counts[]): string {
    assert.ok(expected.length > 0);
    assert.equal(new Set(expected.map(row => row.n)).size, expected.length, "duplicate n");
    for (const { n } of expected) assert.ok(Number.isInteger(n) && n >= 1 && n <= 10);
    const lines = source.split(/\r?\n/);
    // 注目する行が消えたり複数の箇所に現れたりしたら、挿入位置を推測せずに検査を止める。
    function edit(marker: string, replacement: string[]) {
        const matches = lines.flatMap((line, i) => line.trim() === marker ? [i] : []);
        assert.equal(matches.length, 1, lang + " expected one line matching " + marker);
        const i = matches[0];
        const indent = lines[i].slice(0, lines[i].indexOf(marker));
        lines.splice(i, 1, ...replacement.map(line => indent + line));
    }
    edit(init[lang], [init[lang], ...counters.map(field => {
        const name = variable(field);
        if (lang === "nepl") return "let mut " + name + " 0";
        return lang === "c" ? "int32_t " + name + " = 0;" : "let mut " + name + " = 0_i32;";
    })]);
    for (const field of counters) {
        const site = points[field][lang];
        const name = variable(field);
        edit(site, [site, lang === "nepl" ? "set " + name + " add " + name + " 1" : name + " += 1;"]);
    }
    edit(result[lang], comparisons(lang, expected));
    return lines.join("\n");
}

export function assertCompiledResult(actual: number, expected: Counts) {
    const reason = actual === -1 ? "input or allocation" : actual === -10 ? "unlisted input"
        : fields[-2 - actual] ?? "encoded result";
    assert.equal(actual, expected.checksum * 128 + expected.maximum, "n=" + expected.n + " " + reason);
}

function generate(dir: string, expected: readonly Counts[]) {
    const source = fileURLToPath(new URL("./", import.meta.url));
    mkdirSync(dir, { recursive: true });
    assert.notEqual(realpathSync(dir), realpathSync(source), "choose a separate output directory");
    const outputs = languages.map(lang => {
        const name = "main." + lang;
        return { name, data: instrumentCompiled(lang, readFileSync(join(source, name), "utf8"), expected) };
    });
    for (const { name, data } of outputs) writeFileSync(join(dir, name), data, "utf8");
    writeFileSync(join(dir, "expected.json"), JSON.stringify(expected, null, 2) + "\n", "utf8");
}

function verify(file: string, expected: readonly Counts[]) {
    const module = new WebAssembly.Module(readFileSync(file));
    assert.deepEqual(WebAssembly.Module.imports(module), [], file);
    const exports = new WebAssembly.Instance(module).exports;
    const fannkuch = exports.fannkuch ?? exports.main;
    assert.equal(typeof fannkuch, "function", file);
    const run = fannkuch as (n: number) => number;
    assert.equal(run.length, 1, file + " expected one runtime argument");
    for (const n of [0, 11]) assert.equal(run(n), -1, file + " invalid input n=" + n);
    // 計時用の Wasm が誤って渡された場合には、対象外の入力に対する応答で検出する。
    assert.equal(run(1), -10, file + " missing counter checks");
    for (const row of expected) {
        const actual = run(row.n);
        assertCompiledResult(actual, row);
        console.log(JSON.stringify({ file, expected: row, result: actual, verified: true }));
    }
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
    const args = process.argv.slice(2);
    const checking = args[0] === "--verify";
    assert.ok(checking ? args.length > 1 : args.length === 1,
        "compiled-checks.mts <output-directory> or compiled-checks.mts --verify <file.wasm> ...");
    const expected = [7, 10].map(n => reference(n));
    if (checking) {
        for (const file of args.slice(1)) verify(file, expected);
    } else {
        generate(resolve(args[0]), expected);
    }
}
