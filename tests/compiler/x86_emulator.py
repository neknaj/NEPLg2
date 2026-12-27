"""共通 IR から生成した x86 の関数を三つの呼び出し規約で検査する。"""

import struct
import sys

from unicorn import (
    UC_ARCH_X86, UC_HOOK_CODE, UC_HOOK_INTR, UC_HOOK_MEM_READ, UC_HOOK_MEM_WRITE,
    UC_MEM_READ, UC_MEM_WRITE, UC_MODE_32, UC_MODE_64, UC_PROT_EXEC, UC_PROT_READ,
    UC_PROT_WRITE, Uc, UcError,
)
import unicorn.x86_const as reg

PAGE = 4096
HEADER = struct.Struct("<IIiiI")
SAVED = {
    "I386SysV": ("EBX", "EBP", "EDI", "ESI"),
    "AMD64SysV": ("RBX", "RBP", "R12", "R13", "R14", "R15"),
    "WindowsX64": ("RBX", "RBP", "R12", "R13", "R14", "R15", "RDI", "RSI",
                   *(f"XMM{i}" for i in range(6, 16))),
}


def require(ok, message):
    if not ok:
        raise AssertionError(message)


def execute(abi, code, entry, aligned, frame, argument, result, trap):
    """整列した呼び出し元のスタックに復帰先を積んだ直後から実行する。"""
    narrow = abi == "I386SysV"
    windows = abi == "WindowsX64"
    word = 4 if narrow else 8
    ip = reg.UC_X86_REG_EIP if narrow else reg.UC_X86_REG_RIP
    sp = reg.UC_X86_REG_ESP if narrow else reg.UC_X86_REG_RSP
    cpu = Uc(UC_ARCH_X86, UC_MODE_32 if narrow else UC_MODE_64)
    end = entry + len(code)
    stop = end + 7
    base = entry & -PAGE
    cpu.mem_map(base, (stop + PAGE - base) & -PAGE, UC_PROT_READ | UC_PROT_EXEC)
    cpu.mem_write(entry, code)
    top = aligned - word
    bottom = top - frame
    stack = bottom & -PAGE
    cpu.mem_map(stack, aligned + PAGE - stack, UC_PROT_READ | UC_PROT_WRITE)
    cpu.mem_write(top, stop.to_bytes(word, "little"))
    cpu.reg_write(sp, top)
    saved = [getattr(reg, "UC_X86_REG_" + name) for name in SAVED[abi]]
    for i, register in enumerate(saved):
        seed = 0x87654321A500F001 + 0x1021 * i
        if SAVED[abi][i].startswith("XMM"):
            seed |= (0xDEADBEEF12345678 + i) << 64
        cpu.reg_write(register, seed & 0xFFFFFFFF if narrow else seed)
    initial = {register: cpu.reg_read(register) for register in saved}
    cpu.reg_write(reg.UC_X86_REG_EAX, 0xABCD1234)
    cpu.reg_write(reg.UC_X86_REG_ECX, 0xABCD5678)
    cpu.reg_write(reg.UC_X86_REG_EDX, 0xABCD90AB)
    arguments = (argument,) if isinstance(argument, int) else argument
    require(len(arguments) <= 4, "引数が 4 個を超えた")
    if narrow:
        for index, value in enumerate(arguments):
            cpu.mem_write(aligned + index * 4, struct.pack("<i", value))
    else:
        names = ("RCX", "RDX", "R8", "R9") if windows else ("RDI", "RSI", "RDX", "RCX")
        for name, value in zip(names, arguments):
            cpu.reg_write(getattr(reg, "UC_X86_REG_" + name), 0xA55A123400000000 | (value & 0xFFFFFFFF))
    lowest = top
    written = set()
    probes = []
    faults = []

    def step(machine, address, size, _):
        nonlocal lowest
        current = machine.reg_read(sp)
        require(entry <= address and address + size <= end, f"関数外へ分岐した {address:#x}")
        require(bottom <= current <= top, f"SP がフレームの範囲外にある {current:#x}")
        require((current + word) % 16 == 0, f"呼び出し時の整列が崩れた {current:#x}")
        require(current >= lowest - PAGE, "1 回のスタック確保で 4096 バイトを超えた")
        lowest = min(lowest, current)

    def access(machine, kind, address, size, value, _):
        current = machine.reg_read(sp)
        if address == top:
            require(kind == UC_MEM_READ and size == word, "戻り先への不正なアクセス")
            require(machine.reg_read(ip) == end - 1 and current == top, "RET 以外で戻り先を読んだ")
            return
        require(size == 4 and address % 4 == 0, f"スロットの幅または整列が不正 {address:#x}")
        if narrow and aligned <= address < aligned + 4 * len(arguments):
            require(kind == UC_MEM_READ, "引数の格納位置を上書きした")
            return
        if windows:
            require(aligned <= address and address + size <= aligned + 32, f"ホーム領域の外を参照した {address:#x}")
        else:
            require(current <= address and address + size <= top, f"フレームの外を参照した {address:#x}")
            if current != bottom:
                require(kind == UC_MEM_WRITE and address == current, "スタック確保中の書き込み位置が不正")
                probes.append(top - current)
                return
        if kind == UC_MEM_WRITE:
            written.add(address)
        else:
            require(address in written, f"初期化前の値を読んだ {address:#x}")

    def interrupt(machine, number, _):
        address = machine.reg_read(ip)
        require(number == 0 and entry <= address <= end - 2, f"想定外の例外 {number}")
        require(machine.mem_read(address, 2) == b"\xf7\xf9", "IDIV ECX 以外で停止した")
        eax = machine.reg_read(reg.UC_X86_REG_EAX)
        ecx = machine.reg_read(reg.UC_X86_REG_ECX)
        edx = machine.reg_read(reg.UC_X86_REG_EDX)
        require(edx == (0xFFFFFFFF if eax >= 0x80000000 else 0), "EDX:EAX が符号拡張されていない")
        if ecx == 0:
            faults.append(1)
        else:
            require(eax == 0x80000000 and ecx == 0xFFFFFFFF, "商のあふれを起こさない入力で停止した")
            faults.append(2)
        machine.emu_stop()

    cpu.hook_add(UC_HOOK_CODE, step)
    cpu.hook_add(UC_HOOK_MEM_READ | UC_HOOK_MEM_WRITE, access)
    cpu.hook_add(UC_HOOK_INTR, interrupt)
    cpu.emu_start(entry, stop, count=len(code) + 1)
    require(faults == ([trap] if trap else []), f"停止理由が異なる {faults} != {trap}")
    if trap:
        require(cpu.reg_read(sp) == bottom, "例外発生時のスタック位置が不正")
    else:
        require(cpu.reg_read(ip) == stop, "指定した戻り先に到達しなかった")
        require(cpu.reg_read(sp) == aligned, "呼び出し元の SP を復元しなかった")
        actual = cpu.reg_read(reg.UC_X86_REG_EAX)
        require(actual == (result & 0xFFFFFFFF), f"EAX の値が異なる {actual:#x} != {result & 0xFFFFFFFF:#x}")
    require(lowest == bottom, f"スタック使用量 {top - lowest} が宣言 {frame} と異なる")
    require(probes == list(range(PAGE, frame, PAGE)), f"スタックの途中で触れた位置が不正 {probes}")
    require(initial == {r: cpu.reg_read(r) for r in saved}, "保存レジスタが変わった")
    require(cpu.reg_read(reg.UC_X86_REG_EFLAGS) & 0x400 == 0, "方向フラグがセットされた")


