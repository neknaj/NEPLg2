# NEPLg2 Getting Started

このチュートリアルでは、NEPLg2 でアプリケーションやセルフホストコンパイラの[基礎/きそ]となるコードを[書/か]く。[最初/さいしょ]に `Result`、`Option`、`match` で[失敗/しっぱい]や[値/あたい]がない[場合/ばあい]を[扱/あつか]う。[続/つづ]いて `char` とバイトの[違/ちが]い、テキストの[扱/あつか]い、コレクションの[所有権/しょゆうけん]を[学/まな]ぶ。[競技/きょうぎ]プログラミングの[例/れい]は[応用編/おうようへん]にまとめた。

コード[例/れい]は[原則/げんそく]として `neplg2:test` で[実行/じっこう]できる。[入門編/にゅうもんへん]では、メモリを[直接/ちょくせつ][操作/そうさ]する `alloc_raw` や `MemPtr`、[失敗時/しっぱいじ]にプログラムを[停止/ていし]させる `unwrap_ok` の[使用/しよう]を[勧/すす]めない。[失敗/しっぱい]する[可能性/かのうせい]がある[処理/しょり]は `Result` を[返/かえ]し、[呼/よ]び[出/だ]し[側/がわ]で `match` を[使/つか]って[結果/けっか]を[調/しら]べる。

## Part 0: [実行環境/じっこうかんきょう]と[最小構成/さいしょうこうせい]

- [01 Hello World](01_hello_world.n.md)
- [02 test harness](02_test_harness.n.md)

## Part 1: [値/あたい]、[式/しき]、[関数/かんすう]

- [03 [値/あたい]と[型/かた]](03_values_and_types.n.md)
- [04 [前置/ぜんち][呼/よ]び[出/だ]しと pipe](04_prefix_calls.n.md)
- [05 [関数/かんすう]、block、[末尾式/まつびしき]](05_functions_and_blocks.n.md)
- [06 if と match](06_if_and_match.n.md)

## Part 2: [失敗/しっぱい]を[型/かた]で[扱/あつか]う

- [07 Option](07_option.n.md)
- [08 Result](08_result.n.md)
- [09 [小/ちい]さな[検証/けんしょう] project](09_validation_project.n.md)

## Part 3: [文字列/もじれつ]、byte、char

- [10 [文字列/もじれつ]と text](10_string_and_text.n.md)
- [11 ByteBuf と text I/O](11_bytebuf_and_text_io.n.md)
- [12 char と ASCII](12_char_and_ascii.n.md)

## Part 4: collection と[所有権/しょゆうけん]

- [13 Vec の[基本/きほん]](13_vec_basics.n.md)
- [14 collection の[読/よ]み[取/と]り](14_collection_reads.n.md)
- [15 move と borrow](15_move_and_borrow.n.md)
- [16 cleanup と Drop [方針/ほうしん]](16_drop_and_cleanup.n.md)

## Part 5: module、generic、trait

- [17 import と module](17_imports_and_modules.n.md)
- [18 generics](18_generics.n.md)
- [19 trait と bound](19_traits_and_bounds.n.md)
- [20 namespace と method [呼/よ]び[出/だ]し](20_namespace_and_methods.n.md)

## Part 6: [実践/じっせん] project

- [21 FizzBuzz](21_project_fizzbuzz.n.md)
- [22 [小/ちい]さな parser](22_project_parser_small.n.md)
- [23 config validator](23_project_config_validator.n.md)
- [24 byte output](24_project_byte_output.n.md)

## Advanced / Appendix

- [90 [競技/きょうぎ]プログラミング[導入/どうにゅう]](90_competitive_programming_intro.n.md)
- [91 sort / search / prefix sum](91_sort_search_prefixsum.n.md)
- [92 graph / BFS / DP](92_graph_bfs_dp.n.md)
- [95 target と WASI notes](95_target_and_wasi_notes.n.md)
- [99 [旧/きゅう] tutorial からの[移行/いこう]](99_migration_notes.n.md)

## [推奨/すいしょう]する[読/よ]み[方/かた]

1. Part 0 で `#entry`、`#target`、`std/test` の[使/つか]い[方/かた]を[確認/かくにん]する。
2. Part 1 で[式/しき]、[関数/かんすう]、`match` の[書/か]き[方/かた]を[覚/おぼ]える。
3. Part 2 [以降/いこう]は、[処理/しょり]の[失敗/しっぱい]やデータの[欠損/けっそん]を[値/あたい]として[返/かえ]し、[呼/よ]び[出/だ]し[側/がわ]で[扱/あつか]う。
4. Part 3 と Part 4 は、セルフホストコンパイラの[字句解析器/じくかいせきき]や[構文解析器/こうぶんかいせきき]、[標準/ひょうじゅん]ライブラリのコードを[読/よ]むための[基礎/きそ]となる。
5. [入門編/にゅうもんへん]を[終/お]えたら、Advanced から[必要/ひつよう]な[章/しょう]を[選/えら]んで[読/よ]む。
