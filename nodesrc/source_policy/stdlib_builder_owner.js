#!/usr/bin/env node

const assert = require('node:assert/strict');
const {
    fnSignaturePattern,
    stripNeplComments,
} = require('./nepl_source_view');

// 同名の別のオーバーロードの本体が条件を満たしても検査を通さない。
function publicOperation(code, name, params, result) {
    const signature = new RegExp('^' + fnSignaturePattern(name, params, result, { public: true }) + '\\s+\\\\');
    const definitions = code.split(/\r?\n(?=\S)/).filter(block => signature.test(block));
    assert.equal(definitions.length, 1, 'expected one public pure definition of ' + name + ' for ' + params.join(' '));
    return definitions[0];
}

function assertByteBuilderOwnerBoundary(code) {
    const builderResult = 'Result ByteBuilder ByteBuilderError';
    const borrowed = ['&ByteBuilder'];
    assert.match(publicOperation(code, 'len', borrowed, 'i32'), /\*get_ref\s+builder\s+"len"/);
    assert.match(
        code,
        /\bfn\s+valid_region_bounds\b[^\n]*\n\s*and\s+and\s+ge\s+length\s+0\s+le\s+length\s+capacity\s+and\s+gt\s+capacity\s+0\s+le\s+capacity\s+region_size\s+region\b/,
        '領域の先頭から長さ、容量、確保したバイト数の順に範囲を確認する',
    );
    assert.match(
        publicOperation(code, 'has_valid_storage', borrowed, 'bool'),
        /get_ref\s+builder\s+"storage"\s+match\s+storage_ref:\s+ByteBuilderStorage::Empty:\s+and\s+eq\s+length\s+0\s+eq\s+capacity\s+0\s+ByteBuilderStorage::Owned\s+region:\s+valid_region_bounds\s+length\s+capacity\s+region\b/,
        '未確保の領域は長さと容量がともに 0 の場合に限り受理する',
    );
    assert.match(
        publicOperation(code, 'data_ptr', borrowed, 'MemPtr u8'),
        /match\s+ptr\s+builder:\s+Option::None:\s+mem_ptr_wrap\s+0\s+Option::Some\s+data:\s+data\b/,
        'data_ptr は ptr と同じ範囲を検査し、失敗時はアドレス 0 を返す',
    );
    assert.match(
        publicOperation(code, 'ptr', borrowed, 'Option MemPtr u8'),
        /get_ref\s+builder\s+"storage"\s+match\s+storage_ref:\s+ByteBuilderStorage::Empty:\s+none\s+ByteBuilderStorage::Owned\s+region:\s+if\s+valid_region_bounds\s+len\s+builder\s+cap\s+builder\s+region:\s+then:\s+some\s+region_ptr\s+region\s+else:\s+none\b/,
        'ptr は検査した領域のポインタだけを返す',
    );
    for (const error of ['ByteBuilderError', 'ByteBuilderByteBufError']) {
        assert.match(publicOperation(code, 'error_kind', ['&' + error], 'StdErrorKind'), /\*get_ref\s+e\s+"error"/);
    }

    assert.match(
        code,
        /enum\s+ByteBuilderStorage:\s+Empty\s+Owned\s+%RegionToken\s+u8/,
        'ByteBuilder storage state must distinguish empty storage from owned RegionToken payload structurally',
    );

    assert.match(
        code,
        /struct\s+ByteBuilder:\s+storage\s+%ByteBuilderStorage\s+len\s+%i32\s+cap\s+%i32/,
        'ByteBuilder must keep byte storage ownership in ByteBuilderStorage instead of a loose RegionToken field',
    );

    assert.match(
        code,
        /\bfn\s+byte_builder_from_owned_region\s+%fn\s+RegionToken\s+u8\s+fn\s+i32\s+fn\s+i32\s+ByteBuilder/,
        'ByteBuilder owned region construction must be centralized',
    );

    assert.doesNotMatch(
        code,
        /\b(?:pub\s+)?fn\s+byte_builder_empty_region\b/,
        'ByteBuilder must not encode empty storage with a zero-size RegionToken sentinel helper',
    );

    assert.doesNotMatch(
        code,
        /\bregion_new\b[\s\S]{0,80}\b0\b/,
        'ByteBuilder empty storage must not forge a zero-size RegionToken sentinel',
    );

    assert.match(
        code,
        /\bpub\s+fn\s+byte_builder_empty\s+%fn\s+void\s+ByteBuilder/,
        'ByteBuilder typed empty constructor must remain public',
    );

    assert.match(
        code,
        /\bpub\s+fn\s+byte_builder_empty\s+%fn\s+void\s+ByteBuilder\s+\\void:\s+ByteBuilder\s+ByteBuilderStorage::Empty\s+0\s+0\b/,
        'ByteBuilder typed empty constructor must use the structural empty storage state',
    );

    assert.match(
        code,
        /\bfn\s+byte_builder_from_owned_region\s+%fn\s+RegionToken\s+u8\s+fn\s+i32\s+fn\s+i32\s+ByteBuilder[\s\S]*?\bByteBuilder\s+ByteBuilderStorage::Owned\s+region\s+len0\s+cap0\b/,
        'ByteBuilder owned region constructor must wrap the RegionToken in ByteBuilderStorage::Owned',
    );

    assert.doesNotMatch(
        code,
        /\bByteBuilder\s+region_new\s+mem_ptr_wrap\b/,
        'ByteBuilder must not inline null raw pointer ownership in constructor call sites',
    );

    assert.doesNotMatch(
        code,
        /\bByteBuilder\s+byte_builder_empty_region\b/,
        'ByteBuilder constructor call sites must not use an empty RegionToken sentinel',
    );

    assert.doesNotMatch(
        code,
        /\b(?:Result<ByteBuilder,[^>]+>::Ok|Result::Ok)\s+ByteBuilder\b/,
        'ByteBuilder Result return paths must use the centralized owned region constructor',
    );

    assert.doesNotMatch(
        code,
        /\b(?:mem_copy|store|store_u8)\b[^;\n]*\bget\s+(?:builder|reserved)\s+"region"/,
        'ByteBuilder raw writes must project a non-owning pointer view from a RegionToken reference',
    );

    assert.doesNotMatch(
        code,
        /\b(realloc_ptr|dealloc_ptr)<u8>[^;\n]*\bmem_ptr_addr\s+get\s+(?:builder|reserved)\s+"region"/,
        'ByteBuilder must not recover ownership from a raw address extracted out of RegionToken',
    );

    assert.match(
        code,
        /\bfn\s+byte_builder_realloc_region_or_keep\s+%fn\s+RegionToken\s+u8\s+fn\s+i32\s+Result\s+RegionToken\s+u8\s+RegionReallocError\s+u8[\s\S]*\brealloc_region_bytes_keep\s+region\s+new_cap\b/,
        'ByteBuilder grow must delegate RegionToken realloc to core/mem and keep the returned owner on failure',
    );

    assert.doesNotMatch(
        code,
        /\bfn\s+byte_builder_realloc_region_or_keep\b[\s\S]*\bdealloc_ptr<u8>\s+old_ptr\s+old_size/,
        'ByteBuilder grow failure cleanup must not split RegionToken into raw ptr/size owner cleanup',
    );

    assert.doesNotMatch(
        code,
        /\bfn\s+byte_builder_realloc_region_or_keep\b[\s\S]*\bget\s+region\s+"(?:size|ptr)"/,
        'ByteBuilder grow must not reimplement RegionToken realloc by reading RegionToken internals',
    );

    assert.doesNotMatch(
        code,
        /\bfn\s+byte_builder_realloc_region_or_keep\b[\s\S]*\brealloc_ptr<u8>\b/,
        'ByteBuilder grow must not call raw MemPtr realloc directly; core/mem owns RegionToken realloc',
    );

    assert.match(
        publicOperation(code, 'free', ['ByteBuilder'], 'unit'),
        /\bmatch\s+get\s+builder\s+"storage":\s+ByteBuilderStorage::Empty:\s+unit\s+ByteBuilderStorage::Owned\s+region:\s+byte_builder_dealloc_owned_region\s+region\b/,
        'free must consume only the owned region',
    );
    assert.match(
        publicOperation(code, 'free', ['ByteBuilderError'], 'unit'),
        /\bfree\s+byte_builder_error_builder\s+e\b/,
        'an error from a single owner must release its builder',
    );
    assert.match(
        publicOperation(code, 'free', ['ByteBuilderByteBufError'], 'unit'),
        /\blet\s+builder\s+%ByteBuilder\s+get\s+e\s+"builder"\s+let\s+bytes\s+%ByteBuf\s+get\s+e\s+"bytes"\s+free\s+builder\s+free\s+bytes\b/,
        'an error from an owned byte append must release both returned owners',
    );

    assert.match(
        code,
        /\bfn\s+byte_builder_reserve_empty_storage\s+%fn\s+i32\s+fn\s+i32\s+fn\s+i32\s+Result\s+ByteBuilder\s+ByteBuilderError[\s\S]*?\bmatch\s+%Result\s+RegionToken\s+u8\s+str\s+alloc_region_bytes\s+next_cap:/,
        'ByteBuilder empty-storage reserve helper must be the only branch that allocates fresh byte storage',
    );

    assert.match(
        code,
        /\bfn\s+byte_builder_reserve_owned_storage\s+%fn\s+RegionToken\s+u8\s+fn\s+i32\s+fn\s+i32\s+fn\s+i32\s+Result\s+ByteBuilder\s+ByteBuilderError[\s\S]*?\bbyte_builder_realloc_region_or_keep\s+region\s+next_cap\b/,
        'ByteBuilder owned-storage reserve helper must grow only through the RegionToken realloc boundary',
    );

    const reserve = publicOperation(code, 'reserve', ['ByteBuilder', 'i32'], builderResult);
    assert.match(
        reserve,
        /\bor\s+lt\s+additional\s+0\s+not\s+has_valid_storage\s+&builder\s+then:\s+Result::Err\s+ByteBuilderError\s+builder\s+StdErrorKind::InvalidOperation\b/,
        '予約量が 0 でも元の領域を検査し、不正な場合は元のビルダーを返す',
    );
    assert.match(
        reserve,
        /\bif\s+gt\s+additional\s+sub\s+max_alloc_payload_bytes\s+len0:\s+then:\s+Result::Err\s+ByteBuilderError\s+builder\s+StdErrorKind::CapacityExceeded\s+else:\s+let\s+needed\s+%i32\s+add\s+len0\s+additional\b/,
        '追加量の上限を確認した分岐だけで加算する',
    );
    assert.match(
        publicOperation(code, 'byte_builder_next_capacity', ['i32', 'i32'], 'Result i32 StdErrorKind'),
        /\blet\s+half\s+div_s\s+max_alloc_payload_bytes\s+2\b[\s\S]*?\bwhile\s+and\s+lt\s+next\s+needed\s+le\s+next\s+half:\s+do:\s+set\s+next\s+mul\s+next\s+2\b/,
        '容量が確保上限の半分以下の場合に限り倍増する',
    );
    assert.match(
        reserve,
        /\bmatch\s+get\s+builder\s+"storage":[\s\S]*?\bByteBuilderStorage::Empty:[\s\S]*?\bbyte_builder_reserve_empty_storage\s+len0\s+cap0\s+next_cap[\s\S]*?\bByteBuilderStorage::Owned\s+region:[\s\S]*?\bbyte_builder_reserve_owned_storage\s+region\s+len0\s+cap0\s+next_cap\b/,
        'ByteBuilder reserve must dispatch Empty and Owned storage through the narrow owner-preserving helpers',
    );

    assert.match(
        code,
        /\bget_ref\s+&reserved\s+"storage"[\s\S]*?\bmatch\s+storage_ref:[\s\S]*?\bByteBuilderStorage::Empty:[\s\S]*?\bByteBuilderStorage::Owned\s+region:[\s\S]*?\bregion_ptr\s+region\b/,
        'ByteBuilder append paths must match storage state and borrow a non-owning pointer view only from Owned payload',
    );

    assert.match(
        code,
        /\bfn\s+byte_builder_with_len\s+%fn\s+ByteBuilder\s+fn\s+i32\s+ByteBuilder/,
        'ByteBuilder must centralize len updates that preserve the storage owner field',
    );

    assert.match(
        code,
        /\bfn\s+byte_builder_with_len\s+%fn\s+ByteBuilder\s+fn\s+i32\s+ByteBuilder[\s\S]*?\bByteBuilder\s+get\s+builder\s+"storage"\s+new_len\s+cap0\b/,
        'ByteBuilder len update helper must preserve the ByteBuilderStorage owner field',
    );

    for (const [name, input] of [
        ['push', 'i32'],
        ['push', 'char'],
        ['push_ascii', 'char'],
        ['push_decimal', 'i32'],
    ]) {
        publicOperation(code, name, ['ByteBuilder', input], builderResult);
    }
    publicOperation(code, 'push', ['ByteBuilder', 'ByteBuf'], 'Result ByteBuilder ByteBuilderByteBufError');
    assert.match(
        publicOperation(code, 'finish', ['ByteBuilder'], 'Result ByteBuf ByteBuilderError'),
        /\bif\s+not\s+has_valid_storage\s+&builder:\s+then:\s+Result::Err\s+ByteBuilderError\s+builder\s+StdErrorKind::InvalidOperation\s+else:\s+let\s+len0\s+%i32\s+len\s+&builder\b[\s\S]*?\bResult::Ok\s+io_bytebuf_finish_region\s+region\s+len0\b/,
        'finish must transfer initialized storage to ByteBuf',
    );

    assert.doesNotMatch(
        code,
        /\bpub\s+fn\s+byte_builder_push_bytes_ref\b/,
        'ByteBuilder must not expose raw MemPtr plus length append as public API',
    );

    assert.match(
        code,
        /\bfn\s+byte_builder_push_bytes_ref\s+%fn\s+ByteBuilder\s+fn\s+&MemPtr\s+u8\s+fn\s+i32\s+Result\s+ByteBuilder\s+ByteBuilderError/,
        'ByteBuilder may keep the raw copy helper only as a private implementation detail',
    );

    assert.match(
        publicOperation(code, 'push', ['ByteBuilder', 'str'], builderResult),
        /\blet\s+s_len\s+%i32\s+len\s+s[\s\S]*\blet\s+src\s+%MemPtr\s+u8\s+string_data_ptr\s+s[\s\S]*\bbyte_builder_push_bytes_ref\s+builder\s+&src\s+s_len/,
        'ByteBuilder full string append must derive source pointer and length from the same str value',
    );

    assert.match(
        publicOperation(code, 'push_slice', ['ByteBuilder', 'str', 'i32', 'i32'], builderResult),
        /\blet\s+n\s+%i32\s+len\s+s[\s\S]*\bor\s+lt\s+start\s+0\s+or\s+lt\s+end\s+start\s+gt\s+end\s+n[\s\S]*\blet\s+data_len\s+%i32\s+sub\s+end\s+start[\s\S]*\blet\s+src\s+%MemPtr\s+u8\s+mem_ptr_add\s+string_data_ptr\s+s\s+start[\s\S]*\bbyte_builder_push_bytes_ref\s+builder\s+&src\s+data_len/,
        'ByteBuilder string slice append must prove the readable range from str length before raw copy',
    );
    const slice = publicOperation(code, 'push_slice', ['ByteBuilder', '&ByteBuf', 'i32', 'i32'], builderResult);
    assert.match(slice, /\blet\s+n\s+%i32\s+len\s+bytes\s+if:\s+or\s+lt\s+start\s+0\s+or\s+lt\s+end\s+start\s+gt\s+end\s+n\s+then:\s+Result::Err\s+ByteBuilderError\s+builder\s+StdErrorKind::InvalidOperation\b/);
    assert.match(slice, /\beq\s+n\s+0\s+then:\s+reserve\s+builder\s+0\s+else:\s+match\s+ptr\s+bytes:\s+Option::None:\s+Result::Err\s+ByteBuilderError\s+builder\s+StdErrorKind::InvalidOperation\b/);
    assert.match(slice, /\bOption::Some\s+data:\s+let\s+data_len\s+%i32\s+sub\s+end\s+start\s+if\s+eq\s+data_len\s+0:\s+then:\s+reserve\s+builder\s+0\s+else:\s+let\s+src\s+%MemPtr\s+u8\s+mem_ptr_add\s+data\s+start\s+byte_builder_push_bytes_ref\s+builder\s+&src\s+data_len\b/);
    assert.match(
        publicOperation(code, 'push', ['ByteBuilder', 'ByteBuf'], 'Result ByteBuilder ByteBuilderByteBufError'),
        /\bmatch\s+push_slice\s+builder\s+&bytes\s+0\s+len\s+&bytes:\s+Result::Ok\s+next:\s+free\s+bytes\s+Result::Ok\s+next\s+Result::Err\s+e:[\s\S]*?\bResult::Err\s+ByteBuilderByteBufError\s+returned\s+bytes\s+kind\b/,
        '入力を所有する場合も全範囲の検査を行い、失敗時には両方の所有権を返す',
    );
    assert.doesNotMatch(slice, /\bfree\s+bytes\b/, 'a borrowed slice must leave the source owner with the caller');

    assert.match(
        code,
        /struct\s+ByteBuilderError:\s+builder\s+%ByteBuilder\s+error\s+%StdErrorKind/,
        'ByteBuilder fallible owner-consuming APIs must return the consumed builder owner in the error payload',
    );

    assert.match(
        code,
        /struct\s+ByteBuilderByteBufError:\s+builder\s+%ByteBuilder\s+bytes\s+%ByteBuf\s+error\s+%StdErrorKind/,
        'ByteBuilder ByteBuf append failures must expose both consumed owners in the error payload',
    );

    assert.doesNotMatch(
        code,
        /\bfn\s+(?:reserve|finish|push(?:_ascii|_decimal|_slice)?)\s+%fn\s+ByteBuilder\b[^\n]*Result\s+(?:ByteBuilder|ByteBuf)\s+StdErrorKind/,
        'ByteBuilder owner-consuming fallible APIs must not return bare StdErrorKind errors',
    );

    assert.match(
        code,
        /\bbyte_builder_with_len\s+reserved\s+add\s+len0\b/,
        'ByteBuilder append paths must update len through the owner-preserving helper',
    );
}

