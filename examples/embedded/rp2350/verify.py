"""Pico 2 用の ELF と UF2 を照合し、NEPL の関数と USB の応答を個別に検査する。"""

import argparse
import struct
from pathlib import Path

from elftools.elf.elffile import ELFFile
from unicorn import UC_ARCH_ARM, UC_MODE_MCLASS, UC_MODE_THUMB, UC_PROT_EXEC, UC_PROT_READ, UC_PROT_WRITE, Uc
from unicorn.arm_const import UC_ARM_REG_LR, UC_ARM_REG_PC, UC_ARM_REG_R0, UC_ARM_REG_SP, UC_CPU_ARM_CORTEX_M33

FLASH = 0x10000000
FLASH_SIZE = 4 * 1024 * 1024
RAM = 0x20000000
RAM_SIZE = 512 * 1024
FAMILY = 0xE48BFF59


def require(condition, message):
    if not condition:
        raise ValueError(message)


def unpack_uf2(data):
    """elf2uf2-rs がこの例で生成する、連続した 256 バイト単位のイメージを読む。"""
    require(data and len(data) % 512 == 0, "UF2 のブロック長が不正である。")
    count = len(data) // 512
    require(count * 256 <= FLASH_SIZE, "UF2 がフラッシュの範囲を超える。")
    pages = {}
    for offset in range(0, len(data), 512):
        a, b, flags, address, size, index, total, family = struct.unpack_from("<8I", data, offset)
        end = struct.unpack_from("<I", data, offset + 508)[0]
        require((a, b, end) == (0x0A324655, 0x9E5D5157, 0x0AB16F30), f"UF2 の識別子が不正である。位置 {offset}")
        require(flags == 0x2000 and family == FAMILY, f"ブロック {index} の対象が RP2350 Arm S と一致しない。")
        require(total == count and index < count and index not in pages, f"ブロック {index} の番号または総数が不正である。")
        require(size == 256 and address == FLASH + 256 * index, f"ブロック {index} の長さまたは配置が不正である。")
        pages[index] = data[offset + 32:offset + 32 + size]
    return b"".join(pages[i] for i in range(count))


def inspect_image(elf, image):
    """実アドレスに従って ELF の初期値を復元し、UF2 の転送内容と比較する。"""
    require(elf.header["e_machine"] == "EM_ARM" and elf.elfclass == 32 and elf.little_endian,
            "Arm 用の 32 ビット Little Endian ELF が必要である。")
    expected = bytearray()
    for segment in elf.iter_segments():
        if segment["p_type"] != "PT_LOAD" or not segment["p_filesz"]:
            continue
        start = segment["p_paddr"] - FLASH
        end = start + segment["p_filesz"]
        require(0 <= start < end <= FLASH_SIZE, "ELF のロード先がフラッシュの範囲を超える。")
        if end > len(expected):
            expected.extend(bytes(end - len(expected)))
        expected[start:end] = segment.data()
    require(len(image) == (len(expected) + 255) // 256 * 256 and image == expected.ljust(len(image), b"\x00"),
            "ELF のロード内容と UF2 の転送内容が一致しない。")
    sp, reset = struct.unpack_from("<II", image)
    require(sp == RAM + RAM_SIZE and reset == elf.header["e_entry"] and reset & 1,
            "初期スタックポインタまたはリセットベクタが不正である。")
    block = elf.get_section_by_name(".start_block")
    require(block is not None, "RP2350 のイメージ定義が存在しない。")
    pos = block["sh_addr"] - FLASH
    require(0 <= pos <= 4096 - 20 and pos % 4 == 0, "イメージ定義が先頭 4 KiB に収まらない。")
    # Embassy の単一ブロック形式で、RP2350 の Arm 用実行イメージであることを確かめる。
    require(struct.unpack_from("<5I", image, pos) == (0xFFFFDED3, 0x10210142, 0x1FF, 0, 0xAB123579),
            "RP2350 のイメージ定義が期待した形式と一致しない。")
    table = elf.get_section_by_name(".symtab")
    require(table is not None, "シンボル表を保持した ELF が必要である。")
    symbols = table.get_symbol_by_name("transform")
    require(symbols and len(symbols) == 1, "transform の定義を一つに決定できない。")
    address = symbols[0]["st_value"]
    text = elf.get_section_by_name(".text")
    require(text is not None and address & 1, "Thumb 命令の関数が見つからない。")
    for entry in (address, reset):
        require(text["sh_addr"] <= entry - 1 < text["sh_addr"] + text["sh_size"], "関数の位置が .text の範囲外である。")
    return address, sp


def check_transform(image, entry, sp):
    """UF2 の transform を Cortex-M33 で実行する。ブート ROM と USB は実行範囲に含めない。"""
    cpu = Uc(UC_ARCH_ARM, UC_MODE_THUMB | UC_MODE_MCLASS)
    cpu.ctl_set_cpu_model(UC_CPU_ARM_CORTEX_M33)
    cpu.mem_map(FLASH, FLASH_SIZE, UC_PROT_READ | UC_PROT_EXEC)
    cpu.mem_map(RAM, RAM_SIZE, UC_PROT_READ | UC_PROT_WRITE)
    cpu.mem_write(FLASH, image)
    stop = FLASH + FLASH_SIZE - 4
    for value in range(256):
        cpu.reg_write(UC_ARM_REG_SP, sp)
        cpu.reg_write(UC_ARM_REG_LR, stop | 1)
        cpu.reg_write(UC_ARM_REG_R0, value)
        cpu.emu_start(entry, stop, count=256)
        require(cpu.reg_read(UC_ARM_REG_PC) == stop and cpu.reg_read(UC_ARM_REG_SP) == sp,
                f"transform({value}) が正常に復帰しなかった。")
        actual = cpu.reg_read(UC_ARM_REG_R0)
        require(actual == value * 3 + 1, f"transform({value}) の戻り値が不正である。実際の値 {actual}")


def check_serial(port):
    """USB のパケット境界に依存せず、ホスト側から 256 通りの値を照合する。"""
    start = 0
    for size in (1, 15, 16, 63, 64, 97):
        values = bytes(range(start, start + size))
        require(port.write(values) == size, f"USB への送信が入力 {start} で中断した。")
        data = port.read(4 * size)
        require(len(data) == 4 * size, f"入力 {start} からの応答が不足した。受信量 {len(data)} バイト")
        for value, (actual,) in zip(values, struct.iter_unpack("<I", data)):
            require(actual == value * 3 + 1, f"USB の応答が不正である。入力 {value}、応答 {actual}")
        start += size
    require(start == 256, "入力値の範囲が不足している。")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("elf", type=Path)
    parser.add_argument("uf2", type=Path)
    parser.add_argument("--port", help="検査用ファームウェアが動作しているシリアルポート")
    args = parser.parse_args()
    image = unpack_uf2(args.uf2.read_bytes())
    with args.elf.open("rb") as stream:
        entry, sp = inspect_image(ELFFile(stream), image)
    check_transform(image, entry, sp)
    print(f"ELF / UF2 OK ({len(image)} bytes), Cortex-M33 transform OK (256 inputs)")
    if args.port:
        from serial import Serial
        with Serial(args.port, timeout=3, write_timeout=3) as port:
            port.reset_input_buffer()
            check_serial(port)
        print("USB CDC-ACM OK (256 inputs)")
    else:
        print("USB CDC-ACM not tested")


if __name__ == "__main__":
    main()
