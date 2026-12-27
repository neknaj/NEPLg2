"""生成した一つの関数を Clang の C とリンクし、呼び出し側と呼び出される側の両方を検査する。"""

import os
from pathlib import Path
import shutil
import struct
import subprocess
import sys
import tempfile

from elftools.elf.elffile import ELFFile
from unicorn import (
    UC_ARCH_ARM, UC_ARCH_ARM64, UC_ARCH_RISCV, UC_ARCH_X86,
    UC_HOOK_CODE, UC_MODE_32, UC_MODE_64, UC_MODE_ARM, UC_MODE_MCLASS,
    UC_MODE_RISCV32, UC_MODE_RISCV64, UC_MODE_THUMB,
    UC_PROT_EXEC, UC_PROT_READ, UC_PROT_WRITE, Uc,
)
import unicorn.arm_const as arm
import unicorn.arm64_const as a64
import unicorn.riscv_const as rv
import unicorn.x86_const as x86

from aarch64_emulator import SAVED as AARCH64_SAVED
from riscv_emulator import SAVED as RISCV_SAVED
from thumb_emulator import SAVED as THUMB_SAVED
from x86_emulator import SAVED as X86_SAVED

TARGETS = {
    "i386": ["--target=i386-linux-gnu", "-march=i386"],
    "amd64": ["--target=x86_64-linux-gnu"],
    "thumb": ["--target=thumbv8m.main-none-eabi", "-mcpu=cortex-m33", "-mthumb", "-mfloat-abi=soft"],
    "aarch64": ["--target=aarch64-linux-gnu"],
    "rv32i": ["--target=riscv32-unknown-elf", "-march=rv32i", "-mabi=ilp32"],
    "rv32im": ["--target=riscv32-unknown-elf", "-march=rv32im", "-mabi=ilp32"],
    "rv64i": ["--target=riscv64-unknown-elf", "-march=rv64i", "-mabi=lp64"],
    "rv64im": ["--target=riscv64-unknown-elf", "-march=rv64im", "-mabi=lp64"],
}
PAGE = 4096
MASK32 = (1 << 32) - 1
MASK64 = (1 << 64) - 1
PAIR = struct.Struct("<ii")


def require(ok, message):
    if not ok:
        raise AssertionError(message)


def architecture(name):
    """CPU、引数、戻り値、SP、リンクレジスタ、保存レジスタ、スタック上の戻り先の幅を返す。"""
    if name in ("i386", "amd64"):
        narrow = name == "i386"
        cpu = Uc(UC_ARCH_X86, UC_MODE_32 if narrow else UC_MODE_64)
        abi = "I386SysV" if narrow else "AMD64SysV"
        saved = [getattr(x86, "UC_X86_REG_" + ident) for ident in X86_SAVED[abi]]
        sp = x86.UC_X86_REG_ESP if narrow else x86.UC_X86_REG_RSP
        argument = None if narrow else x86.UC_X86_REG_RDI
        return cpu, argument, x86.UC_X86_REG_EAX, sp, None, saved, 4 if narrow else 8
    if name == "thumb":
        cpu = Uc(UC_ARCH_ARM, UC_MODE_THUMB | UC_MODE_MCLASS)
        cpu.ctl_set_cpu_model(arm.UC_CPU_ARM_CORTEX_M33)
        return (cpu, arm.UC_ARM_REG_R0, arm.UC_ARM_REG_R0, arm.UC_ARM_REG_SP,
                arm.UC_ARM_REG_LR, THUMB_SAVED, 0)
    if name == "aarch64":
        return (Uc(UC_ARCH_ARM64, UC_MODE_ARM), a64.UC_ARM64_REG_X0, a64.UC_ARM64_REG_X0,
                a64.UC_ARM64_REG_SP, a64.UC_ARM64_REG_LR, AARCH64_SAVED, 0)
    mode = UC_MODE_RISCV32 if name.startswith("rv32") else UC_MODE_RISCV64
    return (Uc(UC_ARCH_RISCV, mode), rv.UC_RISCV_REG_A0, rv.UC_RISCV_REG_A0,
            rv.UC_RISCV_REG_SP, rv.UC_RISCV_REG_RA, RISCV_SAVED, 0)


