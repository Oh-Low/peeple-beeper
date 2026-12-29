/* 2 MB of flash inside the chip. The pager's saves take the top 128 KB. */
MEMORY
{
  FLASH (rx) : ORIGIN = 0x10000000, LENGTH = 0x001E0000
  RAM (rwx)  : ORIGIN = 0x20000000, LENGTH = 0x00080000
}
INCLUDE link.ld
