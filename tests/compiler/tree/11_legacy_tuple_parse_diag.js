const { assert } = require('./_shared');

module.exports = {
    id: 'parse_tree_legacy_tuple_diagnostics',
    async run(api) {
        const cases = ['let t (1, true)', 'let t %(i32, i32) Tuple:\n        1\n        2'];
        for (const expression of cases) {
            const source = `#entry main
#indent 4
#target core

fn main %fn void i32 \\void:
    ${expression}
    0
`;
            const result = api.analyze_parse(source);
            assert.equal(result?.stage, 'parse');
            assert.deepEqual(result.diagnostics.map(d => d.code), ['parser.parentheses_not_allowed']);
            assert.ok(result.diagnostics[0].message.includes('parentheses'));
        }
        return { checked: 3 * cases.length };
    },
};
