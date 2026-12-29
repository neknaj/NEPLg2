エラーは間に合わせの修正ではなく、原因を特定し、根本から修正すること  

# plan.md
plan.mdに作りたいものの説明が載っているので必ず確認してください  
人が書き換えるので変更しないでください  
変更が必要だと考える場合はnote.n.mdに記述してください  
# note.n.md
note.n.mdは自由に書き換えて構いません  
現在の実装状況、plan.mdと実装との差異などについてかならず記述し、更新してください  
# todo.md
todo.mdはこれから実装する内容のみ記録し、実装完了したものは削除してください
完了の報告はnote.n.mdで行います

# 作業進捗
実装方針、設計、レビュー、測定条件と測定結果は GitHub Wiki に記録する。
作業の状態と完了条件は `doc/neplg2/implementation_progress.md` で管理する。項目の追加前に現行の方針、実装、テストと照合し、同じ原因と検証方法を持つ事項は既存の項目にまとめる。
検証後に判定の根拠と基準日を更新し、`node nodesrc/implementation_progress.cts --write` で集計し、`node nodesrc/implementation_progress.cts --check` で検査する。

# doc
doc/に適宜ドキュメントを作成してください  
これは自由に書き換えて構いません  
docは全体として一貫性のある書き方となるようにしてください  

# NEPL の構文
括弧は，これを許さない。
NEPL の式と型は括弧なしの前置記法で記述する。式の範囲は引数の個数と型，字下げ，パイプに従う。
標準ライブラリ，セルフホストコンパイラ，サンプル，文書の用例，テスト，生成する NEPL コードにも適用する。
括弧なしで正しい式を処理できない場合は，処理系の原因を調査し，括弧を補う迂回実装を避ける。

# 開発方法
常にPlanを作成して計画的に進めること  
変更内容に関するコメントは付けないこと 「ここから変更」などのコメントは禁止 変更場所を説明するときはソースコードの外で、「○○を○○に変更しました」とテキストで説明すること  
コメント内容はコードのより抽象的な説明を行うこと 処理の流れや処理の目的が分かるように書くこと ドキュメントコメントを活用すること ある処理を変更した時には、それに伴って変更するべきコメントがないかよく確認すること  
不必要な変更を加えないこと エラーログなどがない限り適切に動作しているのだから、変更が必要な部分以外に変更を加えないこと 勝手に既存の機能を削除しないこと 改行やインデントを含むコーディングスタイルなども勝手に変えないこと  
実装を変更したとき、README.mdや/docを更新する必要がないか良く確認し、必要があれば更新すること  
エッジケースを想定しながら適切なテストを書くこと  
大きくなってきたファイルは適宜適切な形に分割すること  
ファイル名やファイル分割、クラス名や関数名など、適宜リファクタリングを行うこと  

# git commit
AGENTとして開発しているとき、git commitは適宜行ってください  
commitする前に、テストの通過を確認しなさい  

# テスト
trunk buildした後nodesrc/cli.jsのテストを実行し、outputのjsonを確認すること

## NEPL stdlib

標準ライブラリは `stdlib/` に配置する。共通処理は `core/`，動的な記憶領域を使う処理は `alloc/`，環境に依存する処理は `platforms/` に分ける。

### コメントの付け方
NEPL stdlib には日本語でコメントを付けます
stdlib/nmでサポートする拡張markdownの形式で書きます
ファイルの先頭に、これは何に関する機能を集めたライブラリなのかを書きます
各関数の手前に、これは何をする関数で、どのようなアルゴリズムで実装されているかの説明を書きます
使用する上での注意点、計算量や制約や重要な仕様など、も丁寧に記述します

記述例

````neplg2
//: `unwrap_err` は `Result::Err` の[値/あたい]を[返/かえ]す。
//: `Result::Ok` を受け取るとトラップを生じる。両方の可能性がある場合は `match` を使う。
//:
//: neplg2:test
//: ret: 4
//: ```neplg2
//:| #entry main
//:| #target core
//:| #no_prelude
//:| #import "core/result" as *
//: fn main %fn void i32 \void:
//:     let failure %Result bool i32 err 4
//:     unwrap_err failure
//: ```
//:
//: neplg2:test[should_panic]
//: ```neplg2
//:| #entry main
//:| #target core
//:| #no_prelude
//:| #import "core/result" as *
//: fn main %fn void i32 \void:
//:     let success %Result bool i32 ok true
//:     unwrap_err success
//: ```
//:
//: neplg2:test[compile_fail]
//: ```neplg2
//:| #entry main
//:| #target core
//:| #no_prelude
//:| #import "core/result" as *
//: fn main %fn void i32 \void:
//:     let failure %Result bool i32 err "text"
//:     unwrap_err failure
//: ```
pub fn unwrap_err <.T, .E> %fn Result .T .E .E \r:
    match r:
        Result::Err e:
            e
        Result::Ok _:
            #intrinsic "unreachable"
````

## NEPLg2.1 のセルフホストコンパイラ

[セルフホスト版の設計](doc/neplg2/self_host_neplg21_compiler_design.md)に従う。
`stdlib/neplg2/core/` は WASI に依存させず，WASI を使う CLI は `stdlib/neplg2/cli/` に置く。
共通の中間表現とコード生成には `stdlib/compiler/` を用いる。コメントは日本語で記す。
