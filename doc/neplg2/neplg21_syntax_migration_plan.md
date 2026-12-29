# NEPLg2.1 surface syntax migration plan

## 位置づけ

この文書は、現行 Rust 実装の NEPLg2 を NEPLg2.1 の表層構文へ切り替えるための設計・実装計画である。

NEPLg2.1 は現行 `nepl-core/`、`stdlib/`、`tests/`、`tutorials/` をそのまま発展させる移行であり、NEPLg3 実装ではない。`doc/neplg3/` は今後も大きく変わり得る未確定の参考資料として扱う。NEPLg2.1 の実装中に、NEPLg3 文書を現在の正仕様として扱ってはならない。

2026-05-24 時点の開発方針は Zenn 記事「私のソフトウェアの設計指針: マルチプラットフォーム対応と静的検査の活用」に従う。試作段階で免除されるのは後方互換の保証であり、設計品質・静的検査・ドキュメント・issue 管理は免除されない。

## 目的

NEPLg2.1 では、型注釈、型式、関数リテラルを NEPL の前置記法に揃える。

- 型注釈は `<T>` ではなく `%T` と書く。
- 型適用は `Vec<i32>` ではなく `Vec i32` と書く。
- 関数型は `fn A B` の前置形で書き、複数引数は `fn A fn B C` と表示する。
- unit 型と unit 値は `unit` と書く。
- 0 引数関数 marker は `unit` ではなく `void` と書く。
- 関数リテラルの引数は `\a\b:` と書く。
- 関数呼び出し側の明示 generic postfix `f<T>` は撤廃し、周辺の型注釈・引数・戻り値期待型から解決する。

これは表層構文の移行であり、Resource IR、ownership、borrow、drop、monomorphize、codegen の意味論を変えるものではない。frontend は NEPLg2.1 構文を既存の typed HIR へ正規化し、後続 phase へ構文差分を漏らさない。

## NEPLg2.1 構文

### 型注釈

```neplg2
let n %i32 40
let values %Vec . unwrap_ok filled 3 7
%Result i32 str some_result
```

型注釈 `%T expr` は `expr` に期待する型 `T` を伝える。構文解析器は `PrefixItem::TypeAnnotation` を作り、型検査器は `TypeExpectation::explicit_ascription` を通じて引数と結果の型を照合する。型注釈自体は実行時に命令を生成しない。

パイプの左辺は右辺の呼び出しの第一引数になる。次の式では最後の `unwrap_ok` が `Result Stack i32 .` を受け取る。これで `Stack` の `push` が選ばれ、その第一引数から先頭の `new` まで型が伝わる。`Vec` の同名の関数を同時に読み込んでも、各段に型を書く必要はない。

```neplg2
let st %Stack i32:
    new
    |> unwrap_ok
    |> push 10
    |> unwrap_ok
```

関数の結果が第一引数の型に依存しない場合、結果の型だけから第一引数の型は決められない。例えば `fn ignore <.T> %fn .T i32 \_: 0` では、`%i32 source |> ignore` と書いても `source` の戻り値を `i32` に限定できない。前置呼び出し `%i32 ignore source` も同様である。

### `.` は型を一つ推論させ、`.T` は同じ型を繰り返し指定する

`%Vec .` はコレクションを `Vec` に絞り、要素型を推論に委ねる。上の `filled 3 7` では第2引数の `7` から要素型が `i32` に決まる。`filled 3 3.5` なら `f32`、`filled 3 "abc"` なら `str` に決まる。`let xs %Vec . unwrap_ok new` は要素の型を決める情報を含まない。この場合は `let xs %Vec i32 unwrap_ok new` と書く。後の行に現れる `push` を使って先の `new` の型を決めることはできない。

`.` は出現ごとに新しい型変数を表す。二つの型引数を取る `Duo` で `%Duo . .` は `Duo 4 true` を受け入れる。`%Duo .T .T` は同じ型を要求するため、この値を受け入れない。`.` の直後に空白があればラベル名は続かない。`%Vec .` は要素型の推論を要求する。小数点や `v.len` のフィールド選択はそれぞれの構文に従う。

