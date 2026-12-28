# fs facade

## 存在しないファイルの読み込み

`fs_read` はファイルを開けない場合に `FsOperation::OpenRead` を記録する。

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: mlstr:
    ##: Checked [ok]
    ##: [0] ok
```neplg2
#entry main
#indent 4
#target std

#import "std/fs" as *
#import "std/test" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let mut checks checks_new;
    match %Result str FsError fs_read "__definitely_missing_file__.txt":
        Result::Ok _:
            set checks checks_push checks Result::Err "unexpected read success"
        Result::Err e:
            set checks checks_push checks check_eq "OpenRead" fs_operation_name fs_error_operation &e;
    let shown checks_print_report checks;
    checks_exit_code shown
```

## fs_bytes_to_string_roundtrip

このケースは、`ByteBuf` を `fs_bytes_to_string` で `str` に戻せることを確認します。
host filesystem の preopen に依存しない形で、`std/fs` の binary helper が `ByteBuf` 前提で保たれていることを確認するのが目的です。

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: mlstr:
    ##: Checked [ok]
    ##: [0] ok
```neplg2
#entry main
#indent 4
#target std

#import "std/fs" as *
#import "std/test" as *
#import "alloc/io" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let mut checks checks_new;
    let bytes %ByteBuf unwrap_ok from_str "fs helper";
    let text %str fs_bytes_to_string bytes;
    set checks checks_push checks check_eq "fs helper" text;
    let shown checks_print_report checks;
    checks_exit_code shown
```

## 文字列の書き込みと既存ファイルの切り詰め

`fs_write` で同じファイルに短い文字列を上書きし、先に書いた文字列の末尾が残らないことを確認する。

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: mlstr:
    ##: Checked [ok]
    ##: [0] ok
```neplg2
#entry main
#indent 4
#target std

#import "std/fs" as *
#import "std/test" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let path %str "tmp/fs_write_text_case.txt"
    let mut checks checks_new;
    match fs_write path "first-longer":
        Result::Err _e:
            set checks checks_push checks Result::Err "first write failed"
        Result::Ok _:
            match fs_write path "second":
                Result::Err _e:
                    set checks checks_push checks Result::Err "second write failed"
                Result::Ok _:
                    match %Result str FsError fs_read path:
                        Result::Err _e:
                            set checks checks_push checks Result::Err "read after write failed"
                        Result::Ok text:
                            set checks checks_push checks check_eq "second" text;
    let shown checks_print_report checks;
    checks_exit_code shown
```

## バイト列の書き込みと読み込み

`ByteBuf` に含まれる NUL とその前後のバイトを、書き込み後の `fs_read` で照合する。

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: mlstr:
    ##: Checked [ok,ok,ok,ok]
    ##: [0] ok
    ##: [1] ok
    ##: [2] ok
    ##: [3] ok
```neplg2
#entry main
#indent 4
#target std

#import "std/fs" as *
#import "std/test" as *
#import "alloc/io" as *
#import "core/option" as *
#import "core/result" as *
#import "core/math" as *

fn main %impure fn void i32 \void:
    let path %str "tmp/fs_write_binary_case.bin"
    let mut checks checks_new;
    match from_str "A\x00B":
        Result::Err _e:
            set checks checks_push checks Result::Err "alloc failed"
        Result::Ok data:
            match fs_write path data:
                Result::Err _e:
                    set checks checks_push checks Result::Err "binary write failed"
                Result::Ok _:
                    match %Result ByteBuf FsError fs_read path:
                        Result::Err _e:
                            set checks checks_push checks Result::Err "binary read failed"
                        Result::Ok read_buf:
                            set checks checks_push checks check_eq 3 len &read_buf;
                            match byte_at &read_buf 0:
                                Option::Some b0:
                                    set checks checks_push checks check_eq 65 b0;
                                Option::None:
                                    set checks checks_push checks Result::Err "missing byte 0";
                            match byte_at &read_buf 1:
                                Option::Some b1:
                                    set checks checks_push checks check_eq 0 b1;
                                Option::None:
                                    set checks checks_push checks Result::Err "missing byte 1";
                            match byte_at &read_buf 2:
                                Option::Some b2:
                                    set checks checks_push checks check_eq 66 b2;
                                Option::None:
                                    set checks checks_push checks Result::Err "missing byte 2";
                            free read_buf;
    let shown checks_print_report checks;
    checks_exit_code shown
```

## fs_file_kind_helpers

このケースは、`fs_exists` / `fs_is_file` / `fs_is_dir` が読み込み副作用なしで file kind を判定できることを確認します。
stdlib discovery が候補 path を read 失敗で分類しないための回帰テストです。

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: mlstr:
    ##: Checked [ok,ok,ok,ok]
    ##: [0] ok
    ##: [1] ok
    ##: [2] ok
    ##: [3] ok
```neplg2
#entry main
#indent 4
#target std

#import "std/fs" as *
#import "std/test" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let mut checks checks_new;
    set checks checks_push checks check fs_exists "tests/fixtures/fs/read_sample.txt";
    set checks checks_push checks check fs_is_file "tests/fixtures/fs/read_sample.txt";
    set checks checks_push checks check fs_is_dir "tests/fixtures/fs/dirlist";
    if:
        fs_exists "tests/fixtures/fs/__missing__.txt"
        then:
            set checks checks_push checks Result::Err "missing path unexpectedly exists"
        else:
            set checks checks_push checks Result::Ok unit;
    let shown checks_print_report checks;
    checks_exit_code shown
```

