#!/usr/bin/env node

const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { parseFile } = require('./parser');

const repoRoot = path.resolve(__dirname, '..');

const contracts = [
    {
        rel: ['stdlib', 'core', 'str.nepl'],
        name: 'string_find_doc',
        count: 6,
    },
    {
        rel: ['stdlib', 'alloc', 'string', 'integer.nepl'],
        index: 0,
        name: 'string_integer_facade_doc',
        count: 2,
    },
    {
        rel: ['stdlib', 'alloc', 'string', 'float.nepl'],
        index: 0,
        name: 'string_float_facade_doc',
        count: 2,
    },
    {
        rel: ['stdlib', 'alloc', 'string', 'scanner.nepl'],
        name: 'alloc_string_scanner_module_doc',
        count: 7,
    },
    {
        rel: ['stdlib', 'core', 'str.nepl'],
        name: 'str_byte_is_ascii_space_at_doc',
        count: 7,
    },
    {
        rel: ['stdlib', 'alloc', 'string', 'scanner.nepl'],
        name: 'alloc_string_scanner_ascii_predicates_doc',
        count: 33,
    },
    {
        rel: ['stdlib', 'alloc', 'string', 'scanner.nepl'],
        name: 'alloc_string_scanner_ascii_upper_doc',
        count: 2,
    },
    {
        rel: ['stdlib', 'alloc', 'string', 'scanner.nepl'],
        name: 'alloc_string_scanner_ascii_lower_doc',
        count: 2,
    },
    {
        rel: ['stdlib', 'alloc', 'string', 'scanner.nepl'],
        name: 'alloc_string_scanner_ascii_alpha_doc',
        count: 3,
    },
    {
        rel: ['stdlib', 'alloc', 'string', 'scanner.nepl'],
        name: 'alloc_string_scanner_inline_space_doc',
        count: 4,
    },
    {
        rel: ['stdlib', 'alloc', 'string', 'scanner.nepl'],
        name: 'alloc_string_scanner_range_doc',
        count: 11,
    },
    {
        rel: ['stdlib', 'core', 'str.nepl'],
        name: 'str_starts_with_at_doc',
        count: 6,
    },
    {
        rel: ['stdlib', 'core', 'str', 'integer', 'parse.nepl'],
        name: 'string_integer_parse_module_doc',
        count: 2,
    },
    {
        rel: ['stdlib', 'core', 'str', 'integer', 'parse.nepl'],
        name: 'string_integer_parse_doc',
        count: 6,
    },
    {
        rel: ['stdlib', 'core', 'str', 'integer', 'parse.nepl'],
        name: 'alloc_string_integer_body_doc',
        count: 2,
    },
    {
        rel: ['stdlib', 'core', 'str', 'integer', 'parse.nepl'],
        name: 'alloc_string_integer_to_i32_radix_doc',
        count: 5,
    },
    {
        rel: ['stdlib', 'core', 'str', 'integer', 'parse.nepl'],
        name: 'alloc_string_integer_i128_fits_i64_doc',
        count: 4,
    },
    {
        rel: ['stdlib', 'core', 'str', 'integer', 'parse.nepl'],
        name: 'alloc_string_integer_to_i64_radix_doc',
        count: 5,
    },
    {
        rel: ['stdlib', 'core', 'str', 'integer', 'parse.nepl'],
        name: 'alloc_string_integer_to_u128_doc',
        count: 3,
    },
    {
        rel: ['stdlib', 'core', 'str', 'integer', 'parse.nepl'],
        name: 'alloc_string_integer_to_u128_radix_doc',
        count: 5,
    },
    {
        rel: ['stdlib', 'core', 'str', 'integer', 'parse.nepl'],
        name: 'string_integer_parse_digit_window_doc',
        count: 2,
    },
    {
        rel: ['stdlib', 'core', 'str', 'integer', 'parse.nepl'],
        name: 'alloc_string_integer_i128_positive_magnitude_doc',
        count: 3,
    },
    {
        rel: ['stdlib', 'core', 'str', 'integer', 'parse.nepl'],
        name: 'alloc_string_integer_i128_negative_magnitude_doc',
        count: 3,
    },
    {
        rel: ['stdlib', 'core', 'str', 'integer', 'parse.nepl'],
        name: 'alloc_string_integer_i128_magnitude_doc',
        count: 4,
    },
    {
        rel: ['stdlib', 'core', 'str', 'integer', 'parse.nepl'],
        name: 'alloc_string_integer_to_i128_doc',
        count: 4,
    },
    {
        rel: ['stdlib', 'core', 'str', 'integer', 'parse.nepl'],
        name: 'alloc_string_integer_to_i128_radix_doc',
        count: 6,
    },
    {
        rel: ['stdlib', 'alloc', 'string', 'integer', 'format.nepl'],
        name: 'alloc_string_integer_format_module_doc',
        count: 4,
    },
    {
        rel: ['stdlib', 'alloc', 'string', 'integer', 'format.nepl'],
        name: 'alloc_string_integer_from_i32_radix_doc',
        count: 3,
    },
    {
        rel: ['stdlib', 'alloc', 'string', 'integer', 'format.nepl'],
        name: 'alloc_string_integer_from_i64_radix_doc',
        count: 3,
    },
    {
        rel: ['stdlib', 'alloc', 'string', 'integer', 'format.nepl'],
        name: 'alloc_string_integer_from_u128_doc',
        count: 2,
    },
    {
        rel: ['stdlib', 'alloc', 'string', 'integer', 'format.nepl'],
        name: 'alloc_string_integer_from_u128_radix_doc',
        count: 3,
    },
    {
        rel: ['stdlib', 'alloc', 'string', 'integer', 'format.nepl'],
        name: 'alloc_string_integer_from_i128_doc',
        count: 2,
    },
    {
        rel: ['stdlib', 'alloc', 'string', 'integer', 'format.nepl'],
        name: 'alloc_string_integer_from_i128_radix_doc',
        count: 3,
    },
    {
        rel: ['stdlib', 'core', 'str', 'float', 'parse.nepl'],
        index: 0,
        name: 'string_float_parse_doc',
        count: 5,
    },
    {
        rel: ['stdlib', 'core', 'str', 'float', 'parse.nepl'],
        name: 'alloc_string_float_body_doc',
        count: 2,
    },
    {
        rel: ['stdlib', 'core', 'str', 'float', 'parse.nepl'],
        name: 'alloc_string_float_to_f64_doc',
        count: 8,
    },
    {
        rel: ['stdlib', 'core', 'str', 'float', 'parse.nepl'],
        name: 'alloc_string_float_to_f32_doc',
        count: 2,
    },
    {
        rel: ['stdlib', 'alloc', 'string', 'float', 'format.nepl'],
        name: 'alloc_string_float_format_module_doc',
        count: 4,
    },
    {
        rel: ['stdlib', 'alloc', 'string', 'float', 'format.nepl'],
        name: 'alloc_string_float_fraction_trim_doc',
        count: 4,
    },
    {
        rel: ['stdlib', 'alloc', 'string', 'float', 'format.nepl'],
        name: 'alloc_string_float_fraction_write_doc',
        count: 1,
    },
    {
        rel: ['stdlib', 'alloc', 'string', 'float', 'format.nepl'],
        name: 'alloc_string_float_build_fixed_doc',
        count: 2,
    },
    {
        rel: ['stdlib', 'alloc', 'string', 'float', 'format.nepl'],
        name: 'alloc_string_float_from_f64_result_doc',
        count: 4,
    },
    {
        rel: ['stdlib', 'alloc', 'string', 'float', 'format.nepl'],
        name: 'alloc_string_float_from_f64_doc',
        count: 3,
    },
    {
        rel: ['stdlib', 'alloc', 'string', 'float', 'format.nepl'],
        name: 'alloc_string_float_from_f32_doc',
        count: 1,
    },
    {
        rel: ['stdlib', 'core', 'str', 'integer', 'common', 'bool.nepl'],
        index: 0,
        name: 'string_from_bool_doc',
        count: 2,
    },
    {
        rel: ['stdlib', 'core', 'str', 'integer', 'common', 'bool.nepl'],
        index: 1,
        name: 'string_to_bool_doc',
        count: 3,
    },
    {
        rel: ['stdlib', 'alloc', 'string', 'builder', 'append.nepl'],
        name: 'try_append_char_doc',
        count: 1,
    },
    {
        rel: ['stdlib', 'alloc', 'string', 'builder', 'append.nepl'],
        name: 'sb_append_ascii_doc',
        count: 2,
    },
    {
        rel: ['stdlib', 'alloc', 'string', 'builder', 'append.nepl'],
        name: 'sb_append_byte_doc',
        count: 2,
    },
    {
        rel: ['stdlib', 'alloc', 'string', 'builder', 'append.nepl'],
        name: 'sb_append_doc',
        count: 1,
    },
    {
        rel: ['stdlib', 'alloc', 'string', 'builder', 'build.nepl'],
        name: 'sb_build_doc',
        count: 2,
    },
    {
        rel: ['stdlib', 'alloc', 'string', 'builder', 'reserve.nepl'],
        name: 'string_builder_new_doc',
        count: 2,
    },
    {
        rel: ['stdlib', 'alloc', 'string', 'builder', 'append.nepl'],
        name: 'sb_append_i32_doc',
        count: 1,
    },
    {
        rel: ['stdlib', 'alloc', 'string', 'char_offsets.nepl'],
        name: 'alloc_string_char_offsets_module_doc',
        count: 1,
    },
    {
        rel: ['stdlib', 'alloc', 'string', 'char_offsets.nepl'],
        name: 'alloc_string_char_offsets_step_byte_doc',
        count: 4,
    },
    {
        rel: ['stdlib', 'alloc', 'string', 'char_offsets.nepl'],
        name: 'alloc_string_char_offsets_step_width_doc',
        count: 3,
    },
    {
        rel: ['stdlib', 'alloc', 'string', 'char_offsets.nepl'],
        name: 'alloc_string_char_offsets_struct_doc',
        count: 2,
    },
    {
        rel: ['stdlib', 'alloc', 'string', 'char_offsets.nepl'],
        name: 'alloc_string_char_offsets_new_doc',
        count: 2,
    },
    {
        rel: ['stdlib', 'alloc', 'string', 'char_offsets.nepl'],
        name: 'alloc_string_char_offsets_result_doc',
        count: 5,
    },
    {
        rel: ['stdlib', 'alloc', 'string', 'slice', 'byte.nepl'],
        name: 'alloc_string_slice_byte_module_doc',
        count: 4,
    },
    {
        rel: ['stdlib', 'alloc', 'string', 'slice', 'byte.nepl'],
        name: 'alloc_string_slice_result_doc',
        count: 6,
    },
    {
        rel: ['stdlib', 'alloc', 'string', 'slice', 'byte.nepl'],
        name: 'alloc_string_slice_fallback_doc',
        count: 3,
    },
    {
        rel: ['stdlib', 'alloc', 'string', 'slice', 'char.nepl'],
        name: 'alloc_string_slice_char_module_doc',
        count: 4,
    },
    {
        rel: ['stdlib', 'alloc', 'string', 'slice', 'char.nepl'],
        name: 'alloc_string_slice_next_char_ok_doc',
        count: 2,
    },
    {
        rel: ['stdlib', 'alloc', 'string', 'slice', 'char.nepl'],
        name: 'alloc_string_slice_decode_char_doc',
        count: 4,
    },
    {
        rel: ['stdlib', 'alloc', 'string', 'slice', 'char.nepl'],
        name: 'alloc_string_slice_char_byte_or_invalid_doc',
        count: 2,
    },
    {
        rel: ['stdlib', 'alloc', 'string', 'slice', 'char.nepl'],
        name: 'alloc_string_slice_next_char_result_doc',
        count: 6,
    },
    {
        rel: ['stdlib', 'alloc', 'string', 'slice', 'char.nepl'],
        name: 'alloc_string_slice_char_count_doc',
        count: 3,
    },
    {
        rel: ['stdlib', 'alloc', 'string', 'slice', 'char.nepl'],
        name: 'alloc_string_slice_char_byte_index_doc',
        count: 3,
    },
    {
        rel: ['stdlib', 'alloc', 'string', 'slice', 'char.nepl'],
        name: 'alloc_string_slice_char_at_doc',
        count: 3,
    },
    {
        rel: ['stdlib', 'alloc', 'string', 'slice', 'char.nepl'],
        name: 'alloc_string_slice_chars_result_doc',
        count: 3,
    },
    {
        rel: ['stdlib', 'alloc', 'string', 'slice', 'char.nepl'],
        name: 'alloc_string_slice_starts_with_char_doc',
        count: 2,
    },
    {
        rel: ['stdlib', 'alloc', 'string', 'slice', 'char.nepl'],
        name: 'alloc_string_slice_contains_char_doc',
        count: 2,
    },
    {
        rel: ['stdlib', 'alloc', 'string', 'concat.nepl'],
        name: 'alloc_string_concat_module_doc',
        count: 2,
    },
    {
        rel: ['stdlib', 'alloc', 'string', 'concat.nepl'],
        name: 'alloc_string_concat_result_doc',
        count: 2,
    },
    {
        rel: ['stdlib', 'alloc', 'string', 'concat.nepl'],
        name: 'alloc_string_concat_fallback_doc',
        count: 2,
    },
    {
        rel: ['stdlib', 'alloc', 'string', 'concat.nepl'],
        name: 'alloc_string_concat3_doc',
        count: 2,
    },
];

