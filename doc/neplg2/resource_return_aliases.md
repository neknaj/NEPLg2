# 関数の戻り値と引数が同じ領域を指す条件

`RawCellAddressReturnSummary` は引数のどの部分と戻り値のどの部分が同じ領域を指すかを記録する。呼び出し元が引数の初期化を根拠に戻り値を読み出せるのは、その対応が対象の全経路で成立するときに限る。一方、解放の影響を調べる際には、一つの経路でも同じ領域を指し得る場所を候補に含める。

## 一つの候補が残っても、同一性は確定しない

次の表で `a` と `b` は異なる領域の先頭を指す引数とする。各行で左または右のいずれかの値を返す。戻り値を `r` とする。

| 左の経路 | 右の経路 | 初期化を引き継ぐ対応 | 解放時に調べる引数 |
| --- | --- | --- | --- |
| `a` | `a` | `r = a` | `a` |
| `a` | `b` | なし | `a`, `b` |
| `a` | 新たに確保した領域 | なし | `a` |
| `Data(a)` | `Empty` | `Data` の中身は `a` | `a` |
| `Data(a)` | `Data(b)` | なし | `a`, `b` |

[経路の合流処理](../../nepl-core/src/resource/initialized_alias.rs)は、すべての経路に共通する対応と、いずれかの経路で成立する対応を別々に保持する。列挙型のペイロードについては、対象と異なるバリアントを構築すると分かる経路だけを除外する。例えば [data_mem_view](../../stdlib/alloc/collections/vec/access/data.nepl) では `Empty` と `Invalid` がポインタを持たない。`Data` のポインタがどの領域を指すかは、`Data` を返し得る経路で決まる。バリアントを特定できない経路も判定に含める。

[アドレスの比較](../../nepl-core/src/resource/initialized_alias_groups.rs)は、各経路で代表となる位置の基点と、フィールドやオフセットを表す射影を照合する。同じ `MemPtr Token` を引数と戻り値に書くと、それぞれに異なる `TypeId` を割り当てることがある。`TypeId` を位置の比較に含めると、どちらの分岐でも引数を返す関数を経由しただけで、移動済みの値を再び読み出せる。各 `Place` には読み書きの検査に必要な型を保持する。[統合試験](../../nepl-core/tests/resource_ir/alias_paths.rs)では、元の位置と 8 バイト離れた位置のそれぞれについて、直接返す式と `if`、`match` の判定が一致する。

[呼び出しの解析](../../nepl-core/src/resource/initialized_alias_flow_apply.rs)は、各引数と戻り値の対応を先に列挙する。同じ場所やその一部に異なる対応が重なる場合、引数の位置を確定できない場合、間接呼び出しの候補が複数ある場合は、対応を候補として扱う。[中継関数の解析](../../nepl-core/src/resource/initialized_alias_flow_value_projection.rs)もこの区別を維持する。複数の間接呼び出し先がすべて同じ引数を返す場合にも、現状は候補にとどめる。

[型変数の束縛](../../nepl-core/src/types.rs)では確定済みの型を既存の `TypeId` で参照する。これにより `fill` で初期化した `i32` の領域から `if` の分岐内で `load` を実行する場合も、初期化時と読み出し時の要素型が一致する。[型検査の回帰試験](../../nepl-core/tests/typectx_checkpoint.rs)では、引数の順序を入れ替えた場合と型推論を取り消した場合を検査する。

`if flag (pass_through p) p` の `pass_through` が引数をそのまま返すとする。戻り値を `r` とすると、要約に `p` と `r` の対応、`p.raw` と `r.raw` の対応が同時に現れることがある。入出力の型が一致し、両側で同じフィールドを選択する場合、二つの対応は両立する。[要約の適用試験](../../nepl-core/src/resource/initialized_alias_flow_tests.rs)では、異なるフィールドを選択した場合とオフセットが不明な場合に初期化を保証しないことも検査する。

## 整数を選択する関数が返すアドレス

`unwrap_or (some 65) 0` は二つの整数から一つを選ぶ。どちらの値にも解放義務は生じない。一方、メモリ操作を許可したモジュールでは、同じ `i32` が確保済みの領域を指す場合がある。選択前の二つの値が異なる領域を指していれば、戻り値を解放しても、選ばれなかった領域の解放義務は残る。

[StorageIds](../../nepl-core/src/resource/owner_storage_ids.rs) は、整数の仮引数と列挙型の整数ペイロードに由来する識別子を、合流後も候補の集合として保持する。分岐の各経路は独立に識別子を発行する。内側の分岐で同じ番号が別の候補集合に対応した場合は、外側の合流点で集合ごとに識別子を割り当てる。関数内で実際に確保した領域を含む場合、引数の選択だけでは戻り値を説明できないため、確保に伴う義務を残す。