関数の型パラメータ `<.T>` は呼び出す側が決める。例えば `fn id <.T> %fn .T .T \x: x` は引数を返せるが、同じシグネチャで常に `42` を返す定義は `id true` の結果型を満たせない。宣言のないラベルを局所注釈で使うと、その位置で推論した型を同じブロックと内側のブロックで共有する。内側で初めて使ったラベルは外側や隣の `match` の腕には伝わらない。別の関数の `.T` や型名 `T` とも区別する。

型パラメータを持つ関数を値として渡す場合も、一つの式で型を決める。`let f %fn i32 i32 @id` は `.T` を `i32` に決める。`let f @id` の次の行に `f 7` と書いても、先の式で不足した情報は補えない。

### `_` は値を受け取る位置に名前を付けない

`let _ expr` は `expr` を一度評価する。関数の仮引数 `\_` と `Result::Err _:` の `_` も値を受け取る。いずれも名前を導入せず、引数の個数、型、所有権の検査は通常どおり行う。`match` の `_:` は残りのパターンを受け入れる。値を参照するには `_value` などの名前を付ける。`set _`、型注釈 `%Vec _`、型ラベル `._` は使えない。

`plan.md` の「型」「型推論」に従い、型の指定を省略できる範囲は、その式の検査が終わるまでに型が決まる部分とする。回帰例は `tests/compiler/type_wildcards.n.md` と `nepl-core/tests/type_labels.rs` にある。

### 型式

NEPLg2.1 の型式は前置形で書く。

```text
i32
Vec i32
Result i32 str
&Vec i32
&mut Vec i32
fn i32 i32
fn i32 fn i32 i32
impure fn void i32
```

### 関数を返す定義

関数の定義では、仮引数の個数によって引数型と結果型の境界が決まる。次の `first` は二つの整数を受け取る。`select` は一つの整数を受け取り、整数から整数への関数を返す。両者の型注釈は一致する。

```neplg2
fn id %fn i32 i32 \x: x
fn first %fn i32 fn i32 i32 \x\_: x
fn select %fn i32 fn i32 i32 \_: @id
```

`select 0 7` では `select 0` の結果を `7` に適用する。`first 0 7` では二つの引数をまとめて `first` に渡す。`first 0` による部分適用は許可しない。関数値を引数として渡す場合には `@id` のように記述する。[関数値の回帰検査](../../nepl-core/tests/overload/function_values.rs)は、返却と直接の適用、パイプ、引数の個数と診断位置を検査する。

### 丸括弧の診断

NEPL の式、型、宣言、コンパイル指令に丸括弧は使用できない。[構文解析器](../../nepl-core/src/parser.rs)は最初の該当文字を `parser.parentheses_not_allowed` で示し、構文木の生成を中止する。文字列、文字リテラル、コメントと埋め込み先の言語に含まれる丸括弧はこの規則の対象外である。

前置式は引数の個数と型によって区切る。中間値には `let` で名前を付けられる。`#intrinsic` の単純な引数は空白で区切り、呼び出しを含む引数は字下げして一行に一式を記す。

```neplg2
#intrinsic "store" <i32>:
    ptr
    add x 1
```

外部への作用を伴う関数型は `impure fn A B` と書く。過去の draft や `doc/examples/` に残る `%fn*` は NEPLg2.1 の正規表記ではなく、移行対象である。

`unit` は NEPLg2.1 の unit 型・unit 値を表す keyword である。0 引数関数 marker は `void` を使う。`fn void T` は「0 引数で `T` を返す関数」として正規化し、`\void` は 0 引数の関数リテラルを表す。`fn unit T` は `unit` 型の引数を 1 個取る関数型である。この詳細は [zero_arg_void_marker_spec.md](./zero_arg_void_marker_spec.md) を正とする。

### 関数リテラル

```neplg2
let add_2 %fn i32 fn i32 i32 \arg1\arg2:
    add arg1 arg2

let now %impure fn void i32 \void:
    clock_now_i32
```

