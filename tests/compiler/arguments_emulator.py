"""共通 IR の引数の順序を ELF と COFF の .text から確かめる。"""

import struct
import sys

from aarch64_emulator import execute as aarch64
from riscv_emulator import execute as riscv
from thumb_emulator import execute as thumb
from x86_emulator import execute as x86

# 対象、命令列長、フレーム長、引数の個数、参照値、停止理由の後に引数と命令列を置く。
HEADER = struct.Struct("<8sIIIiI")
X86 = {"i386": "I386SysV", "amd64": "AMD64SysV", "windows": "WindowsX64"}


def main():
    stream = sys.stdin.buffer
    runs = 0
    while record := stream.read(HEADER.size):
        tag, size, frame, count, expected, trap = HEADER.unpack(record)
        target = tag.rstrip(b"\0").decode("ascii")
        if count > 4 or size == 0 or size > 65536 or frame > 4096 or trap > 2:
            raise ValueError("検査データの範囲が不正")
        arguments = struct.unpack(f"<{count}i", stream.read(count * 4))
        code = stream.read(size)
        if len(code) != size:
            raise ValueError("命令列の末尾が欠けている")
        for placement in (0, 1):
            high = 0x100000000 if target in ("amd64", "windows", "aarch64", "rv64i", "rv64im") else 0
            entry = 0x10000000 + placement * (0x12340 + high)
            top = 0x20010000 + placement * (0x10000 + high)
            tail = (frame, arguments, expected, trap)
            try:
                if target in X86:
                    x86(X86[target], code, entry, top, *tail)
                elif target == "thumb":
                    thumb(code, entry, *tail)
                elif target == "aarch64":
                    aarch64(code, entry, top, *tail)
                elif target in ("rv32i", "rv32im", "rv64i", "rv64im"):
                    riscv(int(target[2:4]), code, entry, top, *tail)
                else:
                    raise ValueError("出力先を認識できない")
            except Exception as error:
                raise AssertionError(f"{target} の配置 {placement}、入力 {arguments}、フレーム {frame} バイト") from error
            runs += 1
    print(runs)


if __name__ == "__main__":
    main()