[selected_raw_argument](../../nepl-core/src/resource/lower_raw_selection.rs) は、実引数の真偽値リテラルや列挙型の構築式から選択先が確定する場合に、対応する引数またはペイロードと戻り値の関係を記録する。対象は引数を直接選ぶ式に限定する。分岐先が不明な場合や変数の再束縛を含む場合、候補に含まれることだけを根拠に解放義務を移さない。

[所有権の検査例](../../nepl-core/tests/resource_ir/owner_discard.rs)では `choose false p other` と `unwrap_or (some other) p` の戻り値を解放する。どちらも `p` のみが未解放となる。さらに `unwrap_or (some 1) p` では、戻り値の解放と `p` の解放漏れを個別に診断する。

[引数の消費判定](../../nepl-core/src/resource/owner_summary_consumed.rs)では、戻り値に現れ得る整数と、実際に領域を移動または解放する引数を区別する。例えば `if lt 0 end 1 end` で `end` が非正と確定しても、呼び出し元に解放義務は生じない。関数内に解放操作がある場合は、その経路に対応する義務を追跡する。

### 整数を複数のエラー候補に格納する場合

[添字を返す検査](../../tests/compiler/owner_integer_returns.n.md)では、同じ整数を二つのエラー候補に格納してから一方を返す。中間の列挙値が移動すると、添字の由来を表す仮の領域にも移動の記録が残る。[引数の消費の判定](../../nepl-core/src/resource/owner_summary_consumed.rs)は、関数内で領域を消費せず戻り値の由来だけを追跡する引数について、この記録を解放義務の移転から除外する。

実際に引数の指す領域を解放する関数や、確保済みの領域を返す関数には個別の所有権検査を適用する。[異なる確保領域の選択](../../nepl-core/tests/resource_ir/variant_paths.rs)では、どちらか一方の解放を省いた経路を拒否する。

## 入れ子の列挙型に所有者を移動する

`Result (Result T E) (Result T E)` では、外側と内側の判定の組合せごとに移動元を区別する。排他的な経路の所有者が同じ領域を指す場合も、移動前の各射影が持つ義務を記録する。同じ射影から別の戻り値の経路へ移動を反映する場合に限り、既に移動した先の情報を再利用する。[検査例](../../nepl-core/tests/resource_ir/variant_paths.rs)では、どちらの経路でも解放する場合を受理し、片方で解放を省くと診断を返す。

## 再帰呼び出しのたびに要約を増やさない

[戻り値の要約](../../nepl-core/src/resource/initialized_alias_flow.rs)は対応を整列して比較する。引数と戻り値の両側で同じ型の値を同じ順にたどる場合、親の対応から導けるフィールドの対応を重複して保持しない。異なるフィールド間の対応や、未確定のオフセットを含む経路は個別に保持する。

[オフセットの変換](../../nepl-core/src/resource/summary_projection.rs)は、呼び出し先の局所変数を引数と定数で表せる式に置き換える。表現できない場合は `Unknown` とする。呼び出し先の一時変数の番号は呼び出し元でも使われ得る。番号の一致から二つの値を同一視すると、無関係な定数で読み出し位置が確定する。

[回帰テスト](../../nepl-core/src/resource/initialized_alias_flow_tests.rs)は経路の順序、異なる引数、新たな確保、バリアント、再帰的なオフセット、一時変数の番号の衝突を扱う。解析が上限を超えた場合は `resource.raw.alias_limit` で処理を中断する。

[所有権の要約](../../nepl-core/src/resource/owner_summary_record.rs)は、アドレスにオフセットを加えただけの位置に `NoFreeObligation` を記録しない。例えば [lex_skip_trivia](../../stdlib/neplg2/core/syntax/lexer/byte.nepl) は、空白を読むと `add idx 1` を次の開始位置として再帰する。Resource IR は `i32` をアドレスとして使う場合にも対応するため、加算を `StorageOffset(1)` として追跡する。これを戻り値の構成要素として呼び出し元で復元すると、同じ加算が再帰のたびに連結され、要約が収束しない。

`StorageOffset(1), Deref` は実際に参照した位置を表す。この経路や構造体のフィールドには、解放義務がないという事実を保持する。所有者自体の移動や、解放済みの可能性を表す経路にも従来の追跡を適用する。[射影の区別](../../nepl-core/src/resource/owner_summary_record.rs)と[字句解析器の再帰](../../nepl-core/src/resource/owner_summary_tests.rs)を検査し、収束しない場合もテストが有限回で終了するようにした。