def execute(name, base, code, caller, callee, argument, expected):
    """C の関数の先頭から開始し、生成した関数に入り、C に復帰して完了することを確認する。"""
    cpu, arg, result, sp, link, saved, word = architecture(name)
    thumb = name == "thumb"
    rv64 = name.startswith("rv64")
    mask = MASK64 if name in ("amd64", "aarch64") or rv64 else MASK32
    stop = base + PAGE - 16
    require(len(code) < stop - base, "検査対象の .text が 1 ページを超えた")
    cpu.mem_map(base, PAGE, UC_PROT_READ | UC_PROT_EXEC)
    cpu.mem_write(base, code)
    top = (0x100000000 if mask == MASK64 else 0) + 0x20010000
    cpu.mem_map(top - PAGE, 2 * PAGE, UC_PROT_READ | UC_PROT_WRITE)
    cpu.reg_write(sp, top - word)
    if word:
        cpu.mem_write(top - word, stop.to_bytes(word, "little"))
    else:
        cpu.reg_write(link, stop | int(thumb))
    if arg is None:
        cpu.mem_write(top, struct.pack("<i", argument))
    else:
        value = argument & mask if rv64 else ((argument & MASK32) | 0xA55A123400000000) & mask
        cpu.reg_write(arg, value)
    for i, register in enumerate(saved):
        cpu.reg_write(register, (0x87654321A500F001 + 0x1021 * i) & mask)

    def snapshot():
        return [cpu.reg_read(register) for register in saved]

    def returned():
        value = cpu.reg_read(result)
        require(value & MASK32 == expected & MASK32, f"戻り値が異なる {value:#x}")
        if rv64:
            require(value == expected & MASK64, "RV64 の戻り値が符号拡張されていない")

    original = snapshot()
    calls = []
    returns = []

    def step(machine, address, size, _):
        require(base <= address and address + size <= base + len(code), "実行位置が .text の外にある")
        stack = machine.reg_read(sp)
        if address == callee:
            require(not calls, "生成関数に複数回入った")
            require((stack + word) % (8 if thumb else 16) == 0, "呼び出し時の SP の整列が不正")
            value = int.from_bytes(machine.mem_read(stack + word, 4), "little") if arg is None else machine.reg_read(arg)
            require(value & MASK32 == argument & MASK32, "C から受け取った引数が異なる")
            if rv64:
                require(value == argument & MASK64, "RV64 の引数が符号拡張されていない")
            resume = int.from_bytes(machine.mem_read(stack, word), "little") if word else machine.reg_read(link)
            calls.append((resume & ~int(thumb), stack + word, snapshot()))
        elif calls and address == calls[0][0]:
            require(stack == calls[0][1], "C へ復帰したときに SP が異なる")
            require(snapshot() == calls[0][2], "生成関数が保存レジスタを変更した")
            returned()
            returns.append(address)

    cpu.hook_add(UC_HOOK_CODE, step)
    cpu.emu_start(caller, stop, count=512)
    pc = {"i386": x86.UC_X86_REG_EIP, "amd64": x86.UC_X86_REG_RIP,
          "thumb": arm.UC_ARM_REG_PC, "aarch64": a64.UC_ARM64_REG_PC}.get(name, rv.UC_RISCV_REG_PC)
    require(cpu.reg_read(pc) == stop, "指定した復帰先まで戻らなかった")
    require(len(calls) == len(returns) == 1, "呼び出しと復帰を一度ずつ観測できない")
    require(cpu.reg_read(sp) == top and snapshot() == original, "呼び出し元の SP または保存レジスタが異なる")
    returned()


def link_and_run(folder, name, clang, linker, obj, pairs):
    """対象ごとの通常の C 呼び出しを生成し、リンク後の .text を読み出す。"""
    (folder / "generated.o").write_bytes(obj)
    source = "extern int nepl_transform(int);\nint invoke(int x) { return nepl_transform(x); }\n"
    (folder / "call.c").write_text(source, encoding="utf-8", newline="\n")
    subprocess.run([clang, *TARGETS[name], "-std=c11", "-O2", "-Wall", "-Wextra", "-Werror",
                    "-ffreestanding", "-fno-pic", "-fno-stack-protector", "-fno-optimize-sibling-calls",
                    "-fno-asynchronous-unwind-tables", "-fno-unwind-tables", "-c", "call.c", "-o", "call.o"],
                   cwd=folder, check=True)
    runs = 0
    for base in (0x10000000, 0x10012000):
        subprocess.run([linker, "--fatal-warnings", "-e", "invoke", f"-Ttext={base:#x}",
                        "call.o", "generated.o", "-o", "linked.elf"], cwd=folder, check=True)
        with (folder / "linked.elf").open("rb") as stream:
            image = ELFFile(stream)
            section = image.get_section_by_name(".text")
            require(image.header.e_type == "ET_EXEC", "実行可能な ELF ではない")
            require(section.header.sh_addr == base and section.header.sh_flags == 6, "命令領域の配置が不正")
            symbols = image.get_section_by_name(".symtab")
            callee = symbols.get_symbol_by_name("nepl_transform")[0].entry.st_value
            caller = symbols.get_symbol_by_name("invoke")[0].entry.st_value
            require(image.header.e_entry == caller, "実行開始位置が C の関数ではない")
            if name == "thumb":
                require(callee & 1 and caller & 1, "Thumb のシンボルの最下位ビットが 0")
                callee &= ~1
            code = section.data()
        for argument, expected in pairs:
            try:
                execute(name, base, code, caller, callee, argument, expected)
            except Exception as error:
                raise AssertionError(f"{name} 基準 {base:#x} 入力 {argument} 戻り値 {expected}") from error
            runs += 1
    return runs


def main():
    """標準入力には機種名、オブジェクト、引数と参照値だけを受け取る。"""
    clang = shutil.which(os.environ.get("NEPL_CLANG", "clang"))
    linker = shutil.which(os.environ.get("NEPL_LD_LLD", "ld.lld.exe" if os.name == "nt" else "ld.lld"))
    require(clang and linker, "Clang と ld.lld が必要である")
    stream = sys.stdin.buffer
    header = struct.Struct("<8sII")
    seen = set()
    with tempfile.TemporaryDirectory(prefix="nepl-elf-") as folder:
        while record := stream.read(header.size):
            target, count, length = header.unpack(record)
            name = target.rstrip(b"\0").decode("ascii")
            require(name in TARGETS and name not in seen, f"機種名が不正 {name}")
            seen.add(name)
            require(0 < count <= 1000 and 0 < length <= 65536, "入力件数またはオブジェクトの長さが不正")
            obj = stream.read(length)
            pairs = [PAIR.unpack(stream.read(PAIR.size)) for _ in range(count)]
            runs = link_and_run(Path(folder), name, clang, linker, obj, pairs)
            print(name, runs)
    require(seen == set(TARGETS), "未検査の対象がある")


if __name__ == "__main__":
    main()
