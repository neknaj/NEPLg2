# 利用者名の変換、検査、保存

空でない文字列を `UserName` に変換し、予約名を除いて保存する。保存先には標準出力を使う。
`and_then` は成功した値だけを次の関数に渡す。検査は pure、書き込みを伴う保存は impure である。

`sora` の保存は成功し、`root` は検査で `Reserved` になる。出力が `sora` だけであれば、予約名の保存は実行されていない。

neplg2:test[stdio]
exit_code: 0
stdout: "sora"
```neplg2
#entry main
#target std
#no_prelude
#import "core/result" as *
#import "core/str" as { eq }
#import "std/io/write" as { WriteError, write_all }

struct UserName:
    text %str

enum NameError:
    Empty
    Reserved
    Write %WriteError

fn parse %fn str Result UserName NameError \text:
    if eq text "" err NameError::Empty ok UserName text

fn validate %fn UserName Result UserName NameError \name:
    if eq name.text "root" err NameError::Reserved ok name

fn save %impure fn UserName Result unit NameError \name:
    write_all 1 name.text |> map_err @NameError::Write

fn register %impure fn str Result unit NameError \text:
    parse text |> and_then @validate |> and_then @save

fn main %impure fn void i32 \void:
    unwrap_ok register "sora"
    match unwrap_err register "root":
        NameError::Reserved: 0
        NameError::Empty: 1
        NameError::Write _: 2
```