## ポインタを格納した領域とその参照先

[呼び出し先の要約](../../nepl-core/src/resource/initialized_summary_build.rs)は、親に当たる領域から順に初期化の事実を適用する。例えば `*header = data` と `*data = 31` を実行する関数では、`header` を返すと呼び出し元で `**header` を読める。親への書き込みは古い参照先の情報を消去するため、`**header` を先に復元すると、初期化済みの値を失う。書き込みの順序が逆でも、両方の書き込みが成立した経路では同じ結果を得る。内側の書き込みを省いた場合は読み出しを拒否する。

[セルの重なりの判定](../../nepl-core/src/resource/cell_state_raw_access.rs)は、同じ基点からのバイト位置と型の幅を使う。先頭から 4 バイトを移動したとき、位置 2 からの 4 バイトは一部を失う。位置 4 からの 4 バイトは維持される。位置か幅を確定できない場合は射影の包含関係で判定する。領域全体を解放する際には、その領域内の全要素を失効させる。

[読み出しの検査](../../nepl-core/tests/resource_ir.rs)では、`fd_read` の成功時にも、初期化済みの範囲を実際の読み込み量に制限する。例えば `nread > 0` を確認した経路では先頭の 1 バイトを読める。先頭の 4 バイトを読むには、少なくとも 4 バイトを受け取ったことを示す必要がある。バッファの容量から読み込み量は決まらない。

## 選別する前後の Vec で初期化済みの範囲を区別する

`Vec` の `filter` は入力の全要素を参照し、条件を満たした要素を出力に移す。選別後の要素数は入力の要素数と異なり得る。[ループの解析](../../nepl-core/src/resource/collection_slot_summary_build_transform_range.rs)は、添字が先頭から初期化済みの範囲を順にたどり、要素に対する操作が同じ記憶領域からの借用だけである場合に、その範囲を呼び出し先の要約に記録する。[呼び出し元の検査](../../nepl-core/src/resource/collection_slot_summary_replay.rs)は長さが 0 の場合に本体を適用しない。長さが未確定の場合、先頭要素の存在を仮定できるのは本体に入った経路に限る。

[戻り値の解析](../../nepl-core/src/resource/collection_slot_summary_return_range.rs)は、同じ要素数を保持する複数のフィールドを記録する。これにより、返された `Vec` の長さと内部のバッファの初期化済み要素数を対応付ける。再確保によって保存先が変わった場合は、移動後の所有者を基準に[戻り値の経路](../../nepl-core/src/resource/collection_slot_summary_return_path_value.rs)を決定する。

[破棄順序のテスト](../../tests/stdlib/vec_filter_drop.n.md)では各要素の `drop` が自身の値を出力する。入力 `[1, 2, 3]` から偶数を選び、選別後に `|` を出力してから結果を解放すると、出力は `13|2` となる。空の入力には容量を確保しておき、確保済みの領域と初期化済みの要素を区別する。

## 型情報を共有して HIR と Resource IR の操作を照合する

`TypeId` は各 `TypeCtx` の内部で型を識別する。Rust から [lower_hir_module](../../nepl-core/src/resource/lower.rs) と [compare_hir_resource_lowering_typed](../../nepl-core/src/resource/coverage.rs) を呼び出す際には、対象の HIR を生成した `TypeCtx` を両方に渡す。新しい `TypeCtx` を内部で生成していた `lower_hir_module_skeleton` と `compare_hir_resource_lowering` は廃止した。

`CollectionSlotTransformRange` は入力と出力を合わせて 1 回の操作として数える。入力の保存先と初期化済み要素数、出力の保存先と初期化済み要素数は個別に照合する。[resource_ir_transform_coverage_counts_one_operation_and_checks_both_ranges](../../nepl-core/tests/resource_ir.rs) は、操作の欠落と重複に加え、四つの参照先をそれぞれ失った場合を検査する。

## 呼び出しの結果を別の関数から返す

ビルダーに区切りを追加する関数を例に取る。最初の要素なら入力をそのまま `Ok` に包む。二つ目以降なら追記関数の `Result` をそのまま返す。追記関数は成功時に更新したビルダーを返し、失敗時に入力の領域を解放する。

| 経路 | 戻り値 | 呼び出し側の責任 |
| --- | --- | --- |
| 最初の要素 | `Ok` | 元の領域を引き継いだ値を使い切る |
| 追記に成功 | `Ok` | 返された領域を使い切る。再確保でアドレスが変わることがある |
| 追記に失敗 | `Err` | エラーを処理する。入力の領域は解放済みである |

