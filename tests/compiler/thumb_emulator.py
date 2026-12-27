"""NEPL で生成した Thumb 関数を Cortex-M33 で実行し、参照実行器と照合する。"""

import struct
import sys

from unicorn import (
    UC_ARCH_ARM, UC_ERR_INSN_INVALID, UC_HOOK_CODE, UC_HOOK_MEM_READ, UC_HOOK_MEM_WRITE,
    UC_MEM_WRITE, UC_MODE_MCLASS, UC_MODE_THUMB, UC_PROT_EXEC, UC_PROT_READ, UC_PROT_WRITE,
    Uc, UcError,
)
from unicorn.arm_const import (
    UC_ARM_REG_LR, UC_ARM_REG_PC, UC_ARM_REG_R0, UC_ARM_REG_R1, UC_ARM_REG_R2,
    UC_ARM_REG_R3, UC_ARM_REG_R4, UC_ARM_REG_R5, UC_ARM_REG_R6, UC_ARM_REG_R7,
    UC_ARM_REG_R8, UC_ARM_REG_R9, UC_ARM_REG_R10, UC_ARM_REG_R11, UC_ARM_REG_SP,
    UC_CPU_ARM_CORTEX_M33,
)

PAGE = 4096
TOP = 0x20001000
SAVED = (UC_ARM_REG_R4, UC_ARM_REG_R5, UC_ARM_REG_R6, UC_ARM_REG_R7,
         UC_ARM_REG_R8, UC_ARM_REG_R9, UC_ARM_REG_R10, UC_ARM_REG_R11)
# コード長、スタック長、入力、参照実行器の戻り値、停止理由。後続するコードはそのまま配置する。
HEADER = struct.Struct("<IIiiI")


def require(ok, message):
    if not ok:
        raise AssertionError(message)


def execute(code, entry, frame, argument, result, trap):
    """コードは読み出しと実行、スタックは読み書きだけを許可する。"""
    cpu = Uc(UC_ARCH_ARM, UC_MODE_THUMB | UC_MODE_MCLASS)
    cpu.ctl_set_cpu_model(UC_CPU_ARM_CORTEX_M33)
    end = entry + len(code)
    stop = end + 4
    base = entry & -PAGE
    cpu.mem_map(base, (stop + 2 - base + PAGE - 1) & -PAGE, UC_PROT_READ | UC_PROT_EXEC)
    cpu.mem_write(entry, code)
    cpu.mem_map(TOP - PAGE, PAGE, UC_PROT_READ | UC_PROT_WRITE)
    cpu.reg_write(UC_ARM_REG_SP, TOP)
    cpu.reg_write(UC_ARM_REG_LR, stop | 1)
    for i, reg in enumerate((UC_ARM_REG_R1, UC_ARM_REG_R2, UC_ARM_REG_R3, *SAVED)):
        cpu.reg_write(reg, 0xA500F001 + 0x1021 * i)
    arguments = (argument,) if isinstance(argument, int) else argument
    require(len(arguments) <= 4, "引数が 4 個を超えた")
    for reg, value in zip((UC_ARM_REG_R0, UC_ARM_REG_R1, UC_ARM_REG_R2, UC_ARM_REG_R3), arguments):
        cpu.reg_write(reg, value & 0xFFFFFFFF)
    initial = {reg: cpu.reg_read(reg) for reg in SAVED}

    bottom = TOP - frame
    lowest = TOP
    written = set()

    def step(machine, address, size, _):
        nonlocal lowest
        sp = machine.reg_read(UC_ARM_REG_SP)
        require(entry <= address and address + size <= end, "関数外へ分岐した")
        require(bottom <= sp <= TOP and sp % 8 == 0, f"SP の範囲または整列が不正 {sp:#x}")
        lowest = min(lowest, sp)

    def access(machine, kind, address, size, value, _):
        sp = machine.reg_read(UC_ARM_REG_SP)
        require(size == 4 and address % 4 == 0, "スタックのアクセス幅または整列が不正")
        require(bottom <= sp <= address and address + size <= TOP, f"スタック外を参照した {address:#x}")
        if kind == UC_MEM_WRITE:
            written.add(address)
        else:
            require(address in written, f"初期化前の値を読んだ {address:#x}")

    cpu.hook_add(UC_HOOK_CODE, step)
    cpu.hook_add(UC_HOOK_MEM_READ | UC_HOOK_MEM_WRITE, access)
    try:
        cpu.emu_start(entry | 1, stop, count=len(code) // 2 + 1)
    except UcError as error:
        if error.errno != UC_ERR_INSN_INVALID or trap == 0:
            raise
        pc = cpu.reg_read(UC_ARM_REG_PC)
        actual = int.from_bytes(cpu.mem_read(pc, 2), "little")
        require(actual == (0xDE00 | trap), f"停止理由が異なる {pc:#x} {actual:#06x}")
        require(cpu.reg_read(UC_ARM_REG_SP) == bottom, "停止位置の SP が不正")
    else:
        require(trap == 0, "停止するはずの入力で正常復帰した")
        require(cpu.reg_read(UC_ARM_REG_PC) == stop, "指定した復帰先に到達しなかった")
        require(cpu.reg_read(UC_ARM_REG_SP) == TOP, "SP を復元しなかった")
        actual = cpu.reg_read(UC_ARM_REG_R0)
        require(actual == (result & 0xFFFFFFFF), f"戻り値が異なる {actual:#x} != {result & 0xFFFFFFFF:#x}")
    require(lowest == bottom, f"測定したスタック使用量 {TOP - lowest} が宣言 {frame} と異なる")
    require(cpu.reg_read(UC_ARM_REG_LR) == (stop | 1), "LR が変わった")
    require(initial == {reg: cpu.reg_read(reg) for reg in SAVED}, "r4～r11 が変わった")


def main():
    """同一の命令列を 4 バイト境界と、そこから 2 バイトずらした位置に置く。"""
    stream = sys.stdin.buffer
    runs = 0
    while head := stream.read(HEADER.size):
        length, frame, argument, result, trap = HEADER.unpack(head)
        require(0 < length <= 65536 and length % 2 == 0, "コード長が不正")
        require(0 <= frame <= PAGE and frame % 8 == 0, "スタック長が不正")
        require(trap in (0, 1, 2), "未知の停止理由")
        code = stream.read(length)
        require(len(code) == length and code.endswith(b"\x70\x47"), "末尾に BX LR がない")
        for entry in (0x10000000, 0x10012002):
            try:
                execute(code, entry, frame, argument, result, trap)
            except (AssertionError, UcError) as error:
                raise AssertionError(
                    f"例 {runs // 2} 先頭 {entry:#x} 入力 {argument} 命令列 {code[:96].hex()}"
                ) from error
            runs += 1
    require(runs > 0, "検査対象がない")
    print(runs)


if __name__ == "__main__":
    main()
