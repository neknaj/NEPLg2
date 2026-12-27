# リトルエンディアンの固定長整数

## 符号ビットと読み出し位置

先頭に 1 バイト置き、i32 の最小値と最大値を続けて書く。バイト列の並び、4 の倍数にそろわない位置の読み出し、負数・残り 3 バイト・加算であふれる位置の拒否を調べる。

neplg2:test
ret: 1
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "alloc/io/endian/little" as little
#import "alloc/io/bytebuilder" as *
#import "alloc/io/bytebuf" as *
#import "core/result" as *
#import "core/option" as *
#import "core/math" as *

fn main %fn void i32 \void:
    let out unwrap_ok byte_builder_push_u8 byte_builder_empty 255
    let out unwrap_ok little::append out -2147483648
    let out unwrap_ok little::append out 2147483647
    let bytes unwrap_ok byte_builder_finish out
    let minimum unwrap little::read &bytes 1
    let maximum unwrap little::read &bytes 5
    let first unwrap io_bytebuf_byte_at &bytes 0
    let high unwrap io_bytebuf_byte_at &bytes 4
    let low unwrap io_bytebuf_byte_at &bytes 5
    let last unwrap io_bytebuf_byte_at &bytes 8
    let negative is_none little::read &bytes -1
    let short is_none little::read &bytes 6
    let overflow is_none little::read &bytes 2147483647
    io_bytebuf_free bytes
    let values and (eq minimum -2147483648) (eq maximum 2147483647)
    let raw and (and (eq first 255) (eq high 128)) (and (eq low 255) (eq last 127))
    if and (and values raw) (and negative (and short overflow)) 1 0
```

## 31 ビットに制限した保存形式

`memo_trait_artifact_word_codec` は 31 ビットの非負整数だけを受け入れる。最上位ビットが立った値、負数の書き込み、短いデータを区別する。添字 1073741824 は 4 倍すると i32 の範囲を越える。先頭の整数を誤って読むことなく `UnexpectedEnd` を返すことも調べる。

neplg2:test
ret: 2147483647
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "neplg2/core/ty/ty/memo_trait_artifact_word_codec" as *
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "core/result" as *
#import "core/math" as *

fn main %impure fn void i32 \void:
    let summary unwrap_ok selfhost_memo_trait_artifact_word_codec_stage0
    let roundtrip selfhost_memo_trait_artifact_word_codec_read_word_result_is_ok_value summary.roundtrip_word 66051
    let short selfhost_memo_trait_artifact_word_codec_read_error_kind_eq (unwrap_err summary.unexpected_end) SelfhostMemoTraitArtifactWordReadErrorKind::UnexpectedEnd
    let signed selfhost_memo_trait_artifact_word_codec_read_error_kind_eq (unwrap_err summary.high_bit_word) SelfhostMemoTraitArtifactWordReadErrorKind::WordHighBitUnsupported
    let negative selfhost_memo_trait_artifact_word_codec_write_error_kind_eq (unwrap_err summary.negative_write) SelfhostMemoTraitArtifactWordWriteErrorKind::NegativeWordUnsupported
    let bytes %Vec u8 unwrap_ok v::new
    let bytes unwrap_ok selfhost_memo_trait_artifact_word_codec_push_word_result bytes 2147483647
    let upper unwrap_ok selfhost_memo_trait_artifact_word_codec_word_at_index_result &bytes 0
    let overflow unwrap_err selfhost_memo_trait_artifact_word_codec_word_at_index_result &bytes 1073741824
    let offset unwrap_err selfhost_memo_trait_artifact_word_codec_word_at_byte_result &bytes 2147483647
    v::free bytes
    let past selfhost_memo_trait_artifact_word_codec_read_error_kind_eq overflow SelfhostMemoTraitArtifactWordReadErrorKind::UnexpectedEnd
    let same and past (selfhost_memo_trait_artifact_word_codec_read_error_kind_eq overflow offset)
    if and (and roundtrip short) (and signed (and negative same)) upper 0
```