function assertLeb128OwnerBoundary(code) {
    for (const type of ['i32', 'u32']) {
        const width = new RegExp(`\\bpub\\s+fn\\s+len\\s+%fn\\s+${type}\\s+i32\\b`);
        const append = new RegExp(`\\bpub\\s+fn\\s+append\\s+%fn\\s+ByteBuilder\\s+fn\\s+${type}\\s+Result\\s+ByteBuilder\\s+ByteBuilderError\\b`);
        assert.match(code, width, `LEB128 must expose the encoded length for ${type}`);
        assert.match(code, append, `LEB128 append must return the builder on either outcome for ${type}`);
    }
    assert.doesNotMatch(code, /#import\s+"(?:std|platforms|core\/mem)(?:\/|")|#extern\b/, 'LEB128 must use ByteBuilder without host or raw memory access');
}

function assertStringBuilderOwnerBoundary(code) {
    assert.doesNotMatch(
        code,
        /struct\s+StringBuilder:[\s\S]*parts\s+%Vec\s+str/,
        'StringBuilder must not store non-Copy str payloads in Vec raw storage',
    );

    assert.match(
        code,
        /struct\s+StringBuilder:\s+bytes\s+%ByteBuilder/,
        'StringBuilder must delegate byte storage ownership to ByteBuilder instead of duplicating raw MemPtr state',
    );

    assert.doesNotMatch(
        code,
        /struct\s+StringBuilder:[\s\S]*\b(?:data|ptr)\s+%Option\s+MemPtr\s+u8/,
        'StringBuilder must not keep a direct Option<MemPtr<u8>> owner field',
    );

    assert.doesNotMatch(
        code,
        /\bStringBuilder\s+mem_ptr_wrap\b/,
        'StringBuilder must not encode empty storage as mem_ptr_wrap 0',
    );

    assert.doesNotMatch(
        code,
        /\b(?:alloc_ptr|realloc_ptr|dealloc_ptr)<u8>/,
        'StringBuilder must not allocate or free raw byte storage directly; use ByteBuilder',
    );

    assert.doesNotMatch(
        code,
        /\b(?:mem_copy|store|store_u8)\b/,
        'StringBuilder append/build must not perform raw byte mutation directly; use ByteBuilder',
    );

    assert.doesNotMatch(
        code,
        /\bget(?:_ref)?\s+(?:&)?(?:sb|reserved)\s+"(?:data|ptr|cap|len)"/,
        'StringBuilder must not inspect a duplicated raw byte layout',
    );

    assert.match(
        code,
        /\bfn\s+string_builder_from_byte_builder\s+%fn\s+ByteBuilder\s+StringBuilder/,
        'StringBuilder must centralize wrapping a ByteBuilder owner',
    );

    assert.match(
        code,
        /\bfn\s+string_builder_into_byte_builder\s+%fn\s+StringBuilder\s+ByteBuilder/,
        'StringBuilder must centralize consuming conversion back to ByteBuilder',
    );

    for (const call of [
        /\bpush\s+string_builder_into_byte_builder\s+sb\s+s\b/,
        /\bpush\s+string_builder_into_byte_builder\s+sb\s+c\b/,
        /\bpush\s+string_builder_into_byte_builder\s+sb\s+byte\b/,
        /\bpush_ascii\s+string_builder_into_byte_builder\s+sb\s+c\b/,
        /\bpush_decimal\s+string_builder_into_byte_builder\s+sb\s+value\b/,
        /\bpush_slice\s+string_builder_into_byte_builder\s+sb\s+s\s+start\s+end\b/,
    ]) {
        assert.match(code, call, 'StringBuilder must delegate the corresponding byte write to ByteBuilder');
    }

    for (const [type, value] of [['str', 's'], ['i32', 'value']]) {
        const params = ['StringBuilder', type];
        assert.match(
            publicOperation(code, 'sb_append_result', params, 'Result StringBuilder str'),
            new RegExp(`\\bmap_err\\s+try_append\\s+sb\\s+${value}\\s+string_builder_error\\b`),
            `${type} の追記では失敗理由だけを説明文に変換する`,
        );
        assert.match(
            publicOperation(code, 'sb_append', params, 'StringBuilder'),
            new RegExp(`\\bappend_or_empty\\s+sb_append_result\\s+sb\\s+${value}\\b`),
            `${type} の追記では失敗時だけ空のビルダーを返す`,
        );
    }
    assert.match(
        code,
        /\bfn\s+append_or_empty\s+%fn\s+Result\s+StringBuilder\s+str\s+StringBuilder\s+\\result:\s+match\s+result:\s+Result::Ok\s+next:\s+next\s+Result::Err\s+_:\s+string_builder_empty\b/,
        '追記に成功したビルダーをそのまま返し、失敗時に新たな領域を確保しない',
    );

    assert.match(
        publicOperation(code, 'try_build', ['StringBuilder'], 'Result str StdErrorKind'),
        /\bmatch\s+finish\s+string_builder_into_byte_builder\s+sb:\s+Result::Err\s+e:\s+let\s+kind\s+error_kind\s+&e\s+free\s+e\s+Result::Err\s+kind\s+Result::Ok\s+bytes:\s+from_utf8\s+bytes\b/,
        'StringBuilder must release a failed ByteBuilder or decode the finished ByteBuf',
    );
}

module.exports = {
    stripNeplComments,
    assertByteBuilderOwnerBoundary,
    assertLeb128OwnerBoundary,
    assertStringBuilderOwnerBoundary,
};
