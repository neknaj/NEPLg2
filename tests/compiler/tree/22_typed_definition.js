const { assert } = require('./_shared');

module.exports = {
    id: 'typed_definition_for_calls_pipes_and_function_values',
    async run(api) {
        const source = String.raw`#no_prelude
//: integer
fn pick %fn i32 i32 \x:
    x
//: boolean
fn pick %fn bool bool \x:
    x
fn run %fn fn i32 i32 i32 \f:
    f 7
fn main %fn void i32 \void:
    let _ pick true
    let _ pick 1
    let _ 2 |> pick
    run @pick
`;
        const expected = ['boolean', 'integer', 'integer', 'integer'];
        const results = [
            api.analyze_semantics(source),
            api.analyze_semantics_with_vfs('/virtual/main.nepl', source, {}),
        ];
        for (const result of results) {
            assert.equal(result.ok, true, JSON.stringify(result.diagnostics));
            const refs = result.token_resolution.filter((item) => item.name === 'pick');
            const hints = result.token_hints.filter((item) => item.name === 'pick');
            assert.deepEqual(refs.map((r) => r.resolved_definition?.doc), expected);
            assert.deepEqual(hints.map((h) => h.resolved_definition?.doc), expected);
            for (const ref of refs) {
                const token = ref.token_index;
                assert.equal(result.tokens[token].kind, 'Ident');
                assert.equal(result.token_semantics[token].selected_resolved_def_id, ref.resolved_def_id);
                assert.equal(result.token_hints[token].resolved_def_id, ref.resolved_def_id);
                assert.equal(ref.candidate_definitions.length, 2);
            }
        }
        return { checked: 38 };
    },
};
