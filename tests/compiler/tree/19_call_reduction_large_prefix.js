const { assert } = require('./_shared');

module.exports = {
    id: 'call_reduction_large_prefix_chain',
    async run(api) {
        const callCount = 1105;
        const chain = Array.from({ length: callCount }, () => 'inc').join(' ');
        const source = `#entry main
#indent 4
#target core

fn inc <(i32)->i32> (x):
    x

fn main %fn void i32 \\void:
    ${chain} 0
`;

        const result = api.analyze_semantics(source);
        const withVfs = api.analyze_semantics_with_vfs('/virtual/entry.nepl', source, {});
        for (const analysis of [result, withVfs]) {
            assert.equal(analysis?.stage, 'semantics', 'stage must be semantics');
            assert.equal(!!analysis?.ok, true, 'large prefix chain should typecheck');
            assert.ok(analysis.expressions.length >= callCount, 'each call must retain an expression');
        }

        return {
            checked: 6,
            call_count: callCount,
            expression_count: Array.isArray(result?.expressions) ? result.expressions.length : 0,
        };
    },
};
