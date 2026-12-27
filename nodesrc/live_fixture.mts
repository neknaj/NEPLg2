import { strict as assert } from "node:assert";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { mkdtempSync, readdirSync, renameSync, rmdirSync, unlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { type TestContext } from "node:test";

const cli = join(import.meta.dirname, "nepl.mts");

export function workspace(t: TestContext) {
    const cwd = mkdtempSync(join(tmpdir(), "nepl-live-"));
    const children = new Set<ReturnType<typeof spawn>>();
    t.after(async () => {
        for (const child of children) {
            if (child.exitCode !== null || child.signalCode !== null) continue;
            const closed = once(child, "close");
            child.kill();
            await closed;
        }
        for (const file of readdirSync(cwd)) unlinkSync(join(cwd, file));
        rmdirSync(cwd);
    });
    function child(...args: string[]) {
        const processHandle = spawn(process.execPath, [cli, ...args], {
            cwd, stdio: ["pipe", "pipe", "pipe"], windowsHide: true,
        });
        children.add(processHandle);
        const stdout: string[] = [], stderr: string[] = [];
        const closed = once(processHandle, "close").then(([code]) => {
            children.delete(processHandle);
            return code;
        });
        const listeners = new Set<() => void>();
        for (const [input, lines] of [[processHandle.stdout, stdout], [processHandle.stderr, stderr]] as const) {
            createInterface({ input }).on("line", line => {
                lines.push(line);
                for (const notify of listeners) notify();
            });
        }
        function wait(lines: string[], pattern: RegExp) {
            return new Promise<string>((resolve, reject) => {
                const fail = () => {
                    if (!listeners.has(check)) return;
                    listeners.delete(check);
                    clearTimeout(timer);
                    reject(new Error(`Waiting for ${pattern} in ${args.join(" ")}\n${stdout.join("\n")}\n${stderr.join("\n")}`));
                };
                const timer = setTimeout(fail, 90000);
                const check = () => {
                    const index = lines.findIndex(line => pattern.test(line));
                    if (index === -1) return;
                    listeners.delete(check);
                    clearTimeout(timer);
                    resolve(lines.splice(index, 1)[0]);
                };
                listeners.add(check);
                void closed.then(fail);
                check();
            });
        }
        return {
            stdout, stderr, closed,
            output: (pattern: RegExp) => wait(stdout, pattern),
            log: (pattern: RegExp) => wait(stderr, pattern),
            async frame(expected: number) {
                processHandle.stdin.write("run\n");
                const line = await wait(stdout, /^-?\d+$/);
                assert.equal(Number(line), expected);
            },
            quit() { processHandle.stdin.end("quit\n"); },
        };
    }
    return {
        child,
        write(path: string, text: string | Uint8Array) { writeFileSync(join(cwd, path), text); },
        erase(path: string) { unlinkSync(join(cwd, path)); },
        replace(path: string, text: string) {
            writeFileSync(join(cwd, "saving"), text);
            renameSync(join(cwd, "saving"), join(cwd, path));
        },
    };
}

export function update(expression: string) {
    return `#entry update
#target core
#import "core/math/i32" as *
fn update %fn i32 i32 \\x: ${expression}
`;
}
