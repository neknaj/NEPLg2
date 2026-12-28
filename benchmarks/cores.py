"""Windows で実際のコア構成を確認し、コンパイルの並列度を比較する。"""
import argparse
import ctypes
from ctypes import wintypes
from datetime import datetime, timezone
import json
import os
from pathlib import Path
from concurrent.futures import ThreadPoolExecutor
import statistics
import struct
import subprocess
import time

ROOT = Path(__file__).resolve().parents[1]

def cores():
    kernel = ctypes.WinDLL("kernel32", use_last_error=True)
    query = kernel.GetLogicalProcessorInformationEx
    query.argtypes = [wintypes.DWORD, ctypes.c_void_p, ctypes.POINTER(wintypes.DWORD)]
    query.restype = wintypes.BOOL
    size = wintypes.DWORD()
    if query(0, None, ctypes.byref(size)) or ctypes.get_last_error() != 122:
        raise ctypes.WinError(ctypes.get_last_error())
    data = ctypes.create_string_buffer(size.value)
    if not query(0, data, ctypes.byref(size)):
        raise ctypes.WinError(ctypes.get_last_error())
    offset, result = 0, []
    while offset < size.value:
        kind, length, flags, efficiency = struct.unpack_from("<IIBB", data, offset)
        if kind != 0 or length < 48 or offset + length > size.value:
            raise ValueError("expected a 64-bit PROCESSOR_RELATIONSHIP record")
        groups, mask, group = struct.unpack_from("<HQH", data, offset + 30)
        if groups != 1 or group != 0:
            raise ValueError("only one CPU group is supported")
        result.append((mask, efficiency))
        offset += length
    return result

def affinity():
    kernel = ctypes.WinDLL("kernel32", use_last_error=True)
    current, system = ctypes.c_size_t(), ctypes.c_size_t()
    if not kernel.GetProcessAffinityMask(wintypes.HANDLE(-1), ctypes.byref(current), ctypes.byref(system)):
        raise ctypes.WinError(ctypes.get_last_error())
    return current.value


def select(mask):
    kernel = ctypes.WinDLL("kernel32", use_last_error=True)
    if not kernel.SetProcessAffinityMask(wintypes.HANDLE(-1), ctypes.c_size_t(mask)):
        raise ctypes.WinError(ctypes.get_last_error())
    if affinity() != mask:
        raise RuntimeError("CPU affinity mismatch")


def topology(single, multiple):
    physical = [(m, c) for m, c in cores() if multiple & m]
    if single <= 0 or single.bit_count() != 1 or not (multiple & single):
        raise ValueError("the baseline must select one of the logical CPUs used for the comparison")
    if not 2 <= len(physical) <= 4 or len({c for _, c in physical}) != 1:
        raise ValueError("select 2 to 4 physical cores with the same efficiency class")
    if len(physical) != multiple.bit_count():
        raise ValueError("use exactly one logical CPU per physical core")
    if (multiple & affinity()) != multiple:
        raise ValueError("the parent process restricts the requested affinity")
    return [{"mask": hex(m), "class": c} for m, c in physical]


def stamp():
    return datetime.now(timezone.utc).isoformat(timespec="milliseconds")


def command(args):
    return subprocess.run(args, capture_output=True, check=True, cwd=ROOT,
                          creationflags=subprocess.CREATE_NO_WINDOW).stdout