関数リテラルは、当面は既存 parser と同じく private `FnDef` と関数値式へ desugar する。NEPLg2.1 では記法だけを変え、capture semantics や closure 表現を新しく導入しない。

### `fn` 宣言

NEPLg2.1 でも `fn name` は `let name` の関数定義向け糖衣構文として残す。

```neplg2
fn add_2 %fn i32 fn i32 i32 \arg1\arg2:
    add arg1 arg2
```

この方針は現行 NEPLg2 self-host 計画との整合性を優先する。将来の NEPLg3 が `let` のみに統一するかどうかは、この移行の正仕様ではない。

### 入れ子の関数で外側の型と値を使う

内側の関数は、定義位置で見える型ラベルを引き継ぐ。次の `inner` の戻り値は `outer` が受け取った値と同じ型になる。呼び出し側は `outer 12` で `.T` を `i32` に、`inner true` で `.U` を `bool` に決める。

```neplg2
fn outer <.T> %fn .T .T \x:
    fn inner <.U> %fn .U .T \_: x
    inner true
```

内側の宣言に `<.T>` を書くと、新しい型パラメータを導入する。`fn inner <.T> %fn .T .T \_: x` と書き換えた場合、`inner true` は `bool` を返す必要がある。外側が受け取った `i32` をそのまま返せない。外側で `let n %.K 5` と型を決めてある場合も、内側が `<.K>` を宣言したときだけ別の型を選べる。

関数が取り込む変数は定義位置で決まり、直接呼び出すたびにその時点の値を渡す。呼び出し側に同名の引数や局所変数があっても、参照先は変わらない。取り込んだ値には `set` できない。外側の変数を更新するには、関数が新しい値を返し、呼び出し元で代入する。

名前付き関数から作る関数値は、関数の識別情報だけを保持する。外側の型パラメータだけに依存する関数は、単相化で型が決まるので関数値として渡せる。外側の値を必要とする関数は、別の関数を通してその値を使う場合も含めて、直接呼び出すか、必要な値を引数に明記する。

```neplg2
fn main %fn void i32 \void:
    fn id <.T> %fn .T .T \x: x
    let test %fn bool bool @id
    let value %fn i32 i32 @id
    if test true value 12 0
```

この例では二つの注釈が独立に `id` の型引数を決める。`value true` は `i32` の引数を必要とする位置に `bool` を渡すため、型検査で拒否する。共通の入力と期待値は `tests/compiler/nested_generics.n.md` にある。

### 前置式の引数を型で区切る

