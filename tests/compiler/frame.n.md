# 共通 IR のスタック領域

`compiler/backend/common/frame` は、1 命令がオペランドを全て読んだ後で結果を書き込む生成器に使用できる。条件選択では両方の値が既に計算されている。参照距離を調べる際は、実行時に選択される側にかかわらず条件と両方の候補を調べる。

## 参照距離と整列

第 3 命令で比較し、第 4 命令で先頭の値を使う場合、最も古い参照先までの距離は 3 である。4 バイト整列では 3 スロット、8 バイトまたは 16 バイト整列では 4 スロットを使う。同じ関数に別の整列を指定しても最大距離とソース位置は変わらない。割り当て表を持たずに添字を循環させるため、領域の大きさだけを計算してもヒープにその大きさのバッファは確保しない。

neplg2:test
ret: 1
```neplg2
#entry main
#target core
#no_prelude
#import "compiler/ir/model" as *
#import "compiler/ir/verify" as ir
#import "compiler/ir/verify" as { IrFunction }
#import "compiler/backend/common/frame" as *
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "core/math/i32" as *
#import "core/math/bool" as *
#import "core/result" as *
#import "core/option" as *

fn invalid %fn &IrFunction fn i32 bool \function\alignment:
    match plan function alignment:
        Result::Ok _: false
        Result::Err error:
            match error:
                FrameError::InvalidAlignment n: eq n alignment
                _: false

fn main %impure fn void i32 \void:
    let code %Vec IrInstruction unwrap_ok v::new
    let at IrSpan 1 0 3
    let code unwrap_ok v::push code (IrInstruction (IrOp::Input 0) at)
    let code unwrap_ok v::push code (IrInstruction (IrOp::Const 1) at)
    let pair IrBinary IrBinaryOp::Eq (IrValueId 0) (IrValueId 1)
    let code unwrap_ok v::push code (IrInstruction (IrOp::Binary pair) at)
    let choice IrChoice (IrValueId 2) (IrValueId 1) (IrValueId 0)
    let code unwrap_ok v::push code (IrInstruction (IrOp::Select choice) (IrSpan 2 3 6))
    let code unwrap_ok v::push code (IrInstruction (IrOp::Return (IrValueId 3)) at)
    let function unwrap_ok ir::verify code
    let a unwrap_ok plan &function 4
    let b unwrap_ok plan &function 8
    let c unwrap_ok plan &function 16
    let d unwrap_ok plan &function 1073741824
    let bad and (invalid &function -4) (and (invalid &function 2) (invalid &function 12))
    ir::free function
    let sizes and (eq a.bytes 12) (and (eq b.bytes 16) (and (eq c.bytes 16) (eq d.bytes 1073741824)))
    let uses and (eq a.distance 3) (and (eq b.span.file_id 2) (eq c.span.start 3))
    let reuse and (eq (unwrap slot &a 3) 0) (eq (unwrap offset &c 3) 12)
    if and (and sizes uses) (and bad reuse) 1 0
```

## スロットを割り当てない関数

引数の直接返却では、戻り値を参照する距離が 1 でもスタックを使わない。負の添字と、バイト位置が i32 の範囲を超える不正な配置も拒否する。

neplg2:test
ret: 1
```neplg2
#entry main
#target core
#no_prelude
#import "compiler/ir/model" as *
#import "compiler/ir/verify" as ir
#import "compiler/backend/common/frame" as *
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "core/math/i32" as *
#import "core/math/bool" as *
#import "core/result" as *
#import "core/option" as *

fn main %impure fn void i32 \void:
    let span IrSpan 0 0 1
    let code %Vec IrInstruction unwrap_ok v::new
    let code unwrap_ok v::push code (IrInstruction (IrOp::Input 0) span)
    let code unwrap_ok v::push code (IrInstruction (IrOp::Return (IrValueId 0)) span)
    let function unwrap_ok ir::verify code
    let layout unwrap_ok plan &function 16
    ir::free function
    let direct and (eq layout.distance 1) (and (eq layout.bytes 0) (is_none (slot &layout 0)))
    let large Frame 1 span 536870913 0
    let rejected and (is_none (offset &large 536870912)) (is_none (slot &large -1))
    if and direct rejected 1 0
```