def save(path, data):
    path.write_text(json.dumps(data, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")


def cycle(items, index):
    n = max(index, 0) % len(items)
    return items[n:] + items[:n]


def sessions(args, report):
    """同じソースを使い、初回、編集、反復を生成物の実行と区別する。"""
    builds = [("session", args.web), ("cli", args.cli)]
    if args.base_web and args.base_cli:
        builds += [("session", args.base_web), ("cli", args.base_cli)]
    samples = []
    output = args.output / "session.json"
    for r in range(-1, args.rounds):
        for k in cycle([0, 1], r):
            mask = [args.single, args.multiple][k]
            select(mask)
            for index in cycle(list(range(len(builds))), r + k):
                mode, compiler = builds[index]
                label = ("base-" if index >= 2 else "") + mode
                cmd = ["node", "nodesrc/measure_compile_loop.cts", mode,
                       str(compiler.resolve()), "bundled", "sample"]
                trial = json.loads(command(cmd))
                if [step["phase"] for step in trial["runs"]] != ["first", "edit", "repeat"]:
                    raise ValueError("missing compilation phase")
                trial["compiler"] = Path(trial["compiler"]).name
                samples.append({"build": label, "round": r, "mask": hex(mask), "trial": trial})
                print(r, hex(mask), label, *(round(step["ms"], 2) for step in trial["runs"]), flush=True)
        save(output, dict(report, end=stamp(), samples=samples))
    for mask in (args.single, args.multiple):
        for label in dict.fromkeys(s["build"] for s in samples):
            trials = [s["trial"] for s in samples if s["mask"] == hex(mask) and
                      s["build"] == label and s["round"] >= 0]
            print("median", hex(mask), label,
                  *(round(statistics.median(t["runs"][i]["ms"] for t in trials), 2) for i in range(3)))


def build(plan):
    for argv in plan["commands"]:
        command(argv)


def batch(args, report):
    """単一ジョブの待ち時間と、四つの独立したジョブの完了時間を個別に測定する。"""
    jobs = ["hello", "fib", "f7", "f10"]
    manifest = args.output / "commands.json"
    env = dict(os.environ, NEPL_BENCH_PLAN=str(manifest), NEPL_CLI=str(args.cli.resolve()))
    if args.llvm_windows:
        env["NEPL_BENCH_WINDOWS"] = "1"
    subprocess.run(["node", "benchmarks/stdio/run.mts", str(args.output), *jobs], cwd=ROOT,
                   check=True, env=env, creationflags=subprocess.CREATE_NO_WINDOW)
    plan = json.loads(manifest.read_text(encoding="utf-8"))
    names = [p["name"] for p in plan["work"][0]["plans"]]
    if args.names:
        if len(set(args.names)) != len(args.names) or not set(args.names) <= set(names):
            raise ValueError("unknown or duplicate compiler")
        names = args.names
    multi = {2: "two", 3: "three", 4: "four"}[len(report["physical"])]
    modes = [("one", args.single, False), (multi, args.multiple, False),
             ("batch-one", args.single, False), ("batch-" + multi, args.multiple, True)]
    # 処理系の固有番号で条件の順をずらす。各処理系で 4 回の反復中に各条件が一度ずつ先頭になる。
    indexed_names = list(enumerate(names))
    samples, products = [], {}
    output = args.output / "batch.json"
    report.update(versions=plan["versions"], inputs=jobs, start=stamp())
    with ThreadPoolExecutor(max_workers=len(jobs)) as pool:
        for r in range(-1, args.rounds):
            for i, name in cycle(indexed_names, r):
                programs = [next(p for p in job["plans"] if p["name"] == name) for job in plan["work"]]
                for mode, mask, parallel in cycle(modes, r + i):
                    tests = programs if mode.startswith("batch-") else programs[:1]
                    select(mask)
                    for p in tests:
                        Path(p["product"]).unlink(missing_ok=True)
                    start = time.perf_counter_ns()
                    if parallel:
                        list(pool.map(build, tests))
                    else:
                        for p in tests:
                            build(p)
                    elapsed = (time.perf_counter_ns() - start) / 1e6
                    for p in tests:
                        file = Path(p["product"])
                        if file.stat().st_size == 0:
                            raise ValueError("empty build product")
                        if file.suffix == ".wasm":
                            current = file.read_bytes()
                            if products.setdefault(file, current) != current:
                                raise ValueError("Wasm bytes differ between builds")
                    samples.append(dict(name=name, mode=mode, mask=hex(mask), round=r, ms=elapsed))
                print(r, name, *(round(s["ms"], 2) for s in samples[-4:]), flush=True)
            save(output, dict(report, end=stamp(), samples=samples))
    for name in names:
        print("median", name, *(round(statistics.median(
            s["ms"] for s in samples if s["name"] == name and s["mode"] == mode and s["round"] >= 0
        ), 2) for mode, _, _ in modes))
    for job in plan["work"]:
        for p in job["plans"]:
            if p["name"] not in names:
                continue
            stdout = command(p["run"]).replace(b"\r\n", b"\n")
            if stdout.decode("utf-8") != job["expected"]:
                raise ValueError("wrong output for " + job["suite"] + " / " + p["name"])
            if p["name"] in {"js", "py"}:
                argv = p["commands"][0]
                run = argv + ["run"] if p["name"] == "js" else [argv[0], "-X", "utf8", p["product"]]
                if command(run).replace(b"\r\n", b"\n") != stdout:
                    raise ValueError("invalid cached output")
    save(output, dict(report, end=stamp(), samples=samples, verified=True))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=("session", "batch"))
    parser.add_argument("output", type=Path)
    parser.add_argument("--single", type=lambda value: int(value, 0), required=True)
    parser.add_argument("--multiple", type=lambda value: int(value, 0), required=True)
    parser.add_argument("--rounds", type=int, default=4)
    parser.add_argument("--cli", type=Path, default=ROOT / "target/release/nepl-cli.exe")
    parser.add_argument("--web", type=Path, default=ROOT / "dist")
    parser.add_argument("--base-web", type=Path)
    parser.add_argument("--base-cli", type=Path)
    parser.add_argument("--names", nargs="+")
    parser.add_argument("--llvm-windows", action="store_true")
    args = parser.parse_args()
    if os.name != "nt" or struct.calcsize("P") != 8:
        parser.error("64-bit Windows required")
    if args.rounds <= 0 or bool(args.base_cli) != bool(args.base_web):
        parser.error("use positive rounds and supply both baseline paths together")
    physical = topology(args.single, args.multiple)
    args.output = args.output.resolve()
    args.output.mkdir(parents=True, exist_ok=True)
    report = dict(start=stamp(), rounds=args.rounds, single=hex(args.single),
                  multiple=hex(args.multiple), physical=physical)
    original = affinity()
    try:
        (sessions if args.mode == "session" else batch)(args, report)
    finally:
        select(original)


if __name__ == "__main__":
    main()
