/* The rest of a board's linker script. The board's own part says where FLASH and RAM are. */
ENTRY(reset)

_stack_top = ORIGIN(RAM) + LENGTH(RAM);

SECTIONS
{
  .text :
  {
    KEEP(*(.vectors))
    KEEP(*(.image_def))
    *(.text .text.*)
    *(.rodata .rodata.*)
    . = ALIGN(4);
  } > FLASH

  /* Copied to RAM at startup. Code that runs while the flash is busy is here too. */
  .data : ALIGN(4)
  {
    _data_start = .;
    *(.ram_code .ram_code.*)
    *(.data .data.*)
    . = ALIGN(4);
    _data_end = .;
  } > RAM AT > FLASH

  _data_stored = LOADADDR(.data);

  .bss (NOLOAD) : ALIGN(4)
  {
    _zero_start = .;
    *(.bss .bss.*)
    *(COMMON)
    . = ALIGN(4);
    _zero_end = .;
  } > RAM

  /DISCARD/ :
  {
    *(.ARM.exidx .ARM.exidx.*)
    *(.ARM.extab .ARM.extab.*)
  }

  ASSERT(_stack_top - _zero_end >= 32K, "less than 32 KB is left for the stack")
}
