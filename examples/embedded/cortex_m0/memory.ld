ENTRY(Reset_Handler)

MEMORY {
  ROM (rx) : ORIGIN = 0x00000000, LENGTH = 128K
  RAM (rw) : ORIGIN = 0x20000000, LENGTH = 16K
}

__stack_top = ORIGIN(RAM) + LENGTH(RAM);

SECTIONS {
  .vectors : { KEEP(*(.vectors)) } > ROM
  .text : { *(.text .text.*) *(.rodata .rodata.*) } > ROM
  /* この例では例外を送出せず、スタックの巻き戻しを行わない。 */
  /DISCARD/ : { *(.ARM.exidx* .ARM.extab*) }
  .data : { *(.data .data.*) } > RAM AT> ROM
  .bss (NOLOAD) : { *(.bss .bss.*) *(COMMON) } > RAM
}