## fs_normalize_relative_rejects_escape

このケースは、相対 path 正規化が `.` と内部 `..` を畳みつつ、preopen root 外へ出る `..` を拒否することを確認します。
host path 文字列を caller が手作業で扱う経路を増やさないための回帰テストです。

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: mlstr:
    ##: Checked [ok,ok,ok]
    ##: [0] ok
    ##: [1] ok
    ##: [2] ok
```neplg2
#entry main
#indent 4
#target std

#import "std/fs" as *
#import "std/test" as *
#import "core/result" as *
#import "core/math" as *

fn main %impure fn void i32 \void:
    let mut checks checks_new;
    match fs_normalize_relative "tests/fixtures/fs/dirlist/../read_sample.txt":
        Result::Ok path:
            set checks checks_push checks check_eq "tests/fixtures/fs/read_sample.txt" path
        Result::Err _e:
            set checks checks_push checks Result::Err "normalizing internal parent failed";
    match fs_normalize_relative "a/./b//c":
        Result::Ok path:
            set checks checks_push checks check_eq "a/b/c" path
        Result::Err _e:
            set checks checks_push checks Result::Err "normalizing dot and empty components failed";
    match fs_normalize_relative "../outside":
        Result::Ok path:
            set checks checks_push checks check_eq "__expected_parent_escape_error__" path
        Result::Err e:
            set checks checks_push checks check_eq "NotCapable" fs_error_kind_name fs_error_kind &e;
    let shown checks_print_report checks;
    checks_exit_code shown
```

## fs_read_dir_returns_sorted_entries

このケースは、`fs_read_dir` が directory entry 名だけを安定した byte 順で返すことを確認します。
host filesystem の列挙順が違っても self-host compiler の discovery 結果がぶれないようにするための回帰テストです。

neplg2:test[skip, stdio, normalize_newlines]
exit_code: 0
stdout: mlstr:
    ##: Checked [ok,ok,ok,ok]
    ##: [0] ok
    ##: [1] ok
    ##: [2] ok
    ##: [3] ok
```neplg2
#entry main
#indent 4
#target std

#import "std/fs" as *
#import "std/test" as *
#import "core/result" as *
#import "core/option" as *
#import "alloc/collections/vec" as v
#import "alloc/string" as *
#import "core/math" as *

fn main %impure fn void i32 \void:
    let mut checks checks_new;
    match fs_read_dir "tests/fixtures/fs/dirlist":
        Result::Err e:
            set checks checks_push checks Result::Err concat "fs_read_dir failed kind=" fs_error_kind_name fs_error_kind &e
        Result::Ok entries:
            set checks checks_push checks check_eq 3 v::len &entries;
            match v::get &entries 0:
                Option::Some entry0:
                    set checks checks_push checks check_eq "alpha.nepl" entry0
                Option::None:
                    set checks checks_push checks Result::Err "missing directory entry 0";
            match v::get &entries 1:
                Option::Some entry1:
                    set checks checks_push checks check_eq "beta.n.md" entry1
                Option::None:
                    set checks checks_push checks Result::Err "missing directory entry 1";
            match v::get &entries 2:
                Option::Some entry2:
                    set checks checks_push checks check_eq "zeta.txt" entry2
                Option::None:
                    set checks checks_push checks Result::Err "missing directory entry 2";
            v::free entries;
    let shown checks_print_report checks;
    checks_exit_code shown
```

## fs_sort_strings_uses_vec_boundary

このケースは、directory entry sort が `Vec` の公開 API 経由で `str` view を並べ替えることを確認します。
host filesystem に依存せず、`fs_read_dir` の sort 境界だけを直接検証するための回帰テストです。

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: mlstr:
    ##: Checked [ok,ok,ok]
    ##: [0] ok
    ##: [1] ok
    ##: [2] ok
```neplg2
#entry main
#indent 4
#target std

#import "std/fs/path" as *
#import "std/test" as *
#import "core/result" as *
#import "core/option" as *
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }

fn fs_test_push_entry %impure fn Vec str impure fn str Vec str \entries\name:
    match v::push entries name:
        Result::Ok next_entries:
            next_entries
        Result::Err e:
            let recovered %Vec str v::into_owner e
            v::free recovered
            v::empty

fn main %impure fn void i32 \void:
    let entries %Vec str:
        v::empty
        |> fs_test_push_entry "zeta.txt"
        |> fs_test_push_entry "alpha.nepl"
        |> fs_test_push_entry "beta.n.md"
    let mut checks checks_new;
    match fs_sort_strings &entries:
        Result::Err _e:
            set checks checks_push checks Result::Err "fs_sort_strings failed"
        Result::Ok _:
            match v::get &entries 0:
                Option::Some entry0:
                    set checks checks_push checks check_eq "alpha.nepl" entry0
                Option::None:
                    set checks checks_push checks Result::Err "missing sorted entry 0";
            match v::get &entries 1:
                Option::Some entry1:
                    set checks checks_push checks check_eq "beta.n.md" entry1
                Option::None:
                    set checks checks_push checks Result::Err "missing sorted entry 1";
            match v::get &entries 2:
                Option::Some entry2:
                    set checks checks_push checks check_eq "zeta.txt" entry2
                Option::None:
                    set checks checks_push checks Result::Err "missing sorted entry 2";
    v::free entries;
    let shown checks_print_report checks;
    checks_exit_code shown
```
