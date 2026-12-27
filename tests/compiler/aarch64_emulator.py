"""AAPCS64 の引数と復帰先を用意し、NEPL が生成した A64 命令列を検査する。"""

import struct
import sys

from unicorn import (
    UC_ARCH_ARM64, UC_HOOK_CODE, UC_HOOK_INTR, UC_HOOK_MEM_READ, UC_HOOK_MEM_WRITE,
    UC_MEM_WRITE, UC_MODE_ARM, UC_PROT_EXEC, UC_PROT_READ, UC_PROT_WRITE, Uc, UcError,
)
import unicorn.arm64_const as reg

PAGE = 4096
HEADER = struct.Struct("<IIiiI")
SAVED = (
    *(getattr(reg, f"UC_ARM64_REG_X{i}") for i in range(18, 30)),
    *(getattr(reg, f"UC_ARM64_REG_D{i}") for i in range(8, 16)),
)


def require(ok, message):
    if not ok:
        raise AssertionError(message)


def execute(code, entry, top, frame, argument, result, trap):
    """W0 に引数、X30 に復帰先、SP に 16 バイト境界のスタック先頭を置く。"""
    cpu = Uc(UC_ARCH_ARM64, UC_MODE_ARM)
    end = entry + len(code)
    stop = end + 4
    base = entry & -PAGE
    cpu.mem_map(base, (stop + 4 - base + PAGE - 1) & -PAGE, UC_PROT_READ | UC_PROT_EXEC)
    cpu.mem_write(entry, code)
    if frame:
        reserved = (frame + PAGE - 1) & -PAGE
        cpu.mem_map(top - reserved, reserved, UC_PROT_READ | UC_PROT_WRITE)
    cpu.reg_write(reg.UC_ARM64_REG_SP, top)
    cpu.reg_write(reg.UC_ARM64_REG_LR, stop)
    scratch = (reg.UC_ARM64_REG_X1, reg.UC_ARM64_REG_X2, reg.UC_ARM64_REG_X3, reg.UC_ARM64_REG_X4)
    for i, register in enumerate((*scratch, *SAVED)):
        cpu.reg_write(register, 0x87654321A500F001 + 0x1021 * i)
    arguments = (argument,) if isinstance(argument, int) else argument
    require(len(arguments) <= 4, "引数が 4 個を超えた")
    for register, value in zip((reg.UC_ARM64_REG_X0, *scratch[:3]), arguments):
        cpu.reg_write(register, 0xA55A123400000000 | (value & 0xFFFFFFFF))
    initial = {r: cpu.reg_read(r) for r in SAVED}
    bottom = top - frame
    lowest = top
    written = set()
    probes = []
    stops = []

    def step(machine, address, size, _):
        nonlocal lowest
        sp = machine.reg_read(reg.UC_ARM64_REG_SP)
        require(size == 4 and address % 4 == 0, f"命令の長さまたは整列が不正 {address:#x}")
        require(entry <= address and address + size <= end, "関数外へ分岐した")
        require(bottom <= sp <= top and sp % 16 == 0, f"SP の範囲または整列が不正 {sp:#x}")
        require(sp >= lowest - PAGE, "1 回のスタック確保で 4096 バイトを超えた")
        lowest = min(lowest, sp)

    def access(machine, kind, address, size, value, _):
        sp = machine.reg_read(reg.UC_ARM64_REG_SP)
        require(size == 4 and address % 4 == 0, "スタックのアクセス幅または整列が不正")
        require(bottom <= sp <= address and address + size <= top, f"スタック外を参照した {address:#x}")
        if sp != bottom:
            require(kind == UC_MEM_WRITE and address == sp and value == 0, "途中の区間への書き込みが不正")
            probes.append(top - sp)
        elif kind == UC_MEM_WRITE:
            written.add(address)
        else:
            require(address in written, f"初期化前の値を読んだ {address:#x}")

    def interrupt(machine, number, _):
        pc = machine.reg_read(reg.UC_ARM64_REG_PC)
        require(entry <= pc < end and pc % 4 == 0, "停止位置が命令列の範囲外にある")
        actual = int.from_bytes(machine.mem_read(pc, 4), "little")
        require(number == 7 and actual in (0xD4200020, 0xD4200040), f"想定外の停止 {number} {pc:#x} {actual:#x}")
        stops.append((actual >> 5) & 0xFFFF)
        machine.emu_stop()

    cpu.hook_add(UC_HOOK_CODE, step)
    cpu.hook_add(UC_HOOK_MEM_READ | UC_HOOK_MEM_WRITE, access)
    cpu.hook_add(UC_HOOK_INTR, interrupt)
    cpu.emu_start(entry, stop, count=len(code) // 4 + 1)
    require(stops == ([trap] if trap else []), f"停止理由が異なる {stops} != {trap}")
    if trap:
        require(cpu.reg_read(reg.UC_ARM64_REG_SP) == bottom, "停止位置の SP が不正")
    else:
        require(cpu.reg_read(reg.UC_ARM64_REG_PC) == stop, "指定した復帰先に到達しなかった")
        require(cpu.reg_read(reg.UC_ARM64_REG_SP) == top, "SP を復元しなかった")
        actual = cpu.reg_read(reg.UC_ARM64_REG_W0)
        require(actual == (result & 0xFFFFFFFF), f"W0 の値が異なる {actual:#x} != {result & 0xFFFFFFFF:#x}")
    require(lowest == bottom, f"測定したスタック使用量 {top - lowest} が宣言 {frame} と異なる")
    require(probes == list(range(PAGE, frame, PAGE)), f"スタック確保中の書き込み位置が不正 {probes}")
    require(cpu.reg_read(reg.UC_ARM64_REG_LR) == stop, "LR が変わった")
    require(initial == {r: cpu.reg_read(r) for r in SAVED}, "X18～X29 または D8～D15 が変わった")


def main():
    """同一の命令列を異なる位置で実行する。2 回目はコードとスタックを 4 GiB より上に置く。"""
    placements = ((0x10000000, 0x20010000), (0x110012004, 0x120020000))
    stream = sys.stdin.buffer
    runs = 0
    while head := stream.read(HEADER.size):
        length, frame, argument, result, trap = HEADER.unpack(head)
        require(0 < length <= 65536 and length % 4 == 0, "コード長が不正")
        require(0 <= frame <= 65536 and frame % 16 == 0, "スタック長が不正")
        require(trap in (0, 1, 2), "未知の停止理由")
        code = stream.read(length)
        require(len(code) == length and code.endswith(b"\xc0\x03\x5f\xd6"), "末尾に RET がない")
        for entry, top in placements:
            try:
                execute(code, entry, top, frame, argument, result, trap)
            except (AssertionError, UcError) as error:
                raise AssertionError(
                    f"例 {runs // 2} 先頭 {entry:#x} 入力 {argument} 命令列 {code[:96].hex()}"
                ) from error
            runs += 1
    require(runs > 0, "検査対象がない")
    print(runs)


if __name__ == "__main__":
    main()
