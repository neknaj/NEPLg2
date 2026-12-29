#!/usr/bin/env node
// 同一の前置式を両処理系に渡す。宣言順を反転し、期待型の伝播と診断位置を照合する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const path: typeof import("node:path") = require("node:path");
const { test }: typeof import("node:test") = require("node:test");
const { loadCompilerFromCandidates, compilerSessionScope } = require("./compiler_loader.js");
const { candidateDistDirs } = require("./util_paths.js");
const { loadStdlibVfsFromFs } = require("./stdlib_vfs_cache.js");

type Problem = { code: string; marked: string };
type Diagnostic = { code: string; start: number; end: number };
type Input = { name: string; source: string; expected: number | Problem };

function examples() {
    const inputs: Input[] = [];
    const header = "#entry main\n#target core\n#no_prelude\n// 型注釈と呼び出しの境界\n";
    const read = ["fn read %fn i32 i32 \\x: x", "fn read %fn i32 bool \\_: true"];
    const convert = "fn to_number %fn bool i32 \\x: if x 22 33";
    const keep = "fn keep <.T> %fn .T .T \\x: x";
    const first = "fn first <.T> %fn .T fn i32 .T \\x\\_: x";
    const choose = "fn choose <.T> %fn .T fn .T .T \\x\\_: x";
    const pass = "fn pass <.A, .B> %fn fn .A .B fn .A .B \\f\\x: f x";
    const accept = "fn accept %fn fn i32 i32 fn i32 i32 \\f\\x: f x";
    const apply = [
        "fn apply %fn fn i32 i32 fn i32 i32 \\f\\x: f x",
        "fn apply %fn fn i32 bool fn i32 i32 \\f\\x: to_number f x",
    ];
    const select = [
        "fn select %fn fn i32 i32 fn i32 i32 \\f\\x: f x",
        "fn select %fn fn i32 bool fn bool i32 \\f\\_: to_number f 1",
    ];
    const make = [
        "fn make %fn i32 fn i32 i32 \\_: @read",
        "fn make %fn i32 fn bool i32 \\_: @to_number",
    ];

    function add(body: string, expected: number | Problem, helpers: string[] = [], candidates = read, label = "") {
        const declarations = [...candidates, convert, ...helpers];
        const entry = "fn main %fn void i32 \\void:\n    " + body.replaceAll("\n", "\n    ") + "\n";
        for (const reverse of [false, true]) {
            const order = reverse ? [...declarations].reverse() : declarations;
            const source = header + order.join("\n") + "\n" + entry;
            const name = (reverse ? "逆順 " : "正順 ") + label + body.replaceAll("\n", " / ");
            inputs.push({ name, source, expected });
        }
    }

    // 同じ型式を持つ二引数関数と、関数を返す単項関数を両宣言順で照合する。
    const callbacks = [
        "fn step %fn i32 i32 \\x: x",
        "fn zero %fn i32 i32 \\_: 0",
        "fn choose %fn bool fn i32 i32 \\flag: if flag @step @zero",
        "fn binary %fn bool fn i32 i32 \\flag\\x: if flag x 0",
        "fn apply %fn fn i32 i32 fn i32 i32 \\f\\x: f x",
        "fn factory %fn fn bool fn i32 i32 i32 \\g: apply g true 42",
        "fn invoke %fn fn bool fn i32 i32 fn i32 i32 \\g\\x: g true x",
        "fn forward %fn i32 fn fn bool fn i32 i32 i32 \\x\\g: invoke @g x",
    ];
    for (const body of [
        "factory @choose",
        "factory choose",
        "factory %fn bool fn i32 i32 @choose",
        "let f %fn bool fn i32 i32 @choose\nfactory @f",
        "let f %fn bool fn i32 i32 @choose\ninvoke @f 42",
        "let f %fn bool fn i32 i32 @binary\ninvoke @f 42",
        "@choose |> factory",
        "invoke @choose 42",
        "invoke choose 42",
        "invoke @binary 42",
        "invoke binary 42",
        "forward 42 @choose",
        "forward 42 @binary",
    ]) add(body, 42, [], callbacks);
    const aliasCallbacks = [
        ...callbacks,
        "fn relay %fn fn bool fn i32 i32 i32 \\g:\n    let callback @g\n    invoke @callback 42",
    ];
    add("relay @choose", 42, [], aliasCallbacks);
    add("relay @binary", 42, [], aliasCallbacks);
    add("invoke @choose 42", 42, [
        "fn flag_number %fn bool i32 \\flag: if flag 11 22",
        "fn choose %fn bool fn bool i32 \\_: @flag_number",
    ], callbacks);
    const nestedCallbacks = [
        ...callbacks,
        "fn select %fn bool fn bool fn i32 i32 \\_: @choose",
        "fn eval %fn fn bool fn bool fn i32 i32 i32 \\g: g true true 42",
    ];
    add("eval @select", 42, [], nestedCallbacks);
    add("eval %fn bool fn bool fn i32 i32 @select", 42, [], nestedCallbacks);
    const unexpectedArity = { code: "type.overload.no_match", marked: "binary" };
    add("factory @binary", unexpectedArity, [], callbacks);
    add("let _ invoke @binary 42\ninvoke @choose 42", unexpectedArity, [], callbacks);
    add("let _ invoke @choose 42\ninvoke @binary 42", unexpectedArity, [], callbacks);

    // 現在の位置で参照できる関数は、後続の同名の変数を導入しても参照先を変えない。
    const visible = [
        "fn produce %fn void i32 \\void: 7",
        "fn read %fn i32 i32 \\x: x",
        "fn same %fn bool bool \\b: b",
    ];
    for (const body of [
        "let n produce\nlet produce false\nif produce 0 n",
        "let n %i32 produce\nlet produce false\nif produce 0 n",
        "let produce produce\nproduce",
        "let n read produce\nlet produce false\nif produce 0 n",
        "let n produce |> read\nlet produce false\nif produce 0 n",
        "let f @read\nlet read false\nif read 0 f 7",
        "let f %fn i32 i32 read\nlet read false\nif read 0 f 7",
        "let n read 7\nlet read %fn bool bool @same\nif read true n 0",
    ]) add(body, 7, [], visible, "可視関数と後続の局所変数 ");
    add("let n 7\nblock:\n    let first n\n    let n false\n    if n 0 first", 7, [], [], "外側の値と後続の局所変数 ");

    // 先行する局所値、可視関数、前方参照を区別する。先行する値があれば impure な関数は呼ばれない。
    add("let produce 8\nlet n produce\nlet produce false\nif produce 0 n", 8,
        [], ["fn produce %impure fn void i32 \\void: 7"], "先行する局所値 ");
    add("let n produce\nlet produce 9\nn", 9, [], [], "可視関数のない前方参照 ");

    // 内側の結果型と外側の引数型を照合し、両方に適合する組だけを残す。
    const producers = ["fn choose %fn i32 i32 \\x: x", "fn choose %fn i32 bool \\_: true"];
    const readInteger = "fn read %fn i32 i32 \\x: x";
    const readBoth = [readInteger, "fn read %fn bool i32 \\x: if x 1 0"];
    for (const other of ["&i32", "str"]) {
        const consumers = [readInteger, "fn read %fn " + other + " i32 \\_: 0"];
        add("read choose 17", 17, consumers, producers, "i32 と " + other + " ");
    }
    add("read choose 17", { code: "type.overload.ambiguous", marked: "choose" }, readBoth, producers);
    add("read keep choose 17", { code: "type.overload.ambiguous", marked: "choose" }, [...readBoth, keep], producers);
    add("read %i32 choose 17", 17, readBoth, producers);
    add("read %bool choose 17", 1, readBoth, producers);

    // 引数型が等しい read は、式の期待型だけで候補が定まる。
    add("%i32 read 5", 5);
    add("to_number %bool read 5", 22);
    add("%i32 %. read 5", 5);
    add("let x %bool %. read 1\nto_number x", 22);
    add("%i32 to_number %. read 1", 22);
    add("%i32 to_number %. read 5", 22);
    add("%i32 read %i32 read 5", 5);
    add("%i32 read %. read 3", 3);
    add("%i32 keep %. read 4", 4, [keep]);
    add("%i32 first %. read 5 2", 5, [first]);
    for (const last of ["%i32 %i32 5", "%i32 %. 5", "%. %i32 read 5"]) {
        add("let x choose read 1 " + last + "\nx", 1, [choose]);
    }
    add("let x choose %. read 1 %bool true\nto_number x", 22, [choose]);

    // 最初の初期化式が束縛した型ラベルだけで read を選ぶ。後続の変数参照からは型を逆伝播しない。
    add("let anchor %.T true\nlet x keep %.T read 5\nto_number x", 22, [keep]);
    add("let anchor %.T 0\nlet x keep %.T read 5\nx", 5, [keep]);
    add("let anchor %.T true\nlet x 5 |> %.T read\nto_number x", 22);
    add("let anchor %.T true\nlet f %fn i32 .T @read\nto_number f 7", 22);
    add("let anchor %.T 0\nlet f %fn .T .T @keep\nf 7", 7, [keep]);
    add("let anchor %.T true\nlet x keep<.T> read 5\nto_number x", 22, [keep]);
    add("let anchor %.T true\nlet x if false %.T read 5 %.T read 7\nto_number x", 22);
    add("let anchor %.T true\nlet x if false:\n    then: %.T read 5\n    else: %.T read 7\nto_number x", 22);
    add("let anchor %.T true\nfn local <.T> %fn .T .T \\x: keep<.T> %.T x\nlet y local 11\nlet x keep %.T read y\nto_number x", 22, [keep]);
    add("let anchor %.T true\nlet x keep %. read 5\nto_number x", { code: "type.overload.ambiguous", marked: "read" }, [keep]);
    add("let anchor %.T 0\nlet _ %.T true\n0", { code: "type.annotation.mismatch", marked: "%.T" });

    // 関数型の一部で初出のラベルにも、式の検査で確定した型を引き継ぐ。
    const predicate = "fn yes %fn i32 bool \\_: true";
    // 匿名の型変数は先行する局所ラベルを参照しない。実引数の型と範囲は独立に検査する。
    const unknownRead = { code: "type.overload.ambiguous", marked: "read" };
    add("let x keep %. read 5\n0", unknownRead, [keep]);
    add("let x keep %. %. read 5\n0", unknownRead, [keep]);
    add("let x first %. read 5 1\n0", unknownRead, [first]);
    add("let x keep %. read 5\nx", 5, [keep], [read[0]]);
    add("let x keep %. read true\nto_number x", 22, [keep], [read[0], "fn read %fn bool bool \\x: x"]);
    add("let x first %. yes 5 1\nto_number x", 22, [first, predicate]);
    add("let x choose %. read 5 %. yes 1\nto_number x", 22, [choose, predicate]);
    add("let x choose %. yes 1 %. read 5\nto_number x", 22, [choose, predicate]);
    // 入れ子の総称関数と中間のオーバーロードにも外側で決まった型を適用する。
    add("%i32 keep keep %. read 5", 5, [keep]);
    add("let x %bool keep keep %. read 5\nto_number x", 22, [keep]);
    add("%i32 keep first %. read 5 2", 5, [keep, first]);
    add("%i32 keep read keep 5", 5, [keep]);
    add("let x %bool keep read keep 5\nto_number x", 22, [keep]);
    add("%i32 keep read first 5 1", 5, [keep, first]);
    add("let x %bool keep read first 5 1\nto_number x", 22, [keep, first]);

    // 注釈の位置や後続の引数から同じ制約が得られる場合を照合する。
    add("%i32 keep %. keep %. read 5", 5, [keep]);
    add("let x %bool keep %. read keep 5\nto_number x", 22, [keep]);
    add("let x choose keep %. read 5 true\nto_number x", 22, [choose, keep]);
    add("let x choose keep %. read 5 %. yes 1\nto_number x", 22, [choose, keep, predicate]);
    add("let x keep %. keep %. read 5\n0", unknownRead, [keep]);
    add("let x keep read keep 5\n0", unknownRead, [keep]);

    // 第 1 引数により引数の個数が決まり、外側の関数には残りの式を渡す。
    const varying = [
        "fn step %fn i32 i32 \\x: x",
        "fn step %fn bool fn i32 i32 \\flag\\x: if flag x 9",
    ];
    for (const operand of ["step 5", "step true 5"]) {
        add("%i32 " + operand, 5, [], varying);
        add("%i32 keep<i32> " + operand, 5, [keep], varying);
        add("%i32 " + operand + " |> keep", 5, [keep], varying);
        add("%i32 keep " + operand, 5, [keep], varying);
        add("let x keep %. " + operand + "\nx", 5, [keep], varying);
        add("%i32 first " + operand + " 7", 5, [first], varying);
        add("%i32 keep first " + operand + " 7", 5, [first, keep], varying);
        add("%i32 3 |> choose " + operand, 3, [choose], varying);
    }

    // 引数の境界を調べる試行と、実際に採用された呼び出しの effect を区別する。
    const impureStep = { code: "effect.pure.calls_impure", marked: "step" };
    for (const impure of [0, 1]) {
        const steps = [...varying];
        steps[impure] = steps[impure].replaceAll(" fn ", " impure fn ").replace("%fn", "%impure fn");
        const label = "effect " + impure + " ";
        add("%i32 first step 5 7", impure === 0 ? impureStep : 5, [first], steps, label);
        add("%i32 keep first step false 5 7", impure === 1 ? impureStep : 9, [first, keep], steps, label);
        add("%i32 3 |> choose step true 5", impure === 1 ? impureStep : 3, [choose], steps, label);
    }

    // 先頭の引数が二つの型を取り得る場合、外側に残す引数によって呼び出しの終端が変わる。
    add("%i32 keep step read 5 7", 7, [keep, ...read], varying);
    add("%i32 first step read 5 7", 5, [first, ...read], varying);
    add("%i32 first step read 5 7 9", 7, [first, ...read], varying);
    add("%i32 choose step read 5 7", 5, [choose, ...read], varying);
    add("%i32 choose step read 5 7 9", 7, [choose, ...read], varying);

    // 内側の候補選択では、さらに外側の呼び出しが受け取る式も残す。
    add("%i32 first first step %i32 read 5 7 9", 5, [first, ...read], varying);
    add("%i32 first first step %bool read 5 7 9 11", 7, [first, ...read], varying);
    add("%i32 first keep step read 5 7", 5, [first, keep, ...read], varying);
    add("%i32 first keep step read 5 7 9", 7, [first, keep, ...read], varying);
    add("%i32 first first step read 5 7 9", 5, [first, ...read], varying);
    add("%i32 first first step read 5 7 9 11", 7, [first, ...read], varying);
    add("%i32 first keep step read 5 keep 7", 5, [first, keep, ...read], varying);
    add("%i32 first keep step read 5 7 keep 9", 7, [first, keep, ...read], varying);

    // 結果型が未定のときも、先行する引数の結果型を後続の同じ型変数に照合する。
    add("let x choose step read 5 7\nx", 5, [choose, ...read], varying);
    add("let x choose step read 5 7 9\nx", 7, [choose, ...read], varying);

    // 内側の i32 を bool に変換する関数を介し、後続の引数を bool として検査する。
    add("let x choose yes step read 5 7 true\nto_number x", 22, [choose, predicate, ...read], varying);
    add("let x choose keep yes step read 5 7 true\nto_number x", 22, [choose, keep, predicate, ...read], varying);
    add("let x choose yes keep step read 5 7 true\nto_number x", 22, [choose, keep, predicate, ...read], varying);

    add("%i32 keep step read 5", 5, [keep, ...read], varying);
    add("step read 5 |> keep", 5, [keep, ...read], varying);
    add("step read 5 7 |> keep", 7, [keep, ...read], varying);

    const pipeBoundary = "パイプの引数境界 ";
    const makeAndShow = [
        "fn make %fn str str \\s: s",
        "fn make %fn i32 fn str i32 \\x\\_: x",
        "fn show %fn str i32 \\_: 42",
        "fn show %fn i32 i32 \\x: x",
    ];
    add("show make \"x\"", 42, [], makeAndShow, pipeBoundary);
    add("show make 7 \"x\"", 7, [], makeAndShow, pipeBoundary);
    for (const source of ["make \"x\"", "\"x\" |> make"]) {
        add(source + " |> show", 42, [], makeAndShow, pipeBoundary);
    }
    for (const source of ["make 7 \"x\"", "7 |> make \"x\""]) {
        add(source + " |> show", 7, [], makeAndShow, pipeBoundary);
    }
    for (const source of ["read 5", "5 |> read"]) {
        add(source + " |> step", 5, read, varying, pipeBoundary);
        add(source + " |> step 7", 7, read, varying, pipeBoundary);
    }
    add("5 |> read |> %i32 step", 5, read, varying, pipeBoundary);
    add("5 |> read |> %i32 step 7", 7, read, varying, pipeBoundary);
    add("5 |> read |> keep |> step 7", 7, [keep, ...read], varying, pipeBoundary);
    const readText = [read[0], "fn read %fn i32 str \\_: \"x\""];
    add("5 |> read |> show", unknownRead, readText, makeAndShow, pipeBoundary);
    add("5 |> read |> %i32 show", unknownRead, readText, makeAndShow, pipeBoundary);
    add("5 |> %str read |> show", 42, readText, makeAndShow, pipeBoundary);
    add("5 |> %i32 read |> show", 5, readText, makeAndShow, pipeBoundary);
    const takePair = [
        "fn take %fn i32 fn i32 i32 \\x\\_: x",
        "fn take %fn bool fn bool i32 \\b\\_: to_number b",
    ];
    add("5 |> read |> take true", 22, read, takePair, pipeBoundary);
    add("5 |> read |> take 7", 5, read, takePair, pipeBoundary);
    add("5 |> read |> take keep true", 22, [keep, ...read], takePair, pipeBoundary);
    add("5 |> read |> take %i32 read 7", 5, read, takePair, pipeBoundary);

    // 二つの呼び出しの境界が変わっても式全体の引数が過不足なく対応する場合がある。
    // 候補が分かれる最も内側の式に型を指定すれば、それぞれの定義を選択できる。
    const branch = ["fn branch %fn i32 bool \\_: true", "fn branch %fn bool fn i32 i32 \\_\\_: 33"];
    for (const prefix of ["", "%i32 keep ", "%i32 keep keep "]) {
        add(prefix + "step branch read 5 7", unknownRead, [keep, ...read, ...branch], varying);
        add(prefix + "step branch %i32 read 5 7", 7, [keep, ...read, ...branch], varying);
        add(prefix + "step branch %bool read 5 7", 33, [keep, ...read, ...branch], varying);
    }
    add("step branch read 5 7 |> keep", unknownRead, [keep, ...read, ...branch], varying);
    add("step branch %i32 read 5 7 |> keep", 7, [keep, ...read, ...branch], varying);
    add("step branch %bool read 5 7 |> keep", 33, [keep, ...read, ...branch], varying);
    // 外側の第 2 引数では、呼び出しの境界を選択するまで各候補の式木を分離する。
    for (const prefix of ["first 9 ", "9 |> first "]) {
        add(prefix + "step branch read 5 7", unknownRead, [first, ...read, ...branch], varying);
        add(prefix + "step branch %i32 read 5 7", 9, [first, ...read, ...branch], varying);
        add(prefix + "step branch %bool read 5 7", 9, [first, ...read, ...branch], varying);
    }

    // 後続の呼び出しの引数の個数に応じて、先行する式の型が定まる。
    add("let x choose read 5 step 7\nx", 5, [choose, ...read], varying);
    add("let x choose read 5 step true 7\nx", 5, [choose, ...read], varying);
    add("let x choose read 5 keep step true 7\nx", 5, [choose, keep, ...read], varying);
    add("let x choose read 5 branch 7\nif x 11 12", 11, [choose, ...read], branch);
    add("let x choose read 5 branch true 7\nx", 5, [choose, ...read], branch);
    add("let x first choose read 5 branch 7 9\nif x 11 12", 11, [first, choose, ...read], branch);
    add("let x choose read 5 step read 7 9\nx", 5, [choose, ...read], varying);

    // 内側の結果型注釈を読んだ後も、呼び出し側が要求する残りの引数を検査する。
    add("first %i32 step read 5 7", 5, [first, ...read], varying);
    add("first %i32 step read 5 7 9", 7, [first, ...read], varying);
    add("first %i32 %. step read 5 keep 7", 5, [first, keep, ...read], varying);
    add("first first %i32 step read 5 7 9", 5, [first, ...read], varying);
    add("first first %i32 step read 5 7 9 11", 7, [first, ...read], varying);
    const next = ["fn next %fn i32 fn i32 i32 \\_\\x: x", "fn next %fn i32 fn bool fn i32 i32 \\a\\flag\\x: if flag x a"];
    add("first %i32 next 41 read 5 7", 5, [first, ...read], next);
    add("first %i32 next 41 read 5 7 9", 7, [first, ...read], next);
    const gate = ["fn gate %fn i32 i32 \\x: x", "fn gate %fn bool fn i32 bool \\flag\\_: flag"];
    add("%i32 gate branch read 5 7", 33, [...branch, ...read], gate);
    add("let v %bool gate branch read 5 7\nif v 11 12", 11, [...branch, ...read], gate);

    // 期待する型が関数なら関数値を選択する。局所変数に入れた後の呼び出しも同じ型に従う。
    for (const [name, overloads] of [["read", read], ["step", varying]] as const) {
        for (const operand of [name, "@" + name]) {
            add("let f %fn i32 i32 keep " + operand + "\nf 5", 5, [keep], overloads);
            add("let f keep %fn i32 i32 " + operand + "\nf 5", 5, [keep], overloads);
        }
        const binding = "let f %fn i32 i32 " + name + "\n";
        add(binding + "keep f 5", 5, [keep], overloads);
        add(binding + "let x keep f 5\nx", 5, [keep], overloads);
        add(binding + "first f 5 7", 5, [first], overloads);
        add(binding + "let g %fn i32 i32 keep f\ng 5", 5, [keep], overloads);
    }
    add("let f %fn i32 i32 keep make 0\nf 5", 5, [keep, ...make]);
    add("let f keep %fn i32 i32 make 0\nf 5", 5, [keep, ...make]);

    // 外側の結果と次段の引数が異なる列では各段の期待型を更新する。
    const chain = "read ".repeat(32);
    add("%i32 keep " + chain + "5", 5, [keep]);
    add("let x %bool keep " + chain + "5\nto_number x", 22, [keep]);
    add("%i32 keep " + "to_number read ".repeat(16) + "5", 22, [keep]);
    add("%i32 first " + chain + "keep 5 7", 5, [first, keep]);
    add("%i32 keep " + "keep read ".repeat(16) + "5", 5, [keep]);

    add("let f %fn i32 .T @yes\nlet x %.T read 5\nto_number x", 22, [predicate]);
    add("let f %fn .A .B @yes\nlet x %.A read 5\nlet y %.B read x\nto_number y", 22, [predicate]);
    add("let f %fn .A .B @yes\nlet x 5 |> %.B read\nto_number x", 22, [predicate]);
    add("let f %fn i32 .T @yes\nlet _ %.T 5\n0", { code: "type.annotation.mismatch", marked: "%.T" }, [predicate]);
    add("if true:\n    then:\n        let f %fn i32 .T @yes\n        let x %.T read 5\n        to_number x\n    else:\n        let y %.T 9\n        y", 22, [predicate]);

    // 明示型引数で決まった引数型と結果型は、関数値、通常の呼び出し、パイプで共有する。
    const reversed = "fn pick <.T, .U> %fn .U fn .T .U \\x\\_: x";
    const unused = "fn tag <.U, .T> %fn .T .T \\x: x";
    const concrete = "fn keep %fn i32 i32 \\_: 71";
    const wrongCount = { code: "type.overload.type_args_mismatch", marked: "keep" };
    add("keep<i32> 3", 3, [keep]);
    add("%i32 %. keep<i32> read 5", 5, [keep]);
    add("to_number keep<bool> %. read 5", 22, [keep]);
    add("keep<i32> to_number keep<bool> true", 22, [keep]);
    add("keep<i32> to_number keep true", 22, [keep]);
    add("5 |> %i32 keep<i32>", 5, [keep]);
    add("true |> %bool keep<bool> |> to_number", 22, [keep]);
    add("let f @keep<i32>\nf 7", 7, [keep]);
    add("let f %fn i32 . @keep<i32>\nf 8", 8, [keep]);
    add("let _ keep<i32> 5\nkeep<bool> true |> to_number", 22, [keep]);
    add("let _ @keep<i32>\nkeep<bool> true |> to_number", 22, [keep]);
    add("keep<i32> if true:\n    then: read 5\n    else: read 7", 5, [keep]);
    add("pick<bool, i32> 13 true", 13, [reversed]);
    add("tag<bool, i32> 17", 17, [unused]);
    add("let f @tag<bool, i32>\nf 19", 19, [unused]);
    add("keep<i32> 23", 23, [], [keep, concrete], "明示型引数あり ");
    add("keep 23", 71, [], [keep, concrete], "明示型引数なし ");
    add("keep<i32, bool> 5", wrongCount, [keep]);
    add("let _ @keep<i32, bool>\n0", wrongCount, [keep]);
    for (const name of ["read", "@read"]) {
        add("to_number pass<i32, bool> %fn . bool " + name + " 5", 22, [pass]);
        add("pass<i32, i32> %fn i32 . " + name + " 5", 5, [pass]);
    }
    add("pass<i32, i32> @keep<i32> 7", 7, [pass, keep]);
    add("accept @keep<i32> 11", 11, [accept, keep]);

    // 局所関数値の参照先は同名の宣言の個数によらない。型引数は宣言にだけ適用できる。
    const constant = "fn constant %fn i32 i32 \\_: 19";
    const local = "let keep %fn i32 i32 @constant\n";
    const variableArgs = { code: "type.variable.type_args_not_allowed", marked: "keep" };
    const second = "fn keep <.T> %fn bool bool \\x: x";
    for (const declarations of [[], [keep], [keep, second]]) {
        const label = "同名の宣言が " + declarations.length + " 件 ";
        for (const expr of ["keep 5", "5 |> keep", "let f @keep\nf 5", "let f %fn i32 i32 keep\nf 5"]) {
            add(local + expr, 19, [constant], declarations, label);
        }
        for (const expr of ["keep<i32> 5", "5 |> keep<i32>", "let f @keep<i32>\nf 5", "let f %fn i32 i32 keep<i32>\nf 5"]) {
            add(local + expr, variableArgs, [constant], declarations, label);
        }
    }
    add("let keep 19\nkeep<i32> 5", 5, [keep]);
    add("let keep 19\nkeep<i32>", variableArgs);
    add("fn use %fn fn i32 i32 i32 \\keep: keep<i32> 5\nuse @constant", variableArgs, [keep, constant]);

    // 末尾の Open が同じでも、修飾されたコンストラクタだけを候補にする。
    const constructors = [
        "enum Ticket:\n    Open %i32",
        "enum Permit:\n    Open %i32",
        "fn Open <.T> %fn .T i32 \\_: 99",
        "fn finish %fn Ticket i32 \\_: 31",
        "fn finish %fn Permit i32 \\_: 32",
    ];
    add("finish %Ticket Ticket::Open 5", 31, [], constructors);
    add("5 |> %Permit Permit::Open |> finish", 32, [], constructors);
    add("let f %fn i32 Ticket @Ticket::Open\nfinish f 2", 31, [], constructors);
    add("let _ @Ticket::Open<i32>\n0", { code: "type.overload.type_args_mismatch", marked: "Ticket::Open" }, [], constructors);
    add("let _ Other::Open<i32> 2\n0", { code: "resolve.identifier.undefined", marked: "Other::Open" }, [], constructors);

    // 型パラメータは宣言順に保持し、フィールドとバリアントの出現順から独立して照合する。
    const resultDeclaration = "enum Result<.T, .E>:\n    Ok %.T\n    Err %.E";
    // 参照を受け取る定義と bool を返す定義は適合しない。除外した定義の effect も式に含めない。
    const resultChoices = [
        resultDeclaration,
        "fn choose <.T, .E> %impure fn Result .T .E bool \\_: true",
        "fn choose <.T, .E> %fn Result .T .E Result .T .E \\x: x",
        "fn read <.T, .E> %fn Result .T .E i32 \\_: 17",
        "fn read <.T, .E> %fn &Result .T .E i32 \\_: 0",
    ];
    add("let item %Result i32 bool Result::Ok 3\nread choose item", 17, [], resultChoices);
    const containers = [
        resultDeclaration,
        "struct Pair<.A, .B>:\n    right %.B\n    left %.A",
        "fn finish %fn Result i32 bool i32 \\_: 17",
        "fn consume %fn Pair i32 bool i32 \\_: 19",
    ];
    add("finish Result::Ok 7", 17, [], containers);
    add("finish %Result i32 bool Result::Err false", 17, [], containers);
    add("let f %fn bool Result i32 bool @Result::Err\nfinish f true", 17, [], containers);
    add("consume Pair true 7", 19, [], containers);
    add("let pair Pair false 7\nconsume pair", 19, [], containers);

    // 修飾名の型引数を関数と同じ規則で具体化する。結果にだけ現れる型変数も束縛する。
    const variants = [
        ...containers,
        "enum Other<.A, .B>:\n    Err %.A",
        "fn join %fn Result bool i32 fn Result i32 bool i32 \\_\\_: 23",
        "fn inspect %fn Other i32 bool i32 \\_: 29",
    ];
    add("let item Result::Err<i32, bool> true\nfinish item", 17, [], variants);
    add("let f @Result::Err<i32, bool>\nfinish f true", 17, [], variants);
    add("join Result::Err<bool, i32> 5 Result::Err<i32, bool> true", 23, [], variants);
    add("inspect Other::Err<i32, bool> 7", 29, [], variants);
    add("finish Result::Err<i32> true",
        { code: "type.overload.type_args_mismatch", marked: "Result::Err" }, [], variants);

    // 整数用の総称関数と浮動小数点数用の関数は入力型を共有する。
    // 成功時の型とエラー型は戻り値の型引数に現れ、数値の種類に応じた特別な構文を必要としない。
    const numericParsers = [
        resultDeclaration,
        "enum IntegerParseError:\n    InvalidInteger",
        "enum FloatParseError:\n    InvalidFloat",
        "trait ParseInteger:\n    fn width %fn Self i32 \\_: 0",
        "impl ParseInteger for i32:\n    fn width %fn i32 i32 \\_: 32",
        "impl ParseInteger for i64:\n    fn width %fn i64 i32 \\_: 64",
        "fn parse <.T: ParseInteger> %fn str Result .T IntegerParseError \\_: Result::Err IntegerParseError::InvalidInteger",
        "fn parse <.T: ParseInteger> %fn i32 fn str Result .T IntegerParseError \\_\\_: Result::Err IntegerParseError::InvalidInteger",
        "fn parse %fn str Result f32 FloatParseError \\_: Result::Err FloatParseError::InvalidFloat",
        "fn parse %fn str Result f64 FloatParseError \\_: Result::Err FloatParseError::InvalidFloat",
    ];
    for (const [type, error, value] of [
        ["i32", "IntegerParseError", 1],
        ["i64", "IntegerParseError", 2],
        ["f32", "FloatParseError", 3],
        ["f64", "FloatParseError", 4],
    ] as const) {
        const result = "Result " + type + " " + error;
        const readResult = ["fn inspect %fn " + result + " i32 \\_: " + value];
        add('inspect parse "42"', value, readResult, numericParsers, type + " ");
        add('let item %' + result + ' parse %str "42"\ninspect item', value, readResult, numericParsers);
        add('inspect %' + result + ' parse "42"', value, readResult, numericParsers);
        add('let item %Result ' + type + ' . parse "42"\ninspect item', value, readResult, numericParsers);
        add('inspect %Result . ' + error + ' parse "42"', value, readResult, numericParsers, type + " ");
        if (error === "IntegerParseError") {
            add('inspect parse 16 "2a"', value, readResult, numericParsers, type + " ");
        }
    }
    // 選択した候補の effect も照合する。同名の他の候補は純粋なまま保持する。
    const withEffect = numericParsers.map(text => text.replace("parse %fn str Result f64", "parse %impure fn str Result f64"));
    add('let _ %Result f32 FloatParseError parse "42"\n0', 0, [], withEffect);
    add('let _ %Result f64 FloatParseError parse "42"\n0',
        { code: "effect.pure.calls_impure", marked: "parse" }, [], withEffect);

    // 型引数の個数が合う候補だけに制約を適用する。選択された定義の effect を照合する。
    const traits = [
        "trait Show:\n    fn show %fn Self i32 \\_: 1",
        "impl Show for i32:\n    fn show %fn i32 i32 \\x: x",
        "trait Other:\n    fn score %fn Self i32 \\_: 1",
        "impl Other for bool:\n    fn score %fn bool i32 \\_: 1",
    ].join("\n");
    const display = [
        "fn display <.T: Show> %fn .T i32 \\_: 3",
        "fn display <.T: Other> %impure fn .T i32 \\_: 4",
    ];
    const unsatisfied = { code: "type.trait_bound.unsatisfied", marked: "display" };
    add("display<i32> 1", 3, [traits], display);
    add("1 |> display<i32>", 3, [traits], display);
    add("let f @display<i32>\nf 7", 3, [traits], display);
    add("display<bool> true", { code: "effect.pure.calls_impure", marked: "display" }, [traits], display);
    add("display<str> \"text\"", unsatisfied, [traits], display);
    add("let _ @display<str>\n0", unsatisfied, [traits], display);

    // set の右辺には代入先の型を、式全体には unit を要求する。
    for (const [expr, value] of [
        ["if false read 5 read 7", 7],
        ["if false:\n    then: read 5\n    else: read 7", 7],
        ["keep read 5", 5],
        ["keep if true:\n    then: read 3\n    else: read 11", 3],
    ] as const) {
        add("let mut slot 0\nset slot " + expr + "\nslot", value, [keep]);
        add("let mut slot false\nset slot " + expr + "\nif slot 23 0", 23, [keep]);
    }
    add("let slot 0\nset slot 7\n0", { code: "type.mutation.immutable", marked: "slot" });
    add("let mut slot 0\nset slot false\n0", { code: "type.assignment.mismatch", marked: "slot" });
    add("let mut slot 0\nif true:\n    then:\n        set slot if true:\n            then: read 5\n            else: read 7\n    else: unit\nslot", 5);

    // パイプ全体には i32、途中の read には bool を要求する。
    add("5 |> %bool read |> to_number", 22);
    add("%i32 5 |> %bool read |> to_number", 22);
    add("%i32 5 |> %. read |> %i32 to_number", 22);
    add("let x %i32 5 |> %bool %. read |> to_number\nx", 22);
    add("%i32 read 5 |> %i32 to_number", 22);
    add("%i32 read 5 |> %bool keep |> to_number", 22, [keep]);
    add("%i32 keep %. read 5 |> to_number", 22, [keep]);

    // 文字列から変換する候補の結果型を、後続の呼び出しから決定する。
    const parsers = [
        "fn parse %fn str i32 \\_: 17",
        "fn parse %fn str bool \\_: true",
    ];
    // 外側の仮引数の候補は i32 と str であり、parse の結果型との共通部分は i32 だけである。
    const displays = [
        "fn show %fn i32 i32 \\n: n",
        "fn show %fn str i32 \\_: 8",
    ];
    for (const [helper, stage] of [[keep, "keep"], [choose, "choose 'A'"]]) {
        const direct = helper === keep ? "keep parse \"a\"" : "choose parse \"a\" 'A'";
        for (const body of [
            "show " + direct,
            direct + " |> show",
            "parse \"a\" |> " + stage + " |> show",
            "\"a\" |> parse |> " + stage + " |> show",
        ]) {
            add("let n " + body + "\nn", 17, [helper, ...displays], parsers);
        }
    }
    const transforms = [
        "fn transform %fn i32 i32 \\x: x",
        "fn transform %fn bool bool \\x: x",
    ];
    const invoke = [
        "fn invoke %fn fn str i32 i32 \\f: f \"a\"",
        "fn invoke %fn fn str bool bool \\f: f \"a\"",
    ];
    add("%i32 \"a\" |> parse |> keep", 17, [keep], parsers);
    add("let x %bool \"a\" |> parse |> keep\nto_number x", 22, [keep], parsers);
    add("let x \"a\" |> parse |> keep |> to_number\nx", 22, [keep], parsers);
    add("let x \"a\" |> parse |> %i32 transform\nx", 17, transforms, parsers);
    add("let x \"a\" |> parse |> keep |> %bool %. transform\nto_number x", 22, [keep, ...transforms], parsers);
    add("%i32 @parse |> invoke |> keep", 17, [keep, ...invoke], parsers);
    add("let x %bool @parse |> invoke |> keep\nto_number x", 22, [keep, ...invoke], parsers);

    // 未確定の型変数や、入力に依存しない結果からは選択できない。
    const ambiguousParse = { code: "type.overload.ambiguous", marked: "parse" };
    add("let x \"a\" |> parse |> keep\n0", ambiguousParse, [keep], parsers);
    add("%i32 \"a\" |> parse |> discard", ambiguousParse, ["fn discard <.T> %fn .T i32 \\_: 0"], parsers);
    const collapse = [
        "fn collapse %fn bool i32 \\_: 1",
        "fn collapse %fn i32 i32 \\_: 2",
    ];
    add("%i32 \"a\" |> parse |> collapse", ambiguousParse, collapse, parsers);

    // パイプの左辺が同じ総称関数でも、候補ごとに定義が異なる内側の呼び出しを指す。
    for (const expression of [
        "collapse keep parse \"a\"",
        "keep parse \"a\" |> collapse",
        "keep keep parse \"a\" |> collapse",
        "parse \"a\" |> keep |> collapse",
        "\"a\" |> parse |> keep |> collapse",
    ]) {
        add("let n " + expression + "\n0", ambiguousParse, [keep, ...collapse], parsers);
    }
    add("keep %bool parse \"a\" |> collapse", 1, [keep, ...collapse], parsers);
    add("keep %i32 parse \"a\" |> collapse", 2, [keep, ...collapse], parsers);
    add("let n keep %i32 parse \"a\" |> collapse\n0", { code: "type.overload.ambiguous", marked: "collapse" }, [
        keep, collapse[1], "fn collapse %fn i32 bool \\_: true",
    ], parsers);
    // 第 1 引数の選択が一致している場合は、第 2 引数以降も同じ規則で照合する。
    const consume = [
        "fn consume %fn i32 fn i32 i32 \\_\\n: n",
        "fn consume %fn i32 fn bool i32 \\_\\b: if b 1 0",
    ];
    for (const expression of [
        "consume 9 keep parse \"a\"",
        "9 |> consume parse \"a\"",
        "9 |> consume keep parse \"a\"",
    ]) {
        add("let n " + expression + "\n0", ambiguousParse, [keep, ...consume], parsers);
    }
    add("9 |> consume %i32 parse \"a\"", 17, consume, parsers);

    // 結果型が未確定の場合も、後続の引数が同じ型変数を共有すれば入力を絞り込める。
    add("let x \"a\" |> parse |> choose true\nto_number x", 22, [choose], parsers);
    add("let b true\nlet x \"a\" |> parse |> keep |> choose b\nto_number x", 22, [keep, choose], parsers);
    add("let x \"a\" |> parse |> choose 1\nx", 17, [choose], parsers);
    add("let x \"a\" |> parse |> choose %bool read 1\nto_number x", 22, [choose, ...read], parsers);
    add("let x \"a\" |> parse |> first 1\n0", ambiguousParse, [first], parsers);

    // 後続の実引数が関数呼び出しの場合も、同じ型変数を通してパイプの入力を決める。
    add("let x \"a\" |> parse |> choose yes 1\nto_number x", 22, [choose, predicate], parsers);
    add("let x \"a\" |> parse |> keep |> choose %. yes 1\nto_number x", 22, [choose, keep, predicate], parsers);
    add("let x \"a\" |> parse |> choose keep yes 1\nto_number x", 22, [choose, keep, predicate], parsers);
    add("let x \"a\" |> parse |> keep |> choose keep 1\nx", 17, [choose, keep], parsers);
    add("let x \"a\" |> parse |> choose read true\nto_number x", 22,
        [choose, read[0], "fn read %fn bool bool \\x: x"], parsers);

    // 明示の注釈と後続の期待型を優先し、独立した型や曖昧な呼び出しから入力を決めない。
    add("let x \"a\" |> parse |> choose %bool yes 1\nto_number x", 22, [choose, predicate], parsers);
    add("let x \"a\" |> parse |> choose %. read 1 |> to_number\nx", 22, [choose, ...read], parsers);
    add("let x \"a\" |> parse |> first keep 1\n0", ambiguousParse, [first, keep], parsers);
    add("let x \"a\" |> parse |> choose read 1\n0", ambiguousParse, [choose, ...read], parsers);

    // 文字リテラルの既定型は、他の引数と型注釈を先に照合した後で決める。
    add("let x \"a\" |> parse |> choose 'A'\nx", 17, [choose], parsers);
    add("let x \"a\" |> parse |> choose %i32 'A'\nx", 17, [choose], parsers);
    add("let x parse \"a\" |> choose 'A'\nx", 17, [choose], parsers);
    add("let x \"a\" |> parse |> choose 'A' |> keep\nx", 17, [choose, keep], parsers);

    // 未注釈の文字は bool と両立しない。残る i32 の候補だけが呼び出し全体を満たす。
    const pair = [
        "fn pair %fn i32 fn i32 i32 \\n\\_: n",
        "fn pair %fn bool fn bool i32 \\b\\_: if b 1 0",
    ];
    for (const [expression, value] of [
        ["pair parse \"a\" 'A'", 17],
        ["pair 'A' parse \"a\"", 65],
        ["pair parse \"a\" %. 'A'", 17],
        ["pair parse \"a\" 'あ'", 17],
        ["pair keep parse \"a\" 'A'", 17],
        ["pair parse \"a\" keep 'A'", 17],
        ["first 9 pair parse \"a\" 'A'", 9],
        ["9 |> first pair parse \"a\" 'A'", 9],
        ["parse \"a\" |> pair 'A'", 17],
        ["\"a\" |> parse |> pair 'A'", 17],
        ["pair parse \"a\" 'A' |> keep", 17],
        ["pair parse \"a\" 'A' |> collapse", 2],
        ["collapse choose parse \"a\" 'A'", 2],
        ["choose parse \"a\" 'A' |> collapse", 2],
        ["parse \"a\" |> choose 'A' |> collapse", 2],
        ["\"a\" |> parse |> choose 'A' |> collapse", 2],
        ["pair keep 'A' parse \"a\"", 65],
        ["pair keep keep 'A' parse \"a\"", 65],
        ["keep 'A' |> pair parse \"a\"", 65],
        ["'A' |> keep |> pair parse \"a\"", 65],
        ["choose parse \"a\" 'A'", 17],
        ["choose 'A' parse \"a\"", 65],
        ["choose parse \"a\" keep 'A'", 17],
        ["choose keep 'A' parse \"a\"", 65],
        ["'A' |> choose parse \"a\"", 65],
        ["'A' |> keep |> choose parse \"a\"", 65],
    ] as const) {
        add("let n " + expression + "\nn", value, [keep, first, choose, ...pair, ...collapse], parsers);
    }

    // 同じ文字を受理する候補が複数残る場合、parse の結果型を一意に決定できない。
    const letters = [parsers[0], "fn parse %fn str char \\_: 'B'"];
    const octets = [parsers[0], "fn parse %fn str u8 \\_: %u8 66"];
    for (const [type, candidates] of [["char", letters], ["u8", octets]] as const) {
        const helpers = [keep, choose, pair[0], "fn pair %fn " + type + " fn " + type + " i32 \\_\\_: 1"];
        for (const expression of [
            "pair parse \"a\" 'A'",
            "pair 'A' parse \"a\"",
            "pair parse \"a\" keep 'A'",
            "pair keep 'A' parse \"a\"",
            "parse \"a\" |> pair 'A'",
            "\"a\" |> parse |> pair 'A'",
            "keep 'A' |> pair parse \"a\"",
            "'A' |> keep |> pair parse \"a\"",
            "%i32 'A' |> pair parse \"a\"",
            "%i32 'A' |> keep |> pair parse \"a\"",
            "'A' |> keep |> choose parse \"a\"",
            "choose parse \"a\" 'A'",
            "choose 'A' parse \"a\"",
            "\"a\" |> parse |> choose 'A'",
        ]) {
            add("let n " + expression + "\n0", ambiguousParse, helpers, candidates, type + " と i32 の選択 ");
        }
        for (const expression of ["pair parse \"a\" '雪'", "\"a\" |> parse |> pair '雪'"]) {
            const body = "let n " + expression + (type === "char" ? "\n0" : "\nn");
            add(body, type === "char" ? ambiguousParse : 17, helpers, candidates, type + " の値域 ");
        }
    }
    // 総称関数の結果型を経由する制約も、直接の呼び出しと同じ候補に適用する。
    for (const [pattern, fromLiteral] of [
        ["choose keep parse \"a\" 'A'", false],
        ["choose keep 'A' keep parse \"a\"", true],
        ["choose keep keep parse \"a\" keep 'A'", false],
        ["choose keep parse \"a\" keep 'A'", false],
        ["'A' |> keep |> choose keep parse \"a\"", true],
    ] as const) {
        for (const letter of ["A", "雪"]) {
            const expression = pattern.replace("'A'", "'" + letter + "'");
            const result = fromLiteral ? letter.codePointAt(0)! : 17;
            for (const [type, candidates] of [["bool", parsers], ["char", letters], ["u8", octets]] as const) {
                const ambiguous = type === "char" || type === "u8" && letter === "A";
                const body = "let n " + expression + (ambiguous ? "\n0" : "\nn");
                add(body, ambiguous ? ambiguousParse : result, [keep, choose], candidates, type + " と i32 の入れ子 ");
            }
        }
    }

    // 戻り値の制約を共有する呼び出しの内外で、未確定の型注釈は同じ候補を残す。
    const secondValue = "fn second <.T> %fn i32 fn .T .T \\_\\x: x";
    const wrappers = [first, secondValue, keep, choose];
    for (const [expression, result] of [
        ["choose keep %. parse \"a\" 'A'", 17],
        ["choose %. keep parse \"a\" 'A'", 17],
        ["choose keep %. %. parse \"a\" 'A'", 17],
        ["choose keep %. keep parse \"a\" 'A'", 17],
        ["choose keep %. parse \"a\" keep 'A'", 17],
        ["'A' |> choose keep %. parse \"a\"", 65],
        ["'A' |> keep |> choose keep %. parse \"a\"", 65],
        ["choose second %. 1 %. parse \"a\" 'A'", 17],
        ["choose keep %. first parse \"a\" 1 'A'", 17],
    ] as const) {
        add("let n " + expression + "\nn", result, wrappers, parsers);
        add("let n " + expression + "\n0", ambiguousParse, wrappers, letters, "char との選択 ");
        add("let n " + expression + "\n0", ambiguousParse, wrappers, octets, "u8 との選択 ");
    }
    for (const [type, candidates] of [["bool", parsers], ["char", letters], ["u8", octets]] as const) {
        add("let n choose keep %i32 parse \"a\" 'A'\nn", 17, wrappers, candidates, type + " と i32 の注釈 ");
    }

    // 共通の型変数を持たない実引数は、別の引数の候補を限定しない。
    const split = "fn split <.T, .U> %fn .T fn .U .T \\x\\_: x";
    for (const expression of ["split parse \"a\" 'A'", "split 'A' parse \"a\"", "'A' |> keep |> split parse \"a\""]) {
        add("let n " + expression + "\n0", ambiguousParse, [keep, split], parsers);
    }

    // 同じ型変数を持つ二つの式に対する許容範囲の共通部分
    for (const [expression, value] of [
        ["choose 'ÿ' parse \"a\"", 256],
        ["choose keep 'ÿ' parse \"a\"", 256],
        ["'ÿ' |> choose parse \"a\"", 256],
        ["'ÿ' |> keep |> choose parse \"a\"", 256],
        ["choose parse \"a\" 'ÿ'", 17],
        ["choose parse \"a\" keep 'ÿ'", 17],
        ["parse \"a\" |> choose 'ÿ'", 17],
        ["\"a\" |> parse |> choose 'ÿ'", 17],
    ] as const) {
        add("let n " + expression + "\n0", ambiguousParse, [choose, keep], octets, "u8 の上限 ");
        add("let n " + expression.replace("ÿ", "Ā") + "\nn", value, [choose, keep], octets, "u8 の上限超過 ");
    }

    // 入力が一意な候補と、別の実引数から型が確定する候補を保持する。
    add("pair 'A' 'A'", 65, pair, parsers);
    add("pair parse \"a\" %i32 'A'", 17, pair, parsers);
    add("pair %i32 parse \"a\" 'A'", 17, pair, parsers);
    add("pair parse \"a\" 7", 17, pair, parsers);
    add("pair parse \"a\" true", 1, pair, parsers);
    add("collapse choose parse \"a\" %i32 'A'", 2, [choose, ...collapse], parsers);
    add("pair true 'A'", { code: "type.overload.no_match", marked: "'A'" }, pair, parsers);
    add("pair %bool parse \"a\" 'A'", { code: "type.overload.no_match", marked: "'A'" }, pair, parsers);

    // パイプでも、型が一致しなかった実引数を指示する。
    for (const [left, right, marked] of [
        ["'A'", "false", "false"],
        ["true", "'B'", "'B'"],
        ["false", "1", "1"],
        ["12", "false", "false"],
        ["true", "\"雪\"", "\"雪\""],
        ["\"雪\"", "true", "\"雪\""],
        ["false", "2147483648", "2147483648"],
    ]) {
        const error = { code: "type.overload.no_match", marked };
        add("pair " + left + " " + right, error, pair, parsers);
        add(left + " |> pair " + right, error, pair, parsers);
    }
    // 実引数の受理条件で決まる定義と、戻り値だけで決まる定義を区別する。
    for (const expression of [
        "collapse transform 'A'",
        "collapse transform %. 'A'",
        "collapse transform 'あ'",
        "collapse transform transform 'A'",
        "collapse keep transform 'A'",
        "transform 'A' |> collapse",
        "'A' |> transform |> collapse",
    ]) {
        add("let n " + expression + "\nn", 2, [keep, ...collapse], transforms);
    }
    add("let n pair transform 'A' parse \"a\"\nn", 65, [...pair, ...transforms], parsers);
    add("let n pair parse \"a\" transform 'A'\nn", 17, [...pair, ...transforms], parsers);
    add("let n pair transform keep 'A' parse \"a\"\nn", 65, [keep, ...pair, ...transforms], parsers);
    add("let n pair parse \"a\" transform keep 'A'\nn", 17, [keep, ...pair, ...transforms], parsers);
    add("let n 'A' |> keep |> transform |> pair parse \"a\"\nn", 65, [keep, ...pair, ...transforms], parsers);
    add("let n parse \"a\" |> pair transform keep 'A'\nn", 17, [keep, ...pair, ...transforms], parsers);
    add("let n \"a\" |> parse |> pair transform keep 'A'\nn", 17, [keep, ...pair, ...transforms], parsers);
    add("let n pair transform 'A' transform 'B'\nn", 65, pair, transforms);
    add("collapse transform %bool 'A'", { code: "type.annotation.mismatch", marked: "%bool" }, collapse, transforms);

    // 型変数を共有する式を介した文字リテラルの候補
    const ambiguousTransform = { code: "type.overload.ambiguous", marked: "transform" };
    for (const expression of [
        "collapse transform keep 'A'",
        "collapse transform keep keep 'A'",
        "transform keep 'A' |> collapse",
        "keep 'A' |> transform |> collapse",
        "'A' |> keep |> transform |> collapse",
        "keep 'A' |> keep |> transform |> collapse",
        "'A' |> keep |> keep |> transform |> collapse",
    ]) {
        const body = "let n " + expression + "\nn";
        add(body, 2, [keep, ...collapse], transforms);
        for (const type of ["char", "u8"]) {
            const candidates = [transforms[0], "fn transform %fn " + type + " bool \\_: true"];
            add(body, ambiguousTransform, [keep, ...collapse], candidates, type + " と i32 の選択 ");
            if (type === "u8") {
                add(body.replace("'A'", "'雪'"), 2, [keep, ...collapse], candidates);
            }
        }
    }
    add("collapse transform first 'A' 1", 2, [first, ...collapse], transforms);
    add("'A' |> first 1 |> transform |> collapse", 2, [first, ...collapse], transforms);
    add("'A' |> choose %i32 65 |> transform |> collapse", 2, [choose, ...collapse], transforms);
    const asCharacter = [transforms[0], "fn transform %fn char bool \\_: true"];
    add("collapse transform keep %char 'A'", 1, [keep, ...collapse], asCharacter);
    add("'A' |> %char keep |> transform |> collapse", 1, [keep, ...collapse], asCharacter);
    add("'A' |> %i32 keep |> transform |> collapse", 2, [keep, ...collapse], asCharacter);

    // 入れ子の文字リテラルに対しても、外側の型制約を調べるまで既定型を適用しない。
    add("let x \"a\" |> parse |> choose keep 'A'\nx", 17, [choose, keep], parsers);
    add("let x \"a\" |> parse |> keep |> choose %. keep 'A'\nx", 17, [choose, keep], parsers);
    add("let x \"a\" |> parse |> choose keep keep 'A'\nx", 17, [choose, keep], parsers);
    add("let x \"a\" |> parse |> choose first 'A' 1\nx", 17, [choose, first], parsers);
    add("let x parse \"a\" |> keep |> choose keep 'A'\nx", 17, [choose, keep], parsers);
    add("let x parse \"a\" |> choose keep %i32 'A'\nx", 17, [choose, keep], parsers);
    add("let x \"a\" |> parse |> choose keep 'A'\n0", ambiguousParse, [choose, keep], letters, "文字型の候補 ");
    add("let x choose parse \"a\" keep 'A'\n0", ambiguousParse, [choose, keep], letters);

    // 型が確定した場合は宣言順によらず、その型で文字リテラルを検査する。
    add("let x \"a\" |> parse |> choose %i32 keep 'A'\nx", 17, [choose, keep], letters);
    add("let x \"a\" |> parse |> choose keep %i32 'A'\nx", 17, [choose, keep], letters);
    add("%i32 \"a\" |> parse |> choose keep 'A'", 17, [choose, keep], letters);
    add("%i32 choose parse \"a\" keep 'A'", 17, [choose, keep], letters);
    add("%i32 keep 'A'", 65, [keep]);
    add("let n choose 'A' 8\nn", 65, [choose]);
    add("let n 'A' |> choose 8\nn", 65, [choose]);
    add("let c keep 'A'\nletter c", 9, [keep, "fn letter %fn char i32 \\_: 9"]);

    // 整数の既定型、共有する型変数の制約、符号付きの値域
    const integerConsumers = ["fn width %fn i64 i32 \\_: 64"];
    const numericProducers = [
        "fn read %fn i32 i32 \\_: 32",
        "fn read %fn i32 i64 \\_: 64",
        "fn read %fn i32 bool \\_: true",
    ];
    for (const expression of [
        "2147483648", "-2147483649", "9223372036854775807", "-9223372036854775808",
        "%i64 1", "%i64 2147483648", "%i64 choose 1 2",
        "choose 2147483648 1", "choose 1 2147483648",
        "choose %i64 1 2", "choose 1 %i64 2",
        "choose 2147483648 keep 1", "choose keep 2147483648 1",
        "choose keep 1 2147483648", "choose 1 keep 2147483648",
        "choose -2147483649 1", "choose 1 -2147483649",
        "2147483648 |> choose 1", "2147483648 |> keep |> choose 1",
        "1 |> choose 2147483648 |> choose 2", "1 |> choose 2 |> choose 2147483648",
        "choose keep wide 1", "choose 1 wide", "choose 1 wide |> choose 2",
    ]) {
        add("let wide %i64 3\nlet n " + expression + "\nwidth n", 64, [keep, choose], integerConsumers);
    }
    for (const expression of ["choose read 7 2147483648", "choose read 7 wide", "read 7 |> choose 2147483648", "%i64 choose read 7 keep 1"]) {
        add("let wide %i64 3\nlet n " + expression + "\nwidth n", 64, [keep, choose, ...integerConsumers], numericProducers);
    }
    for (const expression of ["choose read 7 8", "choose read 7 keep 8", "read 7 |> choose 8", "read 7 |> choose keep 8"]) {
        add("let n " + expression + "\nn", 32, [keep, choose], numericProducers);
    }
    add("width 1", 64, [], integerConsumers);
    add("width 2147483648", 64, [], integerConsumers);
    add("let n choose 1 2\nn", 1, [choose], [], "整数の既定型 ");
    add("let n choose -2147483648 1\nn", -2147483648, [choose], []);
    add("let n 1\nwidth n", { code: "type.overload.no_match", marked: "n" }, [], integerConsumers);

    // 同じ戻り値を持つ候補と異なる戻り値を持つ候補の両方で整数の幅を照合する。
    const byWidth = ["fn classify %fn i32 i32 \\_: 32", "fn classify %fn i64 i32 \\_: 64"];
    const preserveWidth = [byWidth[0], "fn classify %fn i64 i64 \\x: x"];
    for (const expression of [
        "classify 1", "classify -2147483648", "classify %i32 1", "1 |> classify",
        "classify keep 1", "classify choose 1 2",
    ]) {
        add("let n " + expression + "\nn", 32, [keep, choose], preserveWidth);
    }
    for (const expression of [
        "classify 2147483648", "classify -2147483649", "classify %i64 1", "2147483648 |> classify",
        "classify keep 2147483648", "classify choose 1 2147483648",
    ]) {
        add("let n " + expression + "\nwidth n", 64, [keep, choose, ...integerConsumers], preserveWidth);
    }
    add("classify 1", 32, [], byWidth);
    add("classify 2147483648", 64, [], byWidth);
    add("keep classify 2147483648", 64, [keep], byWidth);
    add("classify 9223372036854775808", { code: "type.literal.int_invalid", marked: "9223372036854775808" }, [], byWidth);
    for (const [expression, marked] of [
        ["choose 2147483648 %i32 1", "2147483648"],
        ["choose %i32 1 2147483648", "2147483648"],
        ["%i32 choose 1 2147483648", "2147483648"],
        ["%i32 -2147483649", "-2147483649"],
        ["%i64 9223372036854775808", "9223372036854775808"],
        ["choose 300 %u8 1", "300"], ["choose %u8 1 300", "300"],
    ]) {
        add("let n " + expression + "\n0", { code: "type.literal.int_invalid", marked }, [choose], []);
    }

    // 無引数関数も、関数型の未確定部分を期待型との照合で補う。
    const zero = "fn zero %fn void i32 \\void: 7";
    const factory = "fn factory %fn void fn void i32 \\void: @zero";
    const nullary = [zero, "fn zero %fn void bool \\void: true"];
    for (const name of ["zero", "@zero"]) {
        add("let f %fn void . " + name + "\nf", 7, [], [zero]);
        add("let f %fn void .T " + name + "\nlet n %.T read 3\nn", 3, [zero]);
        add("let f %fn void bool " + name + "\nif f 27 0", 27, [], nullary);
        add("let _ %fn void . " + name + "\n0", { code: "type.overload.ambiguous", marked: "zero" }, [], nullary);
    }
    add("let f %fn void i32 factory\nf", 7, [], [zero, factory]);
    add("let make %fn void . factory\nlet f %fn void i32 make\nf", 7, [], [zero, factory]);
    add("let n zero\nn", 7, [], [zero]);

    const ambiguous = { code: "type.overload.ambiguous", marked: "read" };
    const noMatch = { code: "type.overload.no_match", marked: "read" };
    for (const name of ["read", "@read"]) {
        add("apply %fn i32 bool " + name + " 3", 22, apply);
        add("apply %fn i32 i32 " + name + " %i32 3", 3, apply);
        add("accept %fn i32 . " + name + " 3", 3, [accept]);
        add("select %fn i32 . " + name + " 3", 3, select);
        add("select %fn . . " + name + " true", 22, select);
        add("apply %fn i32 . " + name + " 3", ambiguous, apply);
        add("let f %fn i32 . %fn . bool " + name + "\nto_number f 3", 22);
        // 関数値の部分型から .B、後続の値から .A を決定する。束縛には期待型を与えない。
        add("let b pass %fn . bool " + name + " 3\nto_number b", 22, [pass]);
        add("let x pass %fn . i32 " + name + " 3\nx", 3, [pass]);
    }
    add("accept %fn i32 i32 make 0 4", 4, [accept, ...make]);
    add("accept %fn i32 i32 make %i32 0 4", 4, [accept, ...make]);
    add("apply %fn bool i32 read 3", noMatch, apply);
    const mismatch = { code: "type.annotation.mismatch", marked: "%bool" };
    for (const expr of ["to_number keep read 5", "read 5 |> to_number", "5 |> read |> to_number", "read 5 |> keep |> to_number"]) {
        add("let x %bool " + expr + "\nto_number x", mismatch, [keep]);
    }

    // 再帰呼び出しで非復帰を表し、両処理系が検査できる式だけで構成する。
    // 実行時には値を返す側を選ぶ。検査時には両方の分岐を扱う。
    const stop = "fn stop %fn i32 never \\n: stop n";
    const forward = "fn forward %fn i32 never \\n: stop n;";
    add("if true 42 stop 1", 42, [stop], []);
    add("if false stop 1 43", 43, [stop], []);
    add("if true:\n    then: 44\n    else: %i32 stop 2", 44, [stop], []);
    add("if false:\n    then: stop 3\n    else: read 45", 45, [stop]);
    add("let x if true 46 stop 4\nread x", 46, [stop]);
    add("let f %fn i32 never @stop\nif true 47 f 5", 47, [stop], []);
    add("if true 48 forward 6", 48, [stop, forward], []);
    add("let x %never 7\n0", { code: "type.annotation.mismatch", marked: "%never" }, [], []);

    // セルフホスト版の公開検査結果からも選択先を観測する。
    // impure の定義が一つあるとき、純粋な呼び出し元がその定義を選んだ場合だけ失敗する。
    const effect = { code: "effect.pure.calls_impure", marked: "read" };
    for (const impure of [0, 1]) {
        const candidates = read.map((decl, i) => i === impure ? decl.replace("%fn", "%impure fn") : decl);
        const label = impure === 0 ? "i32 側が impure " : "bool 側が impure ";
        add("%i32 %. read 5", impure === 0 ? effect : 5, [], candidates, label);
        add("let anchor %.T true\nlet x keep %.T read 5\nto_number x", impure === 1 ? effect : 22, [keep], candidates, label);
        add("let anchor %.T 0\nlet x 5 |> %.T read\nx", impure === 0 ? effect : 5, [], candidates, label);
        add("%i32 5 |> read |> keep", impure === 0 ? effect : 5, [keep], candidates, label);
        add("let x 5 |> read |> keep |> to_number\nx", impure === 1 ? effect : 22, [keep], candidates, label);
        add("let x %bool %. read 1\nto_number x", impure === 1 ? effect : 22, [], candidates, label);
        add("let mut slot 0\nset slot keep read 5\nslot", impure === 0 ? effect : 5, [keep], candidates, label);
        add("let mut slot false\nset slot keep read 5\nto_number slot", impure === 1 ? effect : 22, [keep], candidates, label);
    }
    return inputs;
}

