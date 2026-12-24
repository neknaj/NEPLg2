MEMORY {
    FLASH : ORIGIN = 0x10000000, LENGTH = 4096K
    RAM : ORIGIN = 0x20000000, LENGTH = 512K
}

/* RP2350 のブート ROM がフラッシュの先頭 4 KiB でイメージ定義を検出する。 */
SECTIONS {
    .start_block : ALIGN(4) {
        KEEP(*(.start_block))
        KEEP(*(.boot_info))
    } > FLASH
} INSERT AFTER .vector_table;

_stext = ALIGN(ADDR(.start_block) + SIZEOF(.start_block), ALIGNOF(.text));
ASSERT(SIZEOF(.start_block) > 0, "RP2350 image definition is missing");
ASSERT(ADDR(.start_block) + SIZEOF(.start_block) <= ORIGIN(FLASH) + 4096, "RP2350 image definition must fit in the first 4 KiB");