def main():
    """同じ命令列を異なる位置に置き、AMD64 の 2 回目はコードとスタックを 4 GiB より上に置く。"""
    abi = sys.argv[1]
    require(abi in SAVED, "呼び出し規約が不正")
    high = 0 if abi == "I386SysV" else 1 << 32
    placements = ((0x10000000, 0x20010000), (high + 0x10012003, high + 0x20020000))
    stream = sys.stdin.buffer
    runs = 0
    while head := stream.read(HEADER.size):
        length, frame, argument, result, trap = HEADER.unpack(head)
        require(0 < length <= 65536, "コード長が不正")
        require(0 <= frame <= 65536 and frame % 16 == 0, "スタック長が不正")
        require(abi != "WindowsX64" or frame == 0, "Windows x64 で RSP を変更する指定がある")
        require(trap in (0, 1, 2), "未知の停止理由")
        code = stream.read(length)
        require(len(code) == length and code.endswith(b"\xc3"), "末尾に RET がない")
        for entry, aligned in placements:
            try:
                execute(abi, code, entry, aligned, frame, argument, result, trap)
            except (AssertionError, UcError) as error:
                raise AssertionError(
                    f"{abi} 例 {runs // 2} 先頭 {entry:#x} 入力 {argument} 命令列 {code[:96].hex()}"
                ) from error
            runs += 1
    require(runs > 0, "検査対象がない")
    print(runs)


if __name__ == "__main__":
    main()
