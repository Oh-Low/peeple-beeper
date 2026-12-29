/* RP2354A: 2 MB of in-package flash at 0x10000000, 512 KB of SRAM.
   The top 128 KB of flash (0x101E0000) holds the 100 KB store, so the image must end below it. */
ENTRY(reset_handler)

MEMORY
{
  FLASH (rx) : ORIGIN = 0x10000000, LENGTH = 0x001E0000
  RAM (rwx)  : ORIGIN = 0x20000000, LENGTH = 0x00080000
}

_estack = ORIGIN(RAM) + LENGTH(RAM);
PROVIDE(end = _ebss);
PROVIDE(_end = _ebss);

SECTIONS
{
  .text :
  {
    KEEP(*(.vectors))
    KEEP(*(.picobin_block))
    *(.text*)
    *(.rodata*)
    . = ALIGN(4);
    _etext = .;
  } > FLASH

  /* .ramfunc runs while XIP is off during flash writes, so it is copied to RAM with .data. */
  .data :
  {
    . = ALIGN(4);
    _sdata = .;
    *(.ramfunc*)
    *(.data*)
    . = ALIGN(4);
    _edata = .;
  } > RAM AT > FLASH

  _sidata = LOADADDR(.data);

  .bss (NOLOAD) :
  {
    . = ALIGN(4);
    _sbss = .;
    *(.bss*)
    *(COMMON)
    . = ALIGN(4);
    _ebss = .;
  } > RAM

  ASSERT(_ebss <= _estack - 8192, "bss collides with the stack")
}
