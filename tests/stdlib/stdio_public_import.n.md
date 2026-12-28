# 標準入出力の公開モジュール

## std/stdio から入力、文字列と整数の出力、ANSI とデバッグ出力を呼び出す

最初の行を赤字で出力してから、1 バイトの文字と整数を同じ行に出力する。
デバッグ出力には空文字列を指定し、プロファイルによらず同じバイト列を期待する。

neplg2:test[stdio, normalize_newlines]
stdin: "雪\n次の行"
stdout: "\u001b[31m雪\u001b[0m\nA-17\n"
```neplg2
#entry main
#target std
#import "std/stdio" as *

fn main %impure fn void unit \void:
    debug ""
    print_color AnsiColor::Red read_line
    println ""
    print_byte 65
    println -17
```
