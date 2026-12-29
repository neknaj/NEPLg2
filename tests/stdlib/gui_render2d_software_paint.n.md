# RGBA8888 の矩形描画と画素列の移動

## 端の加算がオーバーフローする座標と半透明の重ね塗り

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/gui/render2d/software_surface" as *
#import "alloc/io/bytebuf" as { ByteBuf, byte_at_or, len, free, empty }
#import "core/cast" as *
#import "core/gui/color" as *
#import "core/gui/geometry" as { GuiRect }
#import "core/gui/error" as { GuiError }
#import "core/math" as *
#import "core/result" as *
#import "core/test" as *

fn rgba %fn i32 fn i32 fn i32 fn i32 Rgba8888 \red\green\blue\alpha:
    rgba8888_new cast red cast green cast blue cast alpha

fn pixel %fn &ByteBuf fn i32 fn i32 fn i32 fn i32 fn i32 unit \bytes\offset\red\green\blue\alpha:
    assert_eq red byte_at_or bytes offset -1
    assert_eq green byte_at_or bytes add offset 1 -1
    assert_eq blue byte_at_or bytes add offset 2 -1
    assert_eq alpha byte_at_or bytes add offset 3 -1

fn main %impure fn void i32 \void:
    let first unwrap_ok gui_rgba8888_software_surface_create 3 2
    let base unwrap_ok fill first GuiRect -1 -1 3 3 rgba 100 40 10 128
    let next unwrap_ok fill base GuiRect 1 1 2147483647 2147483647 rgba 20 120 210 128
    let last unwrap_ok fill next GuiRect 2147483647 0 2 1 rgba 1 2 3 255
    let clipped unwrap_ok fill last GuiRect -2147483648 0 2147483647 1 rgba 9 9 9 255
    let bytes finish clipped
    assert_eq 24 len &bytes
    pixel &bytes 0 100 40 10 128
    pixel &bytes 8 0 0 0 0
    pixel &bytes 12 100 40 10 128
    pixel &bytes 16 46 93 143 191
    pixel &bytes 20 20 120 210 128
    free bytes
    0
```

## 負の原点でのマスクの行幅と不透明度

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/gui/render2d/software_surface" as *
#import "alloc/io/bytebuf" as { ByteBuf, byte_at_or, len, free, empty }
#import "core/cast" as *
#import "core/gui/color" as *
#import "core/gui/geometry" as { GuiRect }
#import "core/gui/error" as { GuiError }
#import "core/math" as *
#import "core/result" as *
#import "core/test" as *

fn rgba %fn i32 fn i32 fn i32 fn i32 Rgba8888 \red\green\blue\alpha:
    rgba8888_new cast red cast green cast blue cast alpha

fn pixel %fn &ByteBuf fn i32 fn i32 fn i32 fn i32 fn i32 unit \bytes\offset\red\green\blue\alpha:
    assert_eq red byte_at_or bytes offset -1
    assert_eq green byte_at_or bytes add offset 1 -1
    assert_eq blue byte_at_or bytes add offset 2 -1
    assert_eq alpha byte_at_or bytes add offset 3 -1

fn main %impure fn void i32 \void:
    let blank unwrap_ok gui_rgba8888_software_surface_create 4 2
    let upper unwrap_ok fill blank GuiRect 0 0 4 1 rgba 255 255 255 255
    let half unwrap_ok fill upper GuiRect 1 1 1 1 rgba 255 255 255 128
    let opaque unwrap_ok fill half GuiRect 2 1 1 1 rgba 255 255 255 255
    let mask finish opaque
    let base unwrap_ok gui_rgba8888_software_surface_create 3 2
    let back unwrap_ok fill base GuiRect 0 0 3 2 rgba 100 40 10 128
    let image unwrap_ok blend back GuiRect -1 -1 4 2 rgba 20 120 210 128 &mask
    let bytes finish image
    pixel &bytes 0 67 72 90 159
    pixel &bytes 4 46 93 143 191
    pixel &bytes 8 100 40 10 128
    pixel &bytes 12 100 40 10 128
    assert_eq 128 byte_at_or &mask 23 -1
    free mask
    free bytes
    0
```

