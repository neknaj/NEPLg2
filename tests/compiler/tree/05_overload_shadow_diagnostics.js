const { assert } = require('./_shared');

const sameSignatureCode = 'resolve.shadow.same_signature_callable';

module.exports = {
    id: 'overload_shadow_diagnostics',
    async run(api) {
        const overloadSource = `#entry main
#indent 4
#target core

fn val_cast %fn i32 i32 \\v:
    v

fn val_cast %fn i32 bool \\_:
    true

fn main %fn void i32 \\void:
    let res_i32 %i32 val_cast 10
    let res_bool %bool val_cast 0
    if res_bool res_i32 0
`;

        const overloadResult = api.analyze_name_resolution(overloadSource);
        assert.equal(!!overloadResult?.ok, true, 'name resolution should succeed for overload source');
        const overloadShadowDiags = overloadResult.shadow_diagnostics;
        assert.equal(
            overloadShadowDiags.some((d) => d.name === 'val_cast' && d.severity === 'warning'),
            false,
            'different signatures must not trigger a name-resolution shadow warning'
        );
        const overloadSemantics = api.analyze_semantics(overloadSource);
        assert.equal(overloadSemantics.ok, true, 'the result type should select each overload');
        assert.equal(
            overloadSemantics.diagnostics.some((d) => d.code === sameSignatureCode),
            false,
            'different return types must not trigger a same-signature diagnostic'
        );

        const sameSigShadowSource = `#entry main
#indent 4
#target core

fn same %fn i32 i32 \\x:
    x

fn same %fn i32 i32 \\x:
    x

fn main %fn void i32 \\void:
    same 1
`;

        const sameSigResult = api.analyze_semantics(sameSigShadowSource);
        assert.equal(!!sameSigResult?.ok, true, 'same signature source should compile with warning');
        const sameSigWarnings = sameSigResult.diagnostics.filter((d) => d.severity === 'warning');
        const redefinitions = sameSigWarnings.filter((d) => d.code === sameSignatureCode);
        assert.equal(redefinitions.length, 1, 'the second declaration should emit one shadow warning');

        // 主位置は再定義した関数名、副位置は元の関数名を指す。
        const first = sameSigShadowSource.indexOf('same');
        const second = sameSigShadowSource.indexOf('same', first + 4);
        const [warning] = redefinitions;
        assert.deepEqual([warning.primary.start, warning.primary.end], [second, second + 4]);
        assert.ok(
            warning.secondary.some(({ span }) => span.start === first && span.end === first + 4),
            'the warning should refer to the previous definition'
        );

        return {
            checked: 8,
            overload_shadow_diag_count: overloadShadowDiags.length,
            same_sig_warning_count: sameSigWarnings.length,
        };
    },
};