for (const { rel, index, name, count } of contracts) {
    const file = path.join(repoRoot, ...rel);
    const parsed = parseFile(file);
    const matchingDoctests = parsed.doctests.filter((doctest) =>
        new RegExp(`test_report_new "${name}"`).test(doctest.code),
    );
    assert.equal(
        matchingDoctests.length,
        1,
        `${rel.join('/')} must keep exactly one doc-comment doctest for ${name}`,
    );

    const source = fs.readFileSync(file, 'utf8');
    const doctest = matchingDoctests[0];
    assert.equal(doctest.ret, null, `${name} must not use ret as test-success metadata`);
    assert.equal(doctest.exit_code, 0, `${name} must pin exit_code: 0`);
    assert.match(
        doctest.stdout,
        new RegExp(`^test_report name="${name}" count=${count} failed=0\\n`),
        `${name} must pin canonical stdout report`,
    );
    assert.match(doctest.code, new RegExp(`test_report_new "${name}"`), `${name} must construct a named TestReport`);
    assert.match(doctest.code, /test_report_print_stdout report/, `${name} must print the report`);
    assert.match(doctest.code, /test_report_exit_code shown/, `${name} must derive exit code from the shown report`);
    assert.doesNotMatch(source, /\bchecks_exit_code\b/, `${rel.join('/')} must not hide report details behind checks_exit_code`);
    assert.doesNotMatch(source, /\bresult_exit_code\b/, `${rel.join('/')} must not hide report details behind result_exit_code`);
}

