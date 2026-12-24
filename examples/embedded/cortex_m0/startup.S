.syntax unified
.cpu cortex-m0
.thumb

.section .vectors,"a",%progbits
.word __stack_top
.word Reset_Handler

.section .text.Reset_Handler,"ax",%progbits
.global Reset_Handler
.type Reset_Handler,%function
.thumb_func
Reset_Handler:
    bl main
    ldr r1, =result
    str r0, [r1]

.global halt
halt:
    b halt
.ltorg
.size Reset_Handler, .-Reset_Handler

.section .bss.result,"aw",%nobits
.global result
.balign 4
result:
    .space 4