## 寸法不一致、空の矩形、マスクの再使用

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/gui/render2d/software_surface" as *
#import "alloc/io/bytebuf" as { ByteBuf, byte_at_or, len, free, empty }
#import "core/cast" as *
#import "core/gui/color" as *
#import "core/gui/geometry" as { GuiRect }
#import "core/gui/error" as { GuiError }
#import "core/math" as *
#import "core/result" as *
#import "core/test" as *

fn rgba %fn i32 fn i32 fn i32 fn i32 Rgba8888 \red\green\blue\alpha:
    rgba8888_new cast red cast green cast blue cast alpha

fn invalid %fn Result GuiRgba8888SoftwareSurfaceOwner GuiError bool \outcome:
    match outcome:
        Result::Ok owner:
            let _ gui_rgba8888_software_surface_free owner
            false
        Result::Err error:
            match error:
                GuiError::InvalidGeometry: true
                _: false

fn main %impure fn void i32 \void:
    let ink rgba 20 120 210 255
    let mask %ByteBuf empty
    let first unwrap_ok gui_rgba8888_software_surface_create 1 1
    assert invalid blend first GuiRect 0 0 1 1 ink &mask
    let second unwrap_ok gui_rgba8888_software_surface_create 1 1
    assert invalid blend second GuiRect 0 0 2147483647 2 ink &mask
    let third unwrap_ok gui_rgba8888_software_surface_create 1 1
    assert invalid fill third GuiRect 0 0 -1 1 ink
    let fourth unwrap_ok gui_rgba8888_software_surface_create 1 1
    let no_change unwrap_ok blend fourth GuiRect 0 0 0 1 ink &mask
    let bytes finish no_change
    assert_eq 0 byte_at_or &bytes 3 -1
    assert_eq 0 len &mask
    free bytes
    free mask
    0
```

## 不透明な全面と行ごとに余白が生じる矩形

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/gui/render2d/software_surface" as *
#import "alloc/io/bytebuf" as { ByteBuf, byte_at_or, len, free, empty }
#import "core/cast" as *
#import "core/gui/color" as *
#import "core/gui/geometry" as { GuiRect }
#import "core/gui/error" as { GuiError }
#import "core/math" as *
#import "core/result" as *
#import "core/test" as *

fn rgba %fn i32 fn i32 fn i32 fn i32 Rgba8888 \red\green\blue\alpha:
    rgba8888_new cast red cast green cast blue cast alpha

fn pixel %fn &ByteBuf fn i32 fn i32 fn i32 fn i32 fn i32 unit \bytes\offset\red\green\blue\alpha:
    assert_eq red byte_at_or bytes offset -1
    assert_eq green byte_at_or bytes add offset 1 -1
    assert_eq blue byte_at_or bytes add offset 2 -1
    assert_eq alpha byte_at_or bytes add offset 3 -1

fn main %impure fn void i32 \void:
    let first unwrap_ok gui_rgba8888_software_surface_create 5 3
    let back unwrap_ok fill first GuiRect 0 0 5 3 rgba 10 20 30 255
    let front unwrap_ok fill back GuiRect 1 1 3 2 rgba 240 15 75 255
    let bytes finish front
    assert_eq 60 len &bytes
    pixel &bytes 0 10 20 30 255
    pixel &bytes 16 10 20 30 255
    pixel &bytes 20 10 20 30 255
    pixel &bytes 24 240 15 75 255
    pixel &bytes 32 240 15 75 255
    pixel &bytes 36 10 20 30 255
    pixel &bytes 40 10 20 30 255
    pixel &bytes 44 240 15 75 255
    pixel &bytes 52 240 15 75 255
    pixel &bytes 56 10 20 30 255
    free bytes
    0
```

## 途中の行からの連続書き込みと末尾の 1 画素

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/gui/render2d/software_surface" as *
#import "alloc/io/bytebuf" as { ByteBuf, byte_at_or, len, free }
#import "core/cast" as *
#import "core/gui/color" as *
#import "core/gui/geometry" as { GuiRect }
#import "core/math" as *
#import "core/result" as *
#import "core/test" as *