function expectedErrors(input: Input): Diagnostic[] {
    if (typeof input.expected === "number") return [];
    const { code, marked } = input.expected;
    const at = input.source.lastIndexOf(marked);
    assert.ok(at > input.source.indexOf("fn main"), input.name);
    const start = Buffer.byteLength(input.source.slice(0, at));
    return [{ code, start, end: start + Buffer.byteLength(marked) }];
}

// 検査本体は全例で共有する。各入力は実行時に受け取り、字句解析の前に UTF-8 を検証する。
const checker = String.raw`#entry main
#target core
#no_prelude
#import "alloc/io/bytebuilder" as builder
#import "alloc/io/bytebuf" as bytes
#import "core/math" as *
#import "core/option" as *
#import "core/result" as *
#import "core/str" as text
#import "neplg2/core/check/module/function_body" as *
#import "neplg2/core/infra/diag" as *
#import "neplg2/core/module/loader" as *
#import "neplg2/core/pipeline" as *
#extern "test" "input" fn input_byte %impure fn i32 i32
#extern "test" "byte" fn report_byte %impure fn i32 unit
#extern "test" "span" fn report_span %impure fn i32 impure fn i32 unit
#extern "test" "summary" fn report_summary %impure fn i32 impure fn i32 impure fn i32 unit

fn program %impure fn i32 str \length:
    let mut source unwrap_ok builder::byte_builder_with_capacity length
    let mut i 0
    while lt i length:
        do:
            set source unwrap_ok builder::push source input_byte i
            set i add i 1
    unwrap_ok bytes::from_utf8 unwrap_ok builder::finish source

fn report %impure fn SelfhostDiagnostic unit \diag:
    let code selfhost_diag_code_name diag.code
    let mut i 0
    while lt i text::len code:
        do:
            report_byte text::byte_at_or code i -1
            set i add i 1
    match diag.primary_label:
        Option::None: report_span -1 -1
        Option::Some label: report_span label.span.start label.span.end

fn main %impure fn i32 i32 \length:
    let vfs unwrap_ok selfhost_vfs_add unwrap_ok selfhost_vfs_new "main.nepl" program length
    match selfhost_pipeline_load_root &vfs selfhost_compile_request_default "main.nepl":
        Result::Err diag: report diag
        Result::Ok loaded:
            match selfhost_pipeline_check_loaded_root &loaded:
                Result::Err diag: report diag
                Result::Ok summary:
                    let body summary.functions
                    report_summary body.checked_expressions body.deferred_expressions body.deferred_functions
            selfhost_pipeline_loaded_root_free loaded
    selfhost_vfs_free vfs
    0
`;