[設計者の解説](https://zenn.dev/bem130/articles/8b6fe66d473e81)は、前置式で関数名と引数の個数から式の範囲を求める設計を述べている。同名の関数に異なる個数の引数を認めると、関数名だけでは範囲を決められない。そこで Rust 版の型検査器は、同じファイルの同名関数について、引数型から式の終端を特定できることを要求する。これは NEPLg2.1 のオーバーロードに伴う実装上の判断である。

例えば `calc %fn i32 i32` と `calc %fn i32 fn i32 i32` があると、`outer calc 5 6` の `6` を `outer` と `calc` のどちらに渡すかを `5` の型から決められない。[宣言の検査](../../nepl-core/src/typecheck/binding_rules.rs)は、短い候補の全仮引数と長い候補の同じ位置の仮引数を同じ実引数で満たせる場合、両方の宣言位置を示して `type.overload.ambiguous` を報告する。型変数 `.T` に `i32` を代入すると両方の仮引数を満たせる場合も、この規則を適用する。候補ごとに型変数を具体化し、試行中の型の束縛を照合後に破棄する。

文字リテラルも呼び出しの範囲を左右する。例えば `select` に `char` を受け取る候補と、二つの `i32` を受け取る候補があると、`outer select 'x' 3` で先頭の `'x'` が両方の候補に適合する。`char`、`i32`、`u8` はいずれも U+0000 を表せるため、短い候補の最後までにほかの引数で区別できない組は、宣言時に拒否する。`Vec char` と `Vec i32` のような複合型にはリテラルの規則を適用しない。

引数の個数が等しい候補では、[注釈の検査](../../nepl-core/src/typecheck/ascription.rs)が `%char 'x'`、`%i32 'x'`、`%u8 'x'` をそれぞれ指定の型に確定する。注釈のない `'あ'` は U+3042 なので `u8` の範囲を超える。`char` と `i32` がともに適合してほかの引数や返り値から決定できない場合は、呼び出し位置で曖昧さを報告する。

一方、`quote` が `str` を受け取る場合と `StringBuilder`、`str` を順に受け取る場合は、第 1 引数の型が異なる。`s |> quote` は文字列を返し、`out |> quote s` はビルダーを返す。引数に別の前置式を使ったとき、[呼び出しの簡約](../../nepl-core/src/typecheck/call_reduction.rs)はその式を一つの値に置き換えてから引数の個数を数え直す。

[前置式とパイプの例](../../tests/compiler/overload_arity.n.md)は内側の呼び出しが外側の引数を消費しないことを検査する。[読み込みの検査](../../nodesrc/test_overload_arity.cts)は、定義を記述する順序と、同じファイルを別のファイルから読み込むかどうかを変えて結果を照合する。独立したモジュールの関数を同じ名前で取り込む場合には、呼び出し位置で見える候補を照合する。

### 関数値の型を一つの式の中で決める

`@f` は `f` の自動適用を抑止する。`f` が関数を保持する仮引数や局所変数であれば、その変数を読み出す。`@p.f` はフィールドの関数値を読み出す。いずれも関数の effect を保持する。`memo_call` が要求するのは定義を特定できる名前付き関数であり、局所変数に `@` を付けてもこの条件を満たさない。

次の `id` の二つの定義は引数の個数が等しい。`relay` の第 2 引数が `.T` を `i32` に決めるため、第 1 引数に渡せるのは `%fn i32 i32` の定義である。

```neplg2
fn id %fn i32 i32 \x: x
fn id %fn bool bool \x: x
fn relay <.T> %fn fn .T .T fn .T .T \f\x: f x

fn main %fn void i32 \void:
    relay @id 8
```

`let f %fn i32 . @id` でも同じ定義を選べる。`let f @id` はこの文の中で候補が一つに定まらないため、次の文が `f 8` であっても拒否する。期待する関数型が完全に決まっている場合は、同じ型に具体化できる総称関数と引数の型が固定された関数の優先順位を通常の呼び出しとそろえる。

関数型を要求する位置では `@` を省略できる。`consume select true` の `select` が `%fn bool (fn i32 i32)` で、`consume` が `%fn i32 i32` を受け取るときは、`select true` を評価してから結果を `consume` に渡す。[関数値を渡す例](../../tests/compiler/function_value_arguments.n.md)と[型検査のテスト](../../nepl-core/tests/overload/function_values.rs)に、宣言順や effect を変えた場合の期待値を記す。

### 同じブロックで後に宣言する値を使う

```neplg2
let y add x 4
let x 5
y
```

このブロックは `9` を返す。型検査器は `let x` をブロック内で先に見つけ、`x` を必要とする最初の文の直前に初期化式を置く。二つの文から参照しても初期化は一度で済む。関数値が単一の型を持つ関数を指す場合も、その宣言から呼び出しに必要な型を得られる。

`plan.md` は巻き上げる宣言を定めている。副作用の順序については、Rust 版は同じブロック内で依存する定義だけを繰り上げる。文の中の分岐や入れ子の関数の呼び出しがその値を必要とするときも、文を実行する前に初期化する。独立した文の相対順は保つ。最後の文が `let` なら、初期化の位置が変わってもブロックの型は `unit` になる。

`let mut` は宣言した位置で初期化する。`let a later`、`let mut n 5`、`let later n` の順では、`a` の初期化時に `n` を読めない。型検査器は `resolve.initializer.mutable_dependency` で参照と宣言の位置を示す。互いの初期値を必要とする `let a b` と `let b a` には `resolve.initializer.cycle` を返す。

同じブロックで同じ名前を再び宣言すると、新しい束縛はその初期化式の後から有効になる。`let x true` に続けて `let x if x 7 0` と書くと、条件は前の `bool` を読み、以後の `x` は `i32` の `7` を指す。

### 明示 generic postfix の撤廃

呼び出し側の `f<T>` / `Module::f<T,U>` / `Variant<T>` は NEPLg2.1 の正規構文ではない。

旧:

```neplg2
let a <Option<i32>> some<i32> 7
unwrap_ok<Vec<i32>, Diag> new<i32>
```

新:

```neplg2
let a %Option i32 some 7
%Vec i32 unwrap_ok new
```

単純な削除で意味が保てない場合は、周辺へ `%T` 注釈を追加する。これは regex 置換ではなく、呼び出し先 signature、期待戻り値、引数型、trait bound を見た semantic rewrite として扱う。

## frontend 境界

NEPLg2.1 移行で後続 phase を変えないため、frontend は次の境界を守る。

- lexer/parser は `%`、`\`、prefix 型式を受け付ける。
- parser/type frontend は NEPLg2.1 型式を既存 `TypeExpr` へ正規化する。
- 関数リテラルは既存 `FnDef` desugar を使う。
- call postfix generic は通常 source では禁止または移行診断にする。
- intrinsic や compiler-owned primitive の内部型引数処理は、source syntax とは分けて維持する。
- Resource IR へ NEPLg2.1 表層構文専用の node を持ち込まない。

## 移行単位

1. lexer/parser に `%` と `\` を追加する。
2. `%T expr` と `\a\b:` を既存 AST/HIR へ正規化する。
3. prefix 型式を実装し、関数型 chain を既存複数引数型へ flatten する。
4. unit 型・unit 値の `()` 表記を `unit` へ変換し、0 引数 marker は `void` へ分離する。
5. 実行対象 corpus の `<T>` 型注釈と型式を変換する。
6. generic postfix call を semantic rewrite で撤廃する。
7. README、doc index、tutorial、stdlib doc comment を NEPLg2.1 と NEPLg3 参考扱いに同期する。
8. selfhost 設計は NEPLg2.1 実装を踏まえて更新してから再開する。

### 2026-05-24 実装 checkpoint

- `%` 型注釈、prefix 型式、`\` lambda 引数は Rust frontend で受理し、既存 AST/HIR へ正規化している。
- `#extern` の `%...` signature は受理する。`#intrinsic` の型引数は compiler-owned directive syntax として `<...>` を維持する。
- `Stack<.T>.items : Vec<Option<.T>>` から `vec::free` を呼ぶ経路で、overload 候補選択が `Option<.T>: Copy` を generic impl pattern から認識できるようにした。
- 実行対象 corpus の `<TypeExpr>` 型注釈と function/lambda 外形は `nodesrc/neplg21_syntax_migrate.js` で大半を変換済みである。
- prefix 型適用境界は、現 checkpoint では parser-local arity hints を使っている。これは移行用の足場であり、kind resolver 化は `ISS-20260524T193635695Z-NEPLG2-1-PREFIX-TYPE-APPS-NEED-KIND-RESOLVER-A13F0C92` で扱う。
- explicit generic postfix はまだ正規構文として撤廃できていない。これは `ISS-20260524T085928138Z-NEPLG2-1-CORPUS-MIGRATION-NEEDS-SEMA-42A21754` の semantic rewrite として継続する。

## 検証

- `cargo test -p nepl-core --test typeannot`
- `cargo test -p nepl-core --test generics`
- `cargo test -p nepl-core --test functions`
- `cargo test -p nepl-core --test overload`
- `node nodesrc/implementation_progress.cts --check`
- `git diff --check`
- `trunk build`
- `node nodesrc/cli.js -i tests/playground_editor --playground-editor-tests -o json=tmp/playground-editor-neplg21-20260524.json`

大規模移行の途中で一時的に旧構文 fixture が落ちることはあり得る。ただし落ちている理由が NEPLg2.1 への正しい移行途中なのか、frontend 正規化や semantic rewrite の誤りなのかは個別に確認する。