for (const [rel, snippets] of [
    [
        ['stdlib', 'alloc', 'string', 'scanner.nepl'],
        [
            'byte offset で読む parser / scanner 向け helper',
            'Unicode scalar index ではありません',
            'UTF-8 文字単位の検索 API ではありません',
            'Unicode digit 判定ではありません',
            'Unicode の大文字判定や locale 依存判定は行いません',
            'Unicode の小文字判定や locale 依存判定は行いません',
            'digit、underscore、non-ASCII byte は `false`',
            'space、tab、CR は `true` を返します',
            'LF は行境界なので `false` を返します',
            'CR は CRLF 入力で行末直前に残る byte',
            'Unicode 空白や form feed などは扱いません',
            'inline nul rejected',
            'hex upper G rejected',
            '判定本体は `scanner_byte_is_ascii_digit` へ委譲します',
            'prefix 文字、non-ASCII byte は `false`',
            '`start < 0` は 0 に丸め',
            '`end > len(s)` は `len(s)` に丸め',
            'LF は inline space ではないため、この helper だけでは word boundary としません',
            'skip stops before non-inline',
            'word end keeps lf',
            '返り値は byte offset',
        ],
    ],
    [
        ['stdlib', 'alloc', 'string', 'builder', 'append.nepl'],
        [
            '空 builder fallback',
            '[入力/にゅうりょく]のビルダーを[消費/しょうひ]',
            '`format_radix value 10`',
            '[再確保/さいかくほ]を[除/のぞ]く[時間/じかん]は[桁数/けたすう]に[比例/ひれい]する',
            '`sb_append sb 65` は `65`、`sb_append_byte sb 65` は `A`',
            '[入力/にゅうりょく]の[領域/りょういき]を[解放/かいほう]し、[空/から]のビルダーを[返/かえ]す',
            'UTF-8 妥当性はこの helper では検査しません',
            '既存 byte 数に応じた再確保 cost',
            'Result::Err',
        ],
    ],
    [
        ['stdlib', 'alloc', 'string', 'builder', 'build.nepl'],
        [
            '空文字列 fallback',
            '蓄積 byte 列を UTF-8 として検証',
            'sb_build_result',
            'O(total_bytes)',
        ],
    ],
    [
        ['stdlib', 'alloc', 'string', 'builder', 'reserve.nepl'],
        [
            'string_builder_new_result',
            '空 builder fallback',
            'error reason が必要な場合',
            'state access 自体は O(1)',
        ],
    ],
    [
        ['stdlib', 'alloc', 'string', 'builder_ext.nepl'],
        [
            'sb_append_slice_result:',
            '`try_append_slice`',
            '文字境界でない範囲は `Err` になります',
        ],
    ],
    [
        ['stdlib', 'alloc', 'string', 'char_offsets.nepl'],
        [
            '[範囲外/はんいがい]を[示/しめ]す `-1` は[内部/ないぶ]のバイト[判定/はんてい]だけで[使/つか]う',
            'Result::Err "string.char invalid slice range"',
            '`start_byte <= end_byte` や範囲内であることの検査は行いません',
            '`0 <= start_char <= end_char <= str_char_count(s)`',
            '`Result` payload を作らずに 1 回の走査',
            'char は UTF-8 scalar value 単位',
            '[継続/けいぞく]バイトから[始/はじ]まる[位置/いち]、[不正/ふせい]なバイト[列/れつ]では 0 を[返/かえ]す',
        ],
    ],
    [
        ['stdlib', 'alloc', 'string', 'slice', 'byte.nepl'],
        [
            'byte index の半開区間を、UTF-8 文字境界に揃っている場合だけ新しい `str` として切り出します',
            '`str_slice_result` の index は byte index です。char index ではありません',
            '文字境界でない範囲は `Result::Err` にします',
            '`start` は 0 未満なら 0 に、`end` は `start` 未満なら `start` に',
            '丸め後の start/end が UTF-8 文字境界であることを確認してから',
            '`str_slice_result s start end` が `Result::Ok out` なら `out` を返します',
            'UTF-8 文字境界違反や allocation failure などで `Result::Err` なら `""` を返します',
            'error reason が必要な新規コードでは `str_slice_result` を使います',
            'fallback は互換層のための仕様です',
            'ISS-20260606T073427291Z-STRING-SLICE-CHAR-ERROR-KIND-COLLAPSED-STR-4F9E2A81',
            'string_from_mem_unchecked_result src out_len',
            'alloc_string_slice_result_doc',
        ],
    ],
    [
        ['stdlib', 'alloc', 'string', 'slice', 'char.nepl'],
        [
            'char 系 API は Unicode scalar value 単位です。表示幅や grapheme cluster は扱いません',
            '`next_byte_index` の範囲検査は行いません',
            'owner を持たない `CharUtf8Step` を返すだけで、allocation は行いません',
            'surrogate range と `0x10FFFF` 超過は `Result::Err "string.char invalid scalar"`',
            'ISS-20260606T073427291Z-STRING-SLICE-CHAR-ERROR-KIND-COLLAPSED-STR-4F9E2A81',
            '`byte_at_or` が[範囲外/はんいがい]を[示/しめ]す `-1` を[返/かえ]した[場合/ばあい]も `Result::Err` を[返/かえ]す',
            '[継続/けいぞく]バイトを[読/よ]む[前/まえ]に[残/のこ]りのバイト[数/すう]を[検査/けんさ]する',
            '`byte_index` は UTF-8 の[文字/もじ][境界/きょうかい]を[指定/してい]する',
            'StringUtf8LeadKind::Two',
            'StringUtf8LeadKind::Three',
            'StringUtf8LeadKind::Four',
            'byte length ではありません',
            '`char_index == str_char_count s` のときは末尾 byte offset を返します',
            '`0 <= char_index < str_char_count(s)`',
            '範囲は char index で指定します。byte index ではありません',
            'offset 計算を `char_offsets` module に委譲し、owned `str` 構築は `str_slice_result` に委譲します',
            '先頭の Unicode scalar value だけを decode し',
            'decode error に遭遇した場合は、その位置で走査を止めて `false` のまま返します',
            'alloc_string_slice_next_char_result_doc',
            'alloc_string_slice_contains_char_doc',
        ],
    ],
    [
        ['stdlib', 'alloc', 'string', 'concat.nepl'],
        [
            'root facade から allocation / raw copy の責務を分離します',
            '入力文字列は UTF-8 不変条件を満たす前提',
            'allocation failure や確保前の長さ不正の error reason が必要な処理では `concat_result` を使います',
            '`Result::Err` は `string_alloc_region` の確保失敗または確保前の長さ不正をそのまま返します',
            '途中まで構築された `str` owner は公開しません',
            'error reason を捨てて `""` を返します',
            'fallback は互換層のための仕様',
            '新規コードでは `concat_result` を使ってください',
            '`a + b` の中間文字列を 1 つ確保',
            '`a + b` の内容が 2 回目の連結時に再コピーされます',
            'string_alloc_region',
            'mem_copy',
        ],
    ],
    [
        ['stdlib', 'core', 'str', 'integer', 'parse.nepl'],
        [
            '`u8`、`i32`、`i64`、`u128`、`i128` の[整数/せいすう]',
            '`parse text` は十進、`parse radix text` は[指定/してい]した基数',
            '`%Result i64 IntegerParseError parse text`',
            '`NumberText` で数字の[区間/くかん]と負号を渡す',
            '`IntegerParseError` は不正な桁の UTF-8 バイト[位置/いち]',
            '`NegativeUnsigned` は符号なし[整数/せいすう]に対して負号を[指定/してい]',
            '`byte_at_or` と `digit_or` は無効な[入力/にゅうりょく]に -1 を[返/かえ]す',
            '文字列全体と区間のどちらも、[失敗/しっぱい]時は同じ `IntegerParseError` を返す',
            '接頭辞を除去しないため、十六進の `0b` は 11 となる',
            'i32 の下限を扱うため、[値/あたい]を常に 0 以下に保って累積する',
            '`i128_fits_i64` で上位 64 ビットが下位の符号拡張と一致',
            '`u128_max` を基数で割った商と余りを先に計算し',
            '数字の部分[文字列/もじれつ]を[複製/ふくせい]しない',
            '2^127 は負号がある場合だけ受理し',
            '最小値 `-170141183460469231731687303715884105728` まで受理する',
            'parse_magnitude',
            'u128_can_mul_add_small',
            'i128_magnitude_allowed',
        ],
    ],
    [
        ['stdlib', 'alloc', 'string', 'integer', 'format.nepl'],
        [
            '`format value` は[整数/せいすう]を十進表記の[文字列/もじれつ]にする',
            '[確保/かくほ]できない場合は `"0"` を[返/かえ]す',
            '`format_radix value radix` は `Result str IntegerFormatError` を[返/かえ]す',
            '基数は 2、8、10、16 を受理する',
            '十六進の英字は `a` から `f` を用いる',
            '`InvalidRadix` は[指定/してい]した基数を保持する',
            '`OutOfMemory` は[出力/しゅつりょく]用の[領域/りょういき]を[確保/かくほ]できなかったことを示す',
            '無効な基数は桁数の計算と[領域/りょういき]の[確保/かくほ]に先立って検出する',
            '`string_alloc_region` で[出力/しゅつりょく][領域/りょういき]を 1 回だけ[確保/かくほ]し',
            '除算の余りを[末尾/まつび]から順に書き込む',
            '負号が必要な場合は[先頭/せんとう]に 1 バイト書き込む',
            '`string_finish` は[領域/りょういき]の[所有権/しょゆうけん]を受け取り',
            '129 バイト',
        ],
    ],
    [
        ['stdlib', 'alloc', 'string', 'float', 'format.nepl'],
        [
            '`format` と `try_format` は `f32` と `f64` を固定小数点表記',
            '小数部は最大 6 桁で打ち切り',
            '最後の桁は四捨五入しない',
            'expected=\\"0.666666\\" actual=\\"0.666666\\"',
            '正負のゼロは `"0"`、正の無限大は `"inf"`、負の無限大は `"-inf"`、NaN は `"nan"`',
            '負号を保持し、`"-0"`',
            '非有限[値/あたい]と正負のゼロは[文字列/もじれつ]定数',
            '`Result::Err StdErrorKind::OutOfMemory`',
            '`format` は[失敗/しっぱい]時に `"0"` を[返/かえ]す',
            '絶対[値/あたい]が 2^63 以上の有限[値/あたい]はすべて[整数/せいすう]',
            '積と繰り上がりの和を 10 × 2^59 未満に保つ',
            '余分な桁は高々 1 桁となる',
            '各桁は 0 から 9 までとする',
            'Result::Err "string.float invalid fraction trim"',
            'Result::Err "string.float invalid fraction digit"',
            '少なくとも `trim` バイトの書き込みが可能な[領域/りょういき]を与える',
            '`f32` で表現した[値/あたい]を `f64` に拡張',
            'emit_fraction',
            'emit_whole',
            'string_alloc_region',
            'mem_copy',
            'string_finish',
        ],
    ],
    [
        ['stdlib', 'core', 'str', 'float', 'parse.nepl'],
        [
            '`parse` は `str` または `NumberText` を受け取り、結果の期待型に従って `f32` または `f64` を返す',
            '`%Result f64 FloatParseError parse text`',
            '`NumberText` の本体から先頭の符号を除き、負号の有無を `negative` に指定する',
            '`InvalidRange` は範囲外の添字、逆順の区間、UTF-8 の文字境界の誤りを示す',
            '数字列が空の場合は `EmptyInput`、正負の符号だけがある場合は `SignWithoutDigits`',
            '不正な文字の位置は元の文字列を基準にする',
            '仮数に数字がない場合は `MissingMantissaDigits`、指数部に数字がない場合は `MissingExponentDigits`',
            '仮数の不正な文字は `InvalidCharacter`、指数部の不正な文字は `InvalidExponentDigit`',
            '符号を除いた本体が `nan` または `inf` と完全に一致する場合は `UnsupportedSymbol`',
            '丸めの結果が無限大または符号付きゼロになる場合も解析は成功する',
            '18 桁を超える有効数字は仮数から除き、桁数で指数を補正する',
            '入力と単精度の丸め境界を直接比較するため、倍精度で丸めた値を単精度に縮小するときの二重丸めを防ぐ',
        ],
    ],
]) {
    const source = fs.readFileSync(path.join(repoRoot, ...rel), 'utf8');
    for (const snippet of snippets) {
        assert.match(
            source,
            new RegExp(snippet.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')),
            `${rel.join('/')} must preserve StringBuilder fallback/owner contract snippet: ${snippet}`,
        );
    }
}

console.log('alloc string doc report contract passed');
