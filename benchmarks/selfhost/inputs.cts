// ソースを共通にし、実行時に異なる i32 を与える。照合値の計算は計時の対象外とする。
const header = '#entry run\n#target core\n#import "core/math/i32" as *\n';
const unary = "fn run %fn i32 i32 \\x: ";

export type Program = {
    source: string;
    inputs: number[];
    expected: number[];
    boundary: number[];
};

const programs = {
    fibonacci: {
        source: header + unary + "if lt x 2 x add run sub x 1 run sub x 2\n",
        inputs: [17, 18, 19, 20],
        expected: [1597, 2584, 4181, 6765],
        boundary: [0, 1],
    },
    squares: {
        source: header + "fn square %fn i32 i32 \\x: mul x x\n" +
            unary + "if lt x 1 0 add square x run sub x 1\n",
        inputs: [128, 255, 384, 511],
        expected: [128, 255, 384, 511].map(x => x * (x + 1) * (2 * x + 1) / 6),
        boundary: [0, 1],
    },
    identity: {
        source: header + unary + "x\n",
        inputs: [17, 255, 384, 511],
        expected: [17, 255, 384, 511],
        boundary: [0, 1],
    },
} satisfies Record<string, Program>;

export type Workload = keyof typeof programs;
export type Case = Workload | "missing";

const prefix = header + "// 未定義の識別子\n" + unary;
const token = "missing";
const start = Buffer.byteLength(prefix);
const missing = {
    source: prefix + token + "\n", token, line: prefix.split("\n").length,
    diagnostic: { code: "resolve.identifier.undefined", start, end: start + Buffer.byteLength(token) },
};

const examples = { programs, missing };
export type Examples = typeof examples;
module.exports = examples;