function checkSelfhost(module: WebAssembly.Module, source: string) {
    const input = Buffer.from(source, "utf8");
    assert.equal(input.toString("utf8"), source, "入力を UTF-8 に変換できない");
    let cursor = 0;
    const errors: Diagnostic[] = [];
    const bytes: number[] = [];
    const summaries: number[][] = [];
    const { main } = new WebAssembly.Instance(module, {
        test: {
            input(offset: number) {
                if (offset !== cursor || offset >= input.length) {
                    assert.fail(`入力位置が不正である。期待位置 ${cursor}、要求位置 ${offset}、全長 ${input.length} バイト`);
                }
                return input[cursor++];
            },
            byte(value: number) {
                assert.ok(value >= 0 && value <= 255);
                bytes.push(value);
            },
            span(start: number, end: number) {
                errors.push({ code: Buffer.from(bytes).toString("utf8"), start, end });
                bytes.length = 0;
            },
            summary(checked: number, expressions: number, functions: number) {
                summaries.push([checked, expressions, functions]);
            },
        },
    }).exports;
    assert.ok(typeof main === "function");
    assert.equal(main(input.length), 0);
    assert.equal(cursor, input.length, "入力の末尾まで読み取っていない");
    assert.equal(bytes.length, 0);
    assert.equal(summaries.length + errors.length, 1);
    if (summaries.length > 0) {
        const [[checked, expressions, functions]] = summaries;
        assert.ok(checked > 0, "セルフホスト版が式を検査していない");
        assert.deepEqual({ expressions, functions }, { expressions: 0, functions: 0 }, "セルフホスト版に未検査の式または関数が残る");
    }
    return errors;
}

