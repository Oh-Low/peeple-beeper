.syntax unified
.thumb

.section .vectors, "a", %progbits
.align 2
.global vectors
vectors:
  .word _stack_top
  .word reset
  .word on_fault
  .word on_fault
  .word on_fault
  .word on_fault
  .word on_fault
  .word on_fault
  .word 0
  .word 0
  .word 0
  .word on_fault
  .word on_fault
  .word 0
  .word on_fault
  .word tick
  .rept {count}
  .word on_fault
  .endr

.section .text.reset, "ax", %progbits
.global reset
.type reset, %function
.thumb_func
reset:
  ldr r0, =_stack_top
  mov sp, r0
  // The bootloader may have left its own table in use.
  ldr r0, =0xE000ED08
  ldr r1, =vectors
  str r1, [r0]
  ldr r0, =_data_stored
  ldr r1, =_data_start
  ldr r2, =_data_end
1:
  cmp r1, r2
  bcs 2f
  ldr r3, [r0], #4
  str r3, [r1], #4
  b 1b
2:
  ldr r1, =_zero_start
  ldr r2, =_zero_end
  movs r3, #0
3:
  cmp r1, r2
  bcs 4f
  str r3, [r1], #4
  b 3b
4:
  dsb
  isb
  cpsie i
  bl main
  b on_fault

.type on_fault, %function
.thumb_func
on_fault:
  bl fault
  b on_fault
.ltorg
