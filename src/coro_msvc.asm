; The context switch of coro.c for Visual Studio's compiler, which takes no assembly inside 64-bit
; C. The same three pieces are in coro.c for clang, with the comments that explain them: a change
; to one belongs in both.

EXTERN coro_start:PROC

.CODE

; void coro_switch(void *from[2], void *const to[2])
coro_switch PROC
    push rbp
    push rbx
    push rdi
    push rsi
    push r12
    push r13
    push r14
    push r15
    sub rsp, 168
    movaps [rsp], xmm6
    movaps [rsp + 16], xmm7
    movaps [rsp + 32], xmm8
    movaps [rsp + 48], xmm9
    movaps [rsp + 64], xmm10
    movaps [rsp + 80], xmm11
    movaps [rsp + 96], xmm12
    movaps [rsp + 112], xmm13
    movaps [rsp + 128], xmm14
    movaps [rsp + 144], xmm15
    mov [rcx], rsp
    lea rax, coro_reenter
    mov [rcx + 8], rax
    mov rsp, [rdx]
    mov rax, [rdx + 8]
    jmp rax
coro_switch ENDP

coro_reenter PROC
    movaps xmm6, [rsp]
    movaps xmm7, [rsp + 16]
    movaps xmm8, [rsp + 32]
    movaps xmm9, [rsp + 48]
    movaps xmm10, [rsp + 64]
    movaps xmm11, [rsp + 80]
    movaps xmm12, [rsp + 96]
    movaps xmm13, [rsp + 112]
    movaps xmm14, [rsp + 128]
    movaps xmm15, [rsp + 144]
    add rsp, 168
    pop r15
    pop r14
    pop r13
    pop r12
    pop rsi
    pop rdi
    pop rbx
    pop rbp
    ret
coro_reenter ENDP

coro_bootstrap PROC
    mov rcx, [rsp]
    lea rax, coro_start
    jmp rax
coro_bootstrap ENDP

END