fn rgba %fn i32 fn i32 fn i32 fn i32 Rgba8888 \red\green\blue\alpha:
    rgba8888_new cast red cast green cast blue cast alpha

fn pixel %fn &ByteBuf fn i32 fn i32 fn i32 fn i32 fn i32 unit \bytes\offset\red\green\blue\alpha:
    assert_eq red byte_at_or bytes offset -1
    assert_eq green byte_at_or bytes add offset 1 -1
    assert_eq blue byte_at_or bytes add offset 2 -1
    assert_eq alpha byte_at_or bytes add offset 3 -1

fn main %impure fn void i32 \void:
    let first unwrap_ok gui_rgba8888_software_surface_create 3 3
    let band unwrap_ok fill first GuiRect -1 1 5 4 rgba 128 254 193 255
    let last unwrap_ok fill band GuiRect 2 2 2 2 rgba 255 0 127 255
    let edge unwrap_ok gui_rgba8888_software_surface_read_pixel &last 2 2
    assert_eq 127 %i32 cast b &edge
    let bytes finish last
    assert_eq 36 len &bytes
    pixel &bytes 0 0 0 0 0
    pixel &bytes 4 0 0 0 0
    pixel &bytes 8 0 0 0 0
    pixel &bytes 12 128 254 193 255
    pixel &bytes 16 128 254 193 255
    pixel &bytes 20 128 254 193 255
    pixel &bytes 24 128 254 193 255
    pixel &bytes 28 128 254 193 255
    pixel &bytes 32 255 0 127 255
    free bytes
    0
```

## 実効 alpha が 0 のときの透明画素と切り取り範囲

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/gui/render2d/software_surface" as *
#import "alloc/io/bytebuf" as { ByteBuf, byte_at_or, len, free }
#import "core/cast" as *
#import "core/gui/color" as *
#import "core/gui/geometry" as { GuiRect }
#import "core/math" as *
#import "core/result" as *
#import "core/test" as *

fn rgba %fn i32 fn i32 fn i32 fn i32 Rgba8888 \red\green\blue\alpha:
    rgba8888_new cast red cast green cast blue cast alpha

fn pixel %fn &ByteBuf fn i32 fn i32 fn i32 fn i32 fn i32 unit \bytes\offset\red\green\blue\alpha:
    assert_eq red byte_at_or bytes offset -1
    assert_eq green byte_at_or bytes add offset 1 -1
    assert_eq blue byte_at_or bytes add offset 2 -1
    assert_eq alpha byte_at_or bytes add offset 3 -1

fn write %fn GuiRgba8888SoftwareSurfaceOwner fn i32 fn Rgba8888 GuiRgba8888SoftwareSurfaceOwner \surface\column\color:
    match gui_rgba8888_software_surface_write_pixel surface column 0 color:
        Result::Ok updated: updated
        Result::Err error:
            unwrap_ok gui_rgba8888_software_surface_write_error_free error
            test_fail "画素の書き込みに失敗した"

fn main %impure fn void i32 \void:
    let hidden rgba 247 131 17 0
    let first unwrap_ok gui_rgba8888_software_surface_create 5 1
    let a0 write first 0 hidden
    let a1 write a0 1 hidden
    let a2 write a1 2 hidden
    let a3 write a2 3 rgba 12 23 34 1
    let a4 write a3 4 hidden
    let base unwrap_ok fill a4 GuiRect 0 0 1 1 rgba 99 88 77 0

    let clear unwrap_ok gui_rgba8888_software_surface_create 3 1
    let masks unwrap_ok fill clear GuiRect 1 0 2 1 rgba 255 255 255 1
    let mask finish masks
    let result unwrap_ok blend base GuiRect 1 0 3 1 rgba 9 8 7 128 &mask
    let bytes finish result
    pixel &bytes 0 0 0 0 0
    pixel &bytes 4 0 0 0 0
    pixel &bytes 8 0 0 0 0
    pixel &bytes 12 12 23 34 1
    pixel &bytes 16 247 131 17 0
    free bytes
    free mask
    0

```
