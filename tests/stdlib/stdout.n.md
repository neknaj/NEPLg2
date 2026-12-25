# 標準出力

同じ出力先に文字列、整数、バイトを順に書き込み、改行の位置を含めて結果を比較する。

## stdout_concat_is_stable

neplg2:test[normalize_newlines]
stdout: "a:12:b"
```neplg2
#entry main
#indent 4
#target std
#import "std/stdio" as *

fn main %impure fn void unit \void:
    print "a:";
    print 12;
    print ":b";
    unit
```

## println_appends_newline

neplg2:test[normalize_newlines]
stdout: "ab\nc"
```neplg2
#entry main
#indent 4
#target std
#import "std/stdio" as *

fn main %impure fn void unit \void:
    print "a";
    println "b";
    print "c";
    unit
```

## println_integer_appends_newline

neplg2:test[normalize_newlines]
stdout: "12\n3"
```neplg2
#entry main
#indent 4
#target std
#import "std/stdio" as *

fn main %impure fn void unit \void:
    print 1;
    2 |> println;
    print 3;
    unit
```

## print_byte_writes_single_byte

neplg2:test[normalize_newlines]
stdout: "A\nB"
```neplg2
#entry main
#indent 4
#target std
#import "std/stdio" as *

fn main %impure fn void unit \void:
    print_byte 65;
    print "\n";
    print_byte 66
```

## stdout_japanese_utf8

neplg2:test[normalize_newlines]
stdout: "こんにちは世界!\n"
```neplg2
#entry main
#indent 4
#target std

#import "std/stdio" as *

fn main %impure fn void unit \void:
    println "こんにちは世界!";
```

## stdout_ansi_escape

neplg2:test[normalize_newlines]
stdout: "\u001b[31mred\u001b[0m\n"
```neplg2
#entry main
#indent 4
#target std

#import "std/stdio" as *

fn main %impure fn void unit \void:
    println "\x1b[31mred\x1b[0m";
```

## stdout_ansi_helpers

neplg2:test[normalize_newlines]
stdout: "\u001b[31mred\u001b[0m \u001b[1m\u001b[32mgreen\u001b[0m\n"
```neplg2
#entry main
#indent 4
#target std

#import "std/stdio" as *

fn main %impure fn void unit \void:
    print_color AnsiColor::Red "red";
    print " ";
    let style %AnsiTextStyle ansi_bold_color_style AnsiColor::Green;
    println_style style "green";
```
