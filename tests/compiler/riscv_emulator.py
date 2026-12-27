"""NEPL の生成した RV32、RV64 の命令列を実行し、参照実行器と照合する。"""

import struct
import sys

from unicorn import (
    UC_ARCH_RISCV, UC_ERR_INSN_INVALID, UC_HOOK_CODE, UC_HOOK_MEM_READ, UC_HOOK_MEM_WRITE,
    UC_MEM_WRITE, UC_MODE_RISCV32, UC_MODE_RISCV64, UC_PROT_EXEC, UC_PROT_READ, UC_PROT_WRITE,
    Uc, UcError,
)
from unicorn.riscv_const import (
    UC_RISCV_REG_A0, UC_RISCV_REG_A1, UC_RISCV_REG_A2, UC_RISCV_REG_A3,
    UC_RISCV_REG_GP, UC_RISCV_REG_PC, UC_RISCV_REG_RA, UC_RISCV_REG_SP,
    UC_RISCV_REG_S0, UC_RISCV_REG_S1, UC_RISCV_REG_S2, UC_RISCV_REG_S3, UC_RISCV_REG_S4,
    UC_RISCV_REG_S5, UC_RISCV_REG_S6, UC_RISCV_REG_S7, UC_RISCV_REG_S8, UC_RISCV_REG_S9,
    UC_RISCV_REG_S10, UC_RISCV_REG_S11, UC_RISCV_REG_T0, UC_RISCV_REG_T1, UC_RISCV_REG_T2,
    UC_RISCV_REG_T3, UC_RISCV_REG_T4, UC_RISCV_REG_TP,
)

PAGE = 4096
SAVED = (
    UC_RISCV_REG_GP, UC_RISCV_REG_TP, UC_RISCV_REG_S0, UC_RISCV_REG_S1, UC_RISCV_REG_S2,
    UC_RISCV_REG_S3, UC_RISCV_REG_S4, UC_RISCV_REG_S5, UC_RISCV_REG_S6, UC_RISCV_REG_S7,
    UC_RISCV_REG_S8, UC_RISCV_REG_S9, UC_RISCV_REG_S10, UC_RISCV_REG_S11,
)
SCRATCH = (UC_RISCV_REG_T0, UC_RISCV_REG_T1, UC_RISCV_REG_T2, UC_RISCV_REG_T3, UC_RISCV_REG_T4)
# 命令列の長さ、フレーム長、引数、戻り値、停止理由。続く命令列はそのまま配置する。
HEADER = struct.Struct("<IIiiI")


def require(ok, message):
    if not ok:
        raise AssertionError(message)


