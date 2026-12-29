/* The bootloader starts the image at 0x26000. The pager's saves take 0xDA000 to 0xF4000, below the
   rest of the bootloader. */
MEMORY
{
  FLASH (rx) : ORIGIN = 0x00026000, LENGTH = 0x000B4000
  RAM (rwx)  : ORIGIN = 0x20000000, LENGTH = 0x00040000
}
INCLUDE link.ld
