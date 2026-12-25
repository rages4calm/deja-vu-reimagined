// Coroutines on Windows context switching or POSIX ucontext; see coro.h.
#ifndef _WIN32
#define _XOPEN_SOURCE 700  // ucontext; before any header
#endif

#include "coro.h"

#include <stdint.h>
#include <stdlib.h>
#include <string.h>

static Coro *current;

enum { kGuard = 0x1000 };  // an untouched page under the stack, so it can't run off the end

#ifdef _WIN32

#ifndef _M_X64
#if defined(_M_IX86) || defined(__i386__)
#error "coro.c switches contexts with x86-64 code; build 64-bit Windows"
#else
#error "coro.c knows how to switch contexts on Windows x86-64 only"
#endif
#endif

#ifndef _WIN32_WINNT
#define _WIN32_WINNT 0x0600
#endif
#define WIN32_LEAN_AND_MEAN
#include <windows.h>

struct Coro {
  void *rsp, *rip;      // where the game's stack stands while it waits: coro_switch's pair
  void *caller_rsp, *caller_rip;  // where the frame driver's stack stands while the game runs
  void *stack;          // the game's stack: stack_size bytes, above a guard page
  size_t stack_size;
  void (*fn)(void *);
  void *arg;
  int done;
  Coro *prev;           // who ran us: the frame driver, which has no Coro of its own
  void *thread_base, *thread_limit;  // the thread's own stack bounds, back to them when we yield
};

// The first C that runs on a new stack.
void coro_start(Coro *c) {
  c->fn(c->arg);
  c->done = 1;
  for(;;) {
    coro_yield();  // a coroutine's function must never return
  }
}

#if defined(_MSC_VER) && !defined(__clang__)

// Visual Studio's compiler takes no assembly here, so it gets the pieces below from coro_msvc.asm.
void coro_switch(void *from[2], void *const to[2]);
void coro_bootstrap(void);

#else

// The switch, in the few instructions it takes: park our registers on our own stack, leave
// where we are (every park unwinds through coro_reenter below), and continue at the other
// stack's parked place. The two functions below are the only code that runs between the
// thread's stack and a coroutine's, so nothing needs to know about the other one's frames.
// xmm6 to xmm15 are among the registers a call leaves alone on Windows. The 168 bytes hold
// them, and 8 more so that they stand on a multiple of 16, which movaps wants.
// used, because the code that names them is inside a string the compiler can't read.
__attribute__((naked)) __attribute__((used)) static void coro_switch(void *from[2], void *const to[2]) {
  __asm__ volatile(
      "pushq %rbp\n\tpushq %rbx\n\tpushq %rdi\n\tpushq %rsi\n\tpushq %r12\n\t"
      "pushq %r13\n\tpushq %r14\n\tpushq %r15\n\t"
      "subq $168, %rsp\n\t"
      "movaps %xmm6, (%rsp)\n\tmovaps %xmm7, 16(%rsp)\n\t"
      "movaps %xmm8, 32(%rsp)\n\tmovaps %xmm9, 48(%rsp)\n\t"
      "movaps %xmm10, 64(%rsp)\n\tmovaps %xmm11, 80(%rsp)\n\t"
      "movaps %xmm12, 96(%rsp)\n\tmovaps %xmm13, 112(%rsp)\n\t"
      "movaps %xmm14, 128(%rsp)\n\tmovaps %xmm15, 144(%rsp)\n\t"
      "movq %rsp, (%rcx)\n\t"
      "leaq coro_reenter(%rip), %rax\n\t"
      "movq %rax, 8(%rcx)\n\t"  // a parked place always wakes by unwinding
      "movq (%rdx), %rsp\n\t"
      "movq 8(%rdx), %rax\n\t"
      "jmpq *%rax\n\t");
}

// Where a parked place wakes: back to the register owner's own caller, which is the wait
// the coroutine yielded in, or the resume that ran the game. Nothing to pass along: both
// went away holding everything they need in the frames above.
__attribute__((naked)) __attribute__((used)) static void coro_reenter(void) {
  __asm__ volatile(
      "movaps (%rsp), %xmm6\n\tmovaps 16(%rsp), %xmm7\n\t"
      "movaps 32(%rsp), %xmm8\n\tmovaps 48(%rsp), %xmm9\n\t"
      "movaps 64(%rsp), %xmm10\n\tmovaps 80(%rsp), %xmm11\n\t"
      "movaps 96(%rsp), %xmm12\n\tmovaps 112(%rsp), %xmm13\n\t"
      "movaps 128(%rsp), %xmm14\n\tmovaps 144(%rsp), %xmm15\n\t"
      "addq $168, %rsp\n\t"
      "popq %r15\n\tpopq %r14\n\tpopq %r13\n\tpopq %r12\n\t"
      "popq %rsi\n\tpopq %rdi\n\tpopq %rbx\n\tpopq %rbp\n\t"
      "ret\n\t");
}

// The first thing that runs on a new stack: it picks up the coroutine pointer create left
// below it and starts coro_start with that. Naked because there is nothing below it to
// return to.
__attribute__((naked)) static void coro_bootstrap(void) {
  __asm__ volatile(
      "movq (%rsp), %rcx\n\t"
      "leaq coro_start(%rip), %rax\n\t"
      "jmpq *%rax\n\t");
}