[経路別の要約](../../nepl-core/src/resource/owner_summary_variant_terminal.rs)は、入力が消費済みであることを、合流前の各経路で記録する。呼び出し先がすべての経路で入力を消費する場合、検査器はその場で移動を記録する。呼び出し元がこの結果をそのまま返す分岐でも、移動済みという情報を戻り値の各選択肢に対応させる。列挙型の選択肢は型検査で確定した型から取得する。

もう一つの例は、関数内で確保した値を別の関数に渡し、`Ok` の中身を構造体で包み直す処理である。移動元が外側の関数の引数に対応しないときも、[所有権の検査](../../nepl-core/src/resource/owner_variant.rs)は現在の領域が生きているかを調べる。非所有の参照や複数の候補から選んだ領域を、新規に確保した領域とみなさない。

[回帰テスト](../../nepl-core/tests/resource_ir/owner_discard.rs)では、分岐の順序や記法、関数の段数を変えた。呼び出し側で成功値だけを解放すると通り、返された領域を捨てると解放漏れ、入力を再使用すると移動後の使用と診断される。

## 文字列とバイト列を含む列挙型

`ReadStream::Text` の文字列は共有できる。`ReadStream::Bytes` のバイト列には、確保した領域を解放する義務がある。列挙型全体を `Copy` として扱えない場合も、関数の入口で各選択肢の値を個別に判定する。

[引数の初期状態](../../nepl-core/src/resource/owner_summary_parameters.rs)を設定するとき、`Copy` の値自体が領域を参照できるという型情報だけから解放義務を生成しない。領域を所有する型の内部のアドレスは引き続き追跡する。呼び出し元の確保処理に由来する実際の移動と返却は関数の要約を使って検査する。[直接の呼び出しと転送関数の比較](../../nepl-core/tests/resource_ir/owner_discard.rs)では、文字列とバイト列をそれぞれ渡し、解放処理を省いたバイト列を拒否することも確かめる。

### 入力ストリームの消費とバッファの解放

[`std/io`](../../stdlib/std/io.nepl) と [`std/streamio`](../../stdlib/std/streamio.nepl) は [`alloc/io/traits`](../../stdlib/alloc/io/traits.nepl) の入出力関数を再公開する。`open bytes` は `ByteBuf` を複製せずに [`ByteInputStream`](../../stdlib/std/streamio/input.nepl) へ移動する。`ReadStream::Bytes bytes` もバッファの所有権を受け取る。どちらの入力も `read` または `close` で一度だけ消費する。

| 呼び出し | 選択するメソッド | バッファの所有権 |
|---|---|---|
| `let r %Result ByteBuf StdErrorKind read input` | `ByteReader::read` | `Ok` が入力の `ByteBuf` を保持する。呼び出し元で使用後に解放するか、別の処理へ移動する。 |
| `let r %Result str StdErrorKind read input` | `TextReader::read` | UTF-8 を検査して独立した文字列を生成する。成否にかかわらず入力の `ByteBuf` を解放する。 |
| `close input` | `Close::close` | 未読の `ByteBuf` を解放する。 |

バッファを保持したまま文字列を取得する場合は [`from_utf8 &bytes start end`](../../stdlib/alloc/io/bytebuf.nepl) を用いる。この操作は `ByteBuf` の指定範囲を借用する。

### 出力先と値の受け渡し

`write out value` は `out |> write value` とも書ける。[出力先と値の型が同じ場合](compiler_diagnostics_redesign_plan.md)も第 1 引数が出力先である。`value` が `str` なら `TextWriter::write`、`ByteBuf` なら `ByteWriter::write` を呼ぶ。成功時は出力先を `Ok` に格納し、失敗時は `Err` に `StdErrorKind` を格納する。`writeln` は文字列の書き込みに成功した場合に限り、返された出力先に LF を書き込む。改行の出力に失敗した場合も、先に書き込んだ文字列は出力済みである。

標準出力と標準エラー出力への `ByteBuf` の書き込みでは、成否にかかわらず入力の領域を解放する。未対応の出力先を指定した場合も解放する。[実行時の検査](../../nodesrc/test_io_ownership.cts)は、未読の入力、未対応の出力、標準出力と標準エラー出力への書き込み失敗を対象に、確保したアドレスと長さを解放時の値と照合する。

[`StreamWriter`](../../stdlib/std/streamio/writer.nepl) は未出力分を保持できる。`flush` や `close` の失敗時には `StreamWriterError` を受け取る。[`recover e`](../../stdlib/std/streamio/writer/state.nepl) が `Option::Some writer` を返した場合は、未出力分から書き込みを再開できる。再試行しない場合はエラーを `discard e` に渡して領域を解放する。[部分書き込みと再試行](io_write.md)では、出力済みのバイト列と未出力分の境界を説明する。