def execute(width, code, entry, top, frame, argument, result, trap):
    """コード領域に読み出しと実行、スタックに読み書きだけを許可する。"""
    cpu = Uc(UC_ARCH_RISCV, UC_MODE_RISCV32 if width == 32 else UC_MODE_RISCV64)
    mask = (1 << width) - 1
    end = entry + len(code)
    stop = end + 4
    base = entry & -PAGE
    cpu.mem_map(base, (stop + 4 - base + PAGE - 1) & -PAGE, UC_PROT_READ | UC_PROT_EXEC)
    cpu.mem_write(entry, code)
    if frame:
        reserved = (frame + PAGE - 1) & -PAGE
        cpu.mem_map(top - reserved, reserved, UC_PROT_READ | UC_PROT_WRITE)
    cpu.reg_write(UC_RISCV_REG_SP, top)
    cpu.reg_write(UC_RISCV_REG_RA, stop)
    arguments = (argument,) if isinstance(argument, int) else argument
    require(len(arguments) <= 4, "引数が 4 個を超えた")
    registers = (UC_RISCV_REG_A0, UC_RISCV_REG_A1, UC_RISCV_REG_A2, UC_RISCV_REG_A3)
    for reg, value in zip(registers, arguments):
        cpu.reg_write(reg, value & mask)
    for i, reg in enumerate((*SCRATCH, *SAVED)):
        cpu.reg_write(reg, (0x87654321A500F001 + 0x1021 * i) & mask)
    initial = {reg: cpu.reg_read(reg) for reg in SAVED}
    bottom = top - frame
    lowest = top
    written = set()

    def step(machine, address, size, _):
        nonlocal lowest
        sp = machine.reg_read(UC_RISCV_REG_SP)
        require(size == 4 and address % 4 == 0, f"命令の長さまたは整列が不正 {address:#x}")
        require(entry <= address and address + size <= end, "関数外へ分岐した")
        require(bottom <= sp <= top and sp % 16 == 0, f"SP の範囲または整列が不正 {sp:#x}")
        lowest = min(lowest, sp)

    def access(machine, kind, address, size, value, _):
        sp = machine.reg_read(UC_RISCV_REG_SP)
        require(size == 4 and address % 4 == 0, "スタックのアクセス幅または整列が不正")
        require(bottom <= sp <= address and address + size <= top, f"スタック外を参照した {address:#x}")
        if kind == UC_MEM_WRITE:
            written.add(address)
        else:
            require(address in written, f"初期化前の値を読んだ {address:#x}")

    cpu.hook_add(UC_HOOK_CODE, step)
    cpu.hook_add(UC_HOOK_MEM_READ | UC_HOOK_MEM_WRITE, access)
    try:
        cpu.emu_start(entry, stop, count=len(code) // 4 + 1)
    except UcError as error:
        # Unicorn 2.1.4 では EBREAK が UC_ERR_INSN_INVALID になる。PC にある命令語も照合する。
        if error.errno != UC_ERR_INSN_INVALID or trap == 0:
            raise
        pc = cpu.reg_read(UC_RISCV_REG_PC)
        require(entry <= pc < end and pc % 4 == 0, "停止位置が命令列の範囲外にある")
        require(int.from_bytes(cpu.mem_read(pc, 4), "little") == 0x00100073, f"EBREAK 以外で停止した {pc:#x}")
        require(cpu.reg_read(UC_RISCV_REG_T2) == trap, "t2 の停止理由が異なる")
        require(cpu.reg_read(UC_RISCV_REG_SP) == bottom, "停止位置の SP が不正")
    else:
        require(trap == 0, "停止するはずの入力で正常復帰した")
        require(cpu.reg_read(UC_RISCV_REG_PC) == stop, "指定した復帰先に到達しなかった")
        require(cpu.reg_read(UC_RISCV_REG_SP) == top, "SP を復元しなかった")
        actual = cpu.reg_read(UC_RISCV_REG_A0)
        require(actual == (result & mask), f"符号拡張を含む戻り値が異なる {actual:#x} != {result & mask:#x}")
    require(lowest == bottom, f"測定したスタック使用量 {top - lowest} が宣言 {frame} と異なる")
    require(cpu.reg_read(UC_RISCV_REG_RA) == stop, "ra が変わった")
    require(initial == {reg: cpu.reg_read(reg) for reg in SAVED}, "gp、tp、s0～s11 が変わった")


def main():
    """同じ命令を二つの位置で実行する。RV64 の 2 回目はコードとスタックを 4 GiB より上に置く。"""
    width = int(sys.argv[1])
    require(width in (32, 64), "RV32 または RV64 を指定する")
    high = (1 << 32) if width == 64 else 0
    placements = ((0x10000000, 0x20010000), (high + 0x10012004, high + 0x20020000))
    stream = sys.stdin.buffer
    runs = 0
    while head := stream.read(HEADER.size):
        length, frame, argument, result, trap = HEADER.unpack(head)
        require(0 < length <= 65536 and length % 4 == 0, "コード長が不正")
        require(0 <= frame <= 65536 and frame % 16 == 0, "スタック長が不正")
        require(trap in (0, 1, 2), "未知の停止理由")
        code = stream.read(length)
        require(len(code) == length and code.endswith(b"\x67\x80\x00\x00"), "末尾に RET がない")
        for entry, top in placements:
            try:
                execute(width, code, entry, top, frame, argument, result, trap)
            except (AssertionError, UcError) as error:
                raise AssertionError(
                    f"RV{width} 例 {runs // 2} 先頭 {entry:#x} 入力 {argument} 命令列 {code[:96].hex()}"
                ) from error
            runs += 1
    require(runs > 0, "検査対象がない")
    print(runs)


if __name__ == "__main__":
    main()