#endif

Coro *coro_create(void (*fn)(void *), void *arg, size_t stack_size) {
  Coro *c = calloc(1, sizeof(*c));
  if(!c) {
    return NULL;
  }
  char *region = VirtualAlloc(NULL, stack_size + kGuard, MEM_COMMIT, PAGE_READWRITE);
  if(!region) {
    free(c);
    return NULL;
  }
  DWORD unused;
  VirtualProtect(region, kGuard, PAGE_NOACCESS, &unused);
  c->stack = region + kGuard;
  c->stack_size = stack_size;
  c->fn = fn;
  c->arg = arg;
  // Above the return address (here: c), every function on Windows may use 32 bytes its caller left it.
  void **top = (void **)((char *)c->stack + stack_size) - 5;
  *top = c;  // where the game first runs, coro_bootstrap finds it
  c->rsp = top;
  c->rip = (void *)coro_bootstrap;
  return c;
}

void coro_resume(Coro *c) {
  if(c->done) {
    return;
  }
  c->prev = current;
  current = c;
  NT_TIB *tib = (NT_TIB *)NtCurrentTeb();
  c->thread_base = tib->StackBase;
  c->thread_limit = tib->StackLimit;
  tib->StackBase = (char *)c->stack + c->stack_size;
  tib->StackLimit = c->stack;
  // Nothing is called between moving the thread's stack bounds and switching: anything
  // with a frame of its own would probe the stack against the bounds it is now being
  // told about, on a stack that isn't inside them.
  coro_switch(&c->caller_rsp, &c->rsp);
}

void coro_yield(void) {
  Coro *c = current;
  current = c->prev;
  NT_TIB *tib = (NT_TIB *)NtCurrentTeb();
  tib->StackBase = c->thread_base;
  tib->StackLimit = c->thread_limit;
  coro_switch(&c->rsp, &c->caller_rsp);  // and the same no-calls rule on the way back
}

size_t coro_state_size(const Coro *c) {
  return 2 * sizeof(void *) + c->stack_size;
}

void coro_take(const Coro *c, void *state) {
  void **slot = state;
  slot[0] = c->rsp;
  slot[1] = c->rip;
  memcpy(slot + 2, c->stack, c->stack_size);
}

void coro_put(Coro *c, const void *state) {
  const void **slot = (const void **)state;
  c->rsp = (void *)slot[0];
  c->rip = (void *)slot[1];
  memcpy(c->stack, slot + 2, c->stack_size);
}

#else  // ucontext

#include <ucontext.h>

struct Coro {
  ucontext_t ctx, caller;
  void *stack;
  size_t stack_size;
  void (*fn)(void *);
  void *arg;
  int done;
};

static void coro_main(void) {
  Coro *c = current;
  c->fn(c->arg);
  c->done = 1;
  swapcontext(&c->ctx, &c->caller);  // never resumed after this
}

Coro *coro_create(void (*fn)(void *), void *arg, size_t stack_size) {
  Coro *c = calloc(1, sizeof(*c));
  if(!c || !(c->stack = malloc(stack_size)) || getcontext(&c->ctx)) {
    if(c) {
      free(c->stack);
    }
    free(c);
    return NULL;
  }
  c->stack_size = stack_size;
  c->fn = fn;
  c->arg = arg;
  c->ctx.uc_stack.ss_sp = c->stack;
  c->ctx.uc_stack.ss_size = stack_size;
  c->ctx.uc_link = NULL;
  makecontext(&c->ctx, coro_main, 0);
  return c;
}

void coro_resume(Coro *c) {
  if(c->done) {
    return;
  }
  Coro *prev = current;
  current = c;
  swapcontext(&c->caller, &c->ctx);
  current = prev;
}

void coro_yield(void) {
  Coro *c = current;
  swapcontext(&c->ctx, &c->caller);
}

size_t coro_state_size(const Coro *c) {
  return sizeof(ucontext_t) + c->stack_size;
}

void coro_take(const Coro *c, void *state) {
  memcpy(state, &c->ctx, sizeof(c->ctx));
  memcpy((char *)state + sizeof(c->ctx), c->stack, c->stack_size);
}

void coro_put(Coro *c, const void *state) {
  memcpy(&c->ctx, state, sizeof(c->ctx));
  c->ctx.uc_stack.ss_sp = c->stack;  // the snapshot's own addresses don't live here
  c->ctx.uc_stack.ss_size = c->stack_size;
  c->ctx.uc_link = NULL;
  // On x86 a context also points at the floating-point state inside itself. The bytes came from this
  // same coroutine, so that address is still right.
  memcpy(c->stack, (const char *)state + sizeof(c->ctx), c->stack_size);
}

#endif

Coro *coro_current(void) {
  return current;
}

int coro_done(const Coro *c) {
  return c->done;
}

void coro_destroy(Coro *c) {
  if(c) {
#ifdef _WIN32
    VirtualFree((char *)c->stack - kGuard, 0, MEM_RELEASE);
#else
    free(c->stack);
#endif
    free(c);
  }
}
