// 順列を再帰で列挙し、計時対象の繰り上がり処理と独立に各操作の回数を求める。
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { fileURLToPath } from "node:url";

export type Counts = {
    n: number, permutations: number, copies: number, flips: number, swaps: number,
    shifts: number, rotations: number, checksum: number, maximum: number,
};

export function reference(n: number): Counts {
    assert.ok(Number.isInteger(n) && n >= 1 && n <= 10);
    let permutations = 1;
    for (let i = 2; i <= n; ++i) permutations *= i;
    // 先頭が 0 の (n-1)! 通りを除き、n 要素ずつコピーする。
    const copies = (permutations - permutations / n) * n;
    let shifts = 0, rotations = 0, turns = permutations;
    for (let level = 1; level < n; ++level) {
        // 最後の一周も含め、長さ level+1 の区間は n!/level! 回転する。
        turns /= level;
        rotations += turns;
        shifts += level * turns;
    }

    const order = Int32Array.from({ length: n }, (_, i) => i);
    const work = new Int32Array(n);
    const prefix = Array.from({ length: n }, (_, i) => work.subarray(0, i + 1));
    let visited = 0, flips = 0, swaps = 0, checksum = 0, maximum = 0;
    function visit(size: number) {
        if (size > 1) {
            for (let turn = 0; turn < size; ++turn) {
                visit(size - 1);
                const head = order[0];
                order.copyWithin(0, 1, size);
                order[size - 1] = head;
            }
            return;
        }
        work.set(order);
        let count = 0;
        while (work[0] !== 0) {
            const part = prefix[work[0]];
            swaps += Math.floor(part.length / 2);
            part.reverse();
            ++count;
        }
        flips += count;
        checksum += visited % 2 === 0 ? count : -count;
        maximum = Math.max(maximum, count);
        ++visited;
    }
    visit(n);
    assert.equal(visited, permutations);
    if (n === 7) assert.deepEqual([checksum, maximum], [228, 16]);
    if (n === 10) assert.deepEqual([checksum, maximum], [73196, 38]);
    return { n, permutations, copies, flips, swaps, shifts, rotations, checksum, maximum };
}

const points = {
    permutations: ["let first = cells[0];", "first = cells[0]"],
    copies: ["cells[work + copy] = cells[copy];", "cells[work + copy] = cells[copy]"],
    flips: ["++flips;", "flips += 1"],
    swaps: ["cells[work + right] = value;", "cells[work + right] = value"],
    shifts: ["cells[i] = cells[i + 1];", "cells[i] = cells[i + 1]"],
    rotations: ["cells[level] = head;", "cells[level] = head"],
};

// 測定用の関数を複製し、各処理の直後に検査用の加算を挿入する。
export function instrumentManaged(lang: "js" | "py", source: string) {
    const js = lang === "js";
    const lines = source.replaceAll("\r\n", "\n").split("\n");
    function position(statement: string) {
        const matches = lines.flatMap((line, i) => line.trim() === statement ? [i] : []);
        assert.equal(matches.length, 1, "expected one statement " + statement);
        const index = matches[0];
        return { index, indent: lines[index].slice(0, lines[index].indexOf(statement)) };
    }
    const init = position(js ? "let checksum = 0;" : "checksum = 0");
    const keys = Object.keys(points);
    lines.splice(init.index, 0, ...keys.map(key => init.indent + (js ? "let " : "") + "seen_" + key + (js ? " = 0;" : " = 0")));
    for (const [key, pair] of Object.entries(points)) {
        const { index, indent } = position(pair[js ? 0 : 1]);
        lines.splice(index + 1, 0, indent + "seen_" + key + (js ? " += 1;" : " += 1"));
    }
    const result = "checksum * 128 + maximum";
    const { index, indent } = position("return " + result + (js ? ";" : ""));
    const fields = keys.map(key => '"' + key + '": seen_' + key).join(", ");
    lines[index] = indent + 'return {"result": ' + result + ', "counts": {"n": n, ' + fields
        + ', "checksum": checksum, "maximum": maximum}}' + (js ? ";" : "");
    return lines.join("\n");
}

type Checked = { result: number, counts: Counts } | number;
function verify(inputs: number[]) {
    const js = instrumentManaged("js", readFileSync(new URL("./main.cjs", import.meta.url), "utf8"));
    const py = instrumentManaged("py", readFileSync(new URL("./main.py", import.meta.url), "utf8"));
    const pkg = { exports: {} as { fannkuch: (n: number) => Checked } };
    new Function("module", js)(pkg);
    const python = process.env.PYTHON || "python";
    const values = [0, 11, ...inputs];
    const program = py + "\nimport json, sys\nprint(json.dumps([fannkuch(int(n)) for n in sys.argv[1:]]))\n";
    const results: Checked[] = JSON.parse(execFileSync(python, ["-X", "utf8", "-c", program, ...values.map(String)],
        { encoding: "utf8", windowsHide: true }));
    assert.equal(results.length, values.length);
    for (const [i, n] of values.entries()) {
        const counts = n >= 1 && n <= 10 ? reference(n) : undefined;
        const expected = counts ? { result: counts.checksum * 128 + counts.maximum, counts } : -1;
        assert.deepEqual(pkg.exports.fannkuch(n), expected, "JavaScript n=" + n);
        assert.deepEqual(results[i], expected, "Python n=" + n);
        if (counts) console.log(JSON.stringify(counts));
    }
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
    const inputs = process.argv.slice(2).map(Number);
    if (!inputs.length) inputs.push(7, 10);
    assert.ok(inputs.every(n => Number.isInteger(n) && n >= 1 && n <= 10), "use integer inputs from 1 to 10");
    verify(inputs);
}
