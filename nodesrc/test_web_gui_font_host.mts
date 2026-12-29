import assert from "node:assert/strict";
import { test } from "node:test";
import { guiFontResourceImports } from "../web/src/gui-font/host.ts";
import { readGuiFontResourceBinaryFromVfs } from "../web/src/gui-font/font-resource-vfs.ts";
import { VFS } from "../web/src/runtime/vfs.ts";

const path = "fonts/書体.ttf";
const encoded = new TextEncoder().encode(path);
const args = [1, encoded.length, 1] as const;

test("the Web font imports copy cached bytes directly into current guest memory", () => {
    const vfs = new VFS();
    vfs.writeFile("/" + path, Uint8Array.of(0, 255, 7));
    const cached = readGuiFontResourceBinaryFromVfs(vfs, path, 1);
    assert.ok(cached.ok);
    const memory = new WebAssembly.Memory({ initial: 1 });
    new Uint8Array(memory.buffer).set(encoded, 1);
    const host = guiFontResourceImports((ptr, len) => {
        const bytes = new Uint8Array(memory.buffer, ptr, len);
        if (ptr === 32) {
            bytes.set = (source) => {
                assert.equal(source, cached.bytes);
                Uint8Array.prototype.set.call(bytes, source);
            };
        }
        return bytes;
    }, (name, policy) => name === path && policy === 1 ? cached : { ok: false, reason: "MissingResource" });
    assert.deepEqual(Object.keys(host).sort(), ["font_resource_byte_len", "font_resource_read_bytes"]);
    assert.equal(host.font_resource_byte_len(...args), 3);
    memory.grow(1);
    assert.equal(host.font_resource_read_bytes(...args, 32, 3), 0);
    assert.deepEqual([...new Uint8Array(memory.buffer, 31, 5)], [0, 0, 255, 7, 0]);
});

test("invalid UTF-8, invalid ranges and VFS failures preserve the destination", () => {
    const vfs = new VFS();
    const memory = new Uint8Array(64).fill(0xff);
    memory.set(encoded, 1);
    const before = memory.slice();
    const host = guiFontResourceImports(
        (ptr, len) => ptr === 63 ? -1 : memory.subarray(ptr, ptr + len),
        (name, policy) => readGuiFontResourceBinaryFromVfs(vfs, name, policy),
    );
    assert.equal(host.font_resource_byte_len(0, 1, 1), -2);
    assert.equal(host.font_resource_byte_len(63, 1, 1), -2);
    assert.equal(host.font_resource_byte_len(60, 5, 1), -2);
    assert.equal(host.font_resource_byte_len(...args), -3);
    vfs.writeFile("/" + path, "text");
    assert.equal(host.font_resource_read_bytes(...args, 32, 4), -4);
    vfs.writeFile("/" + path, Uint8Array.of(1, 2, 3, 4));
    assert.equal(host.font_resource_byte_len(1, encoded.length, 0), -5);
    assert.equal(host.font_resource_byte_len(...args), 4);
    for (const [ptr, len] of [[32, 3], [32, 5], [-8, 4], [61, 4], [63, 4]]) {
        assert.equal(host.font_resource_read_bytes(...args, ptr, len), -7);
    }
    assert.deepEqual(memory, before);
});
