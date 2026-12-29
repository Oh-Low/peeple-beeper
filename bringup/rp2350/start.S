.syntax unified
.cpu cortex-m33
.thumb

.section .vectors, "a", %progbits
.global _vectors
_vectors:
    .word _estack
    .word Reset_Handler + 1
    .word Default_Handler + 1
    .word Default_Handler + 1
    .word Default_Handler + 1
    .word Default_Handler + 1
    .word Default_Handler + 1
    .word 0
    .word 0
    .word 0
    .word 0
    .word Default_Handler + 1
    .word Default_Handler + 1
    .word 0
    .word Default_Handler + 1
    .word Default_Handler + 1

/* RP2350 bootrom IMAGE_DEF block (ARM Secure, RP2350) */
.section .picobin_block, "a", %progbits
.align 2
    .word 0xffffded3
    .word 0x10210142
    .word 0x000001ff
    .word 0x00000000
    .word 0xab123579

.section .text.Reset_Handler, "ax", %progbits
.global Reset_Handler
.type Reset_Handler, %function
Reset_Handler:
    ldr r0, =_sdata
    ldr r1, =_edata
    ldr r2, =_sidata
1:
    cmp r0, r1
    bhs 2f
    ldr r3, [r2], #4
    str r3, [r0], #4
    b 1b
2:
    ldr r0, =_sbss
    ldr r1, =_ebss
    movs r2, #0
3:
    cmp r0, r1
    bhs 4f
    str r2, [r0], #4
    b 3b
4:
    bl main
5:
    b 5b

.section .text.Default_Handler, "ax", %progbits
.global Default_Handler
.type Default_Handler, %function
Default_Handler:
    b Default_Handler