## 再計算回数の上限

[再計算の待ち行列](../../nepl-core/src/resource/summary_worklist.rs)は、関数の要約が変化した場合に依存元を再度検査する。整数の戻り値、初期化、コレクションの要素、所有権、ポインタ、領域の同一性の六つの解析に共通の停止条件を適用する。上限に達した時点で待ち行列が空なら解析は完了している。未処理の関数が残る場合は、その解析の種類と先頭の関数の定義位置を `resource.summary_limit` で報告し、コンパイルを終了する。個別の別名の展開上限は `resource.raw.alias_limit` で報告する。

[上限到達時の検査](../../nepl-core/src/resource/summary_limit_tests.rs)では、解析ごとに上限を 0 に設定して診断を検査する。同じキャッシュを保持したまま通常の条件で再度コンパイルし、空のキャッシュを用いて生成した Wasm と全バイトを照合する。この上限は関数を再検査する回数を制限する。関数内の式の数や解析時間には上限を設定しない。

## 反復と関数呼び出しを経由する初期化範囲

文字列の追記では、バッファの先頭から使用長までの全バイトに値が書き込まれている必要がある。確保時の容量と使用長を区別する。例えば 4 バイトの領域に 3 バイトを書き込み、容量を 16 バイトに拡張しても、引き続き読み出せるのは先頭の 3 バイトである。使用長の加算だけでは読み出せる範囲は増えない。

### 反復の入口と末尾

[反復の検査](../../nepl-core/src/resource/initialized_control/append_loop.rs)では、入口と初回の反復末から、所有者と使用長の組を抽出する。反復回数が 0 の場合には入口の状態がそのまま残る。初回に限って成立する整数の等式や別名を除いて本体を再検査し、全経路で維持される範囲を求める。所有者を再代入した場合は、新しい領域に対して同じ条件を検査する。

[別名の照合](../../nepl-core/src/resource/initialized_alias/loop_storage.rs)では、領域のアドレスに由来する値を追跡する。整数の加減算はアドレスの変位と同じ形式を取るため、添字の更新が別名の変化に見える場合がある。確定した別名、分岐ごとの別名、参照元をたどり、領域に由来し得る変数を残す。分岐の各経路と別名の対応を維持する。

### 呼び出し先の再検査

呼び出し先が引数の末尾に追記する場合、追記前の使用範囲は呼び出し元で確認する。追記に成功した経路でだけ、追加したバイト数を使用長に反映できる。呼び出し元に返せる保証は、同じ結果を返す全経路に共通する範囲である。

[再検査の記録](../../nepl-core/src/resource/initialized_prefix_proof/stack.rs)は一つの呼び出しを検査する間だけ共有する。関数と仮引数の前提が一致し、再帰を生じない場合に限り、完了した検査の結果を再利用する。検査する呼び出しの深さは 16、異なる前提で行う検査は合計 64 件、反復の再検査は 4 回を上限とする。上限に達して証明が成立しなかった場合は、通常の経路統合で確認できた範囲を維持する。

### 検査例

| 対象 | 受理する例 | 拒否する例 |
|---|---|---|
| [入れ子の反復](../../nepl-core/tests/resource_ir/owner_prefix_contract.rs) | 各反復で使用長に対応するバイトを書き込む | 内側または外側で使用長だけを増やす |
| [再確保](../../nepl-core/tests/resource_ir/realloc_range.rs) | 拡張後に初期化済みの末尾から追記する | 末尾との間に空白を残す、または別領域に書き込む |
| [添字の倍率](../../nepl-core/tests/resource_ir/definition_identity.rs) | 3 バイトの文字列から添字 0 と 2 を読む | 2 バイトの文字列から同じ添字で読む |
| [部分範囲の転送](../../nepl-core/tests/resource_ir/mem_ptr_initialization.rs) | 転送元で確認済みの範囲を転送先から読む | 転送先の以前の内容を根拠に転送後の範囲を読む |
| [入力バイト数](../../nepl-core/tests/resource_ir/iov_count.rs) | 読み取り成功時に返されたバイト数だけを加算する | 返されたバイト数を超えて加算する |

[文字列の変換](../../nodesrc/test_text_escape.cts)では、JSON と HTML の出力を照合する。標準ライブラリの [ByteBuilder](../../stdlib/alloc/io/bytebuilder/append.nepl) は、文字や十進表記の全バイトを格納した後に使用長を確定する。