type RustDiagnostic = { severity: string; code: string; primary: { start: number; end: number } };

test("型注釈、部分的な関数型、パイプの候補選択と診断範囲を両処理系で照合する", async t => {
    const inputs = examples();
    const { api } = await loadCompilerFromCandidates(candidateDistDirs());
    const files = loadStdlibVfsFromFs(path.resolve(__dirname, "../stdlib"));
    const scope = compilerSessionScope(api);
    const { session, invoke } = scope;
    try {
        for (const delimiter of String.fromCodePoint(40, 41, 0xff08, 0xff09)) {
            assert.ok(!checker.includes(delimiter));
            for (const input of inputs) assert.ok(!input.source.includes(delimiter), input.name);
        }
        const bytes = invoke(() => session.compile_source_with_vfs_and_profile("/virtual/ascription.nepl", checker, files, "release"));
        const module = new WebAssembly.Module(Uint8Array.from(bytes));
        for (const input of inputs) {
            await t.test(input.name, () => {
                const expected = expectedErrors(input);
                const { diagnostics }: { diagnostics: RustDiagnostic[] } =
                    invoke(() => api.analyze_semantics_with_vfs("/virtual/main.nepl", input.source, {}));
                const rust = diagnostics.filter(d => d.severity === "error")
                    .map(d => ({ code: d.code, start: d.primary.start, end: d.primary.end }));
                const selfhost = checkSelfhost(module, input.source);
                assert.deepEqual({ rust, selfhost }, { rust: expected, selfhost: expected }, input.source);
                if (typeof input.expected !== "number") return;
                const code = invoke(() => session.compile_source_with_vfs_and_profile("/virtual/main.nepl", input.source, {}, "release"));
                const program = new WebAssembly.Module(Uint8Array.from(code));
                assert.deepEqual(WebAssembly.Module.imports(program), []);
                const { main } = new WebAssembly.Instance(program).exports;
                assert.ok(typeof main === "function");
                assert.equal(main(), input.expected, input.source);
            });
            scope.assertActive();
        }
    } finally {
        scope.free();
    }
});
