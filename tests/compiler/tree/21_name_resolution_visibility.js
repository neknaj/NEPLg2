const { assert } = require('./_shared');

module.exports = {
    id: 'name_resolution_import_visibility_and_rebinding',
    async run(api) {
        const source = String.raw`#entry main
#indent 4
#no_prelude
#import "./lib/types" as { value as visible }
#import "./other/types" as other
fn main %fn void i32 \void:
    let _ visible
    let value 3
    let value value
    other::hidden
    public_value
    other::public_value
`;
        const result = api.analyze_name_resolution_with_vfs('/virtual/main.nepl', source, {
            '/virtual/lib/types.nepl': '#indent 4\npub fn value %fn void i32 \\void:\n    1\n',
            '/virtual/other/types.nepl': '#indent 4\nfn hidden %fn void i32 \\void:\n    0\npub fn public_value %fn void i32 \\void:\n    2\n',
        }, { warn_shadow: true });
        assert.equal(result.ok, true);
        const reference = (name) => {
            const found = result.references.find((ref) => ref.name === name);
            assert.ok(found, 'missing reference to ' + name);
            return found;
        };
        assert.equal(reference('visible').resolved_def.span.file_path, '/virtual/lib/types.nepl');
        assert.equal(reference('other::public_value').resolved_def.span.file_path, '/virtual/other/types.nepl');
        assert.equal(reference('other::hidden').candidate_def_ids.length, 0);
        assert.equal(reference('public_value').candidate_def_ids.length, 0);
        const values = result.definitions.filter((d) => d.name === 'value' && d.span.file_path === '/virtual/main.nepl');
        assert.equal(values.length, 2);
        assert.equal(reference('value').resolved_def_id, values[0].id);
        assert.equal(result.definitions.some((d) => d.name === '_'), false);
        assert.equal(result.shadow_diagnostics.some((d) => d.name === 'value' && d.severity === 'warning'), false);
        return { checked: 9 };
    },
};
