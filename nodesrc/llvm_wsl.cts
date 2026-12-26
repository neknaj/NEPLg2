// Windows の Clang で生成した Linux x86-64 のオブジェクトを WSL でリンクして実行する。
const fs: typeof import("node:fs") = require("node:fs");
const path: typeof import("node:path") = require("node:path");

interface Result {
    code: number | null;
    posixStatus?: boolean;
    signal: string | null;
    stdout: string;
    stderr: string;
    launchError?: string;
    timeout?: { after_ms: number; elapsed_ms: number; command: string[] };
}

type Run = (cmd: string, args: string[], options: {
    env?: NodeJS.ProcessEnv;
    cwd?: string;
    stdinText?: string;
    timeoutMs?: number;
}) => Promise<Result>;

// wsl.exe の終了コードだけでは exit(132) と SIGILL を区別できない。
// Linux の親プロセスが子の終了状態を取得し、標準入出力から分離して保存する。
const supervise = String.raw`
import json, resource, signal, subprocess, sys
resource.setrlimit(resource.RLIMIT_CORE, (0, 0))
exe = subprocess.check_output(['wslpath', '-a', '-u', sys.argv[1]], text=True).rstrip('\n')
try:
    rc = subprocess.run([exe, *sys.argv[3:]], timeout=int(sys.argv[2]) / 1000).returncode
    status = {'code': rc, 'signal': None} if rc >= 0 else {'code': None, 'signal': signal.Signals(-rc).name}
except subprocess.TimeoutExpired:
    status = {'timeout': True}
with open(exe + '.exit.json', 'w', encoding='utf-8') as out:
    json.dump(status, out)
`;

function wslTarget(distro: string, run: Run) {
    const wsl = (cmd: string, args: string[]) => ['--distribution', distro, '--exec', cmd, ...args];
    const env = { ...process.env, WSL_UTF8: '1' };
    return {
        async link(clang: string, ll: string, exe: string, optimization = "-O0", recordReturn = false): Promise<Result> {
            const cwd = path.dirname(exe);
            const object = path.basename(exe) + '.o';
            const build = await run(clang, [
                '--target=x86_64-unknown-linux-gnu', '-Wno-override-module', optimization, '-c', ll, '-o', object,
            ], { cwd });
            if (build.code !== 0) return build;
            const observer = 'llvm_test_main.c';
            if (recordReturn) fs.copyFileSync(path.join(__dirname, observer), path.join(cwd, observer));
            const link = await run('wsl.exe', wsl('cc', [
                '-no-pie', object, ...(recordReturn ? [observer] : []), '-o', path.basename(exe), '-lm',
            ]), { cwd, env });
            if (link.code !== 0 && /Wsl\//i.test(link.stdout + link.stderr)) {
                link.launchError = 'WSL could not start the linker';
            }
            return link;
        },

        async execute(exe: string, args: string[], stdinText: string, timeoutMs: number): Promise<Result> {
            const started = Date.now();
            const command = wsl('python3', ['-c', supervise, exe, String(timeoutMs), ...args]);
            const result = await run('wsl.exe', command, { env, stdinText, timeoutMs: timeoutMs + 3000 });
            const failure = (reason: string) => ({
                ...result,
                code: -1,
                signal: null,
                launchError: [reason, result.stderr, result.stdout].filter(Boolean).join('\n').trim(),
                stdout: '',
                stderr: [result.stderr, result.stdout].filter(Boolean).join('\n'),
            });
            if (result.timeout) return result;
            if (result.code !== 0) return failure('WSL failed to launch the Linux program');
            try {
                const status = JSON.parse(fs.readFileSync(exe + '.exit.json', 'utf8'));
                if (status.timeout === true) {
                    return {
                        ...result, code: -1, signal: 'SIGKILL',
                        timeout: { after_ms: timeoutMs, elapsed_ms: Date.now() - started, command: [exe, ...args] },
                    };
                }
                if (Number.isInteger(status.code) && status.code >= 0 && status.code <= 255 && status.signal === null) {
                    return { ...result, code: status.code, signal: null, posixStatus: true };
                }
                if (status.code === null && typeof status.signal === 'string' && status.signal.startsWith('SIG')) {
                    return { ...result, code: null, signal: status.signal };
                }
                return failure('invalid Linux process status');
            } catch (error) {
                return failure('cannot read Linux process status: ' + String(error));
            }
        },
    };
}

module.exports = { wslTarget };
