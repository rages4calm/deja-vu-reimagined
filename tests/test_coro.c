// Coroutines (src/coro.c) on their own, without the ROM: taking turns, a pause kept as bytes and
// put back, and that neither side of a switch disturbs the other's numbers.
//
// usage: test_coro
#include <fenv.h>
#include <stdio.h>
#include <stdlib.h>

#include "coro.h"

enum { kStack = 256 * 1024 };

static int failures;

#define CHECK(cond)                                                    \
  do {                                                                 \
    if(!(cond)) {                                                      \
      fprintf(stderr, "%s:%d: check failed: %s\n", __FILE__, __LINE__, #cond); \
      failures++;                                                      \
    }                                                                  \
  } while(0)

static int said;             // what the coroutine last left for us
static long double third;    // and what it made of 1/3, which x86 works out in the x87 unit
static int rounding;

static void count(void *arg) {
  int step = *(int *)arg;  // on the coroutine's own stack, where a kept pause must bring it back
  volatile long double one = 1.0L;
  for(int i = 1; i <= 6; i++) {
    said = i * step;
    third = one / 3.0L;
    rounding = fegetround();
    coro_yield();
  }
}

static void test_turns(void) {
  int step = 10;
  Coro *c = coro_create(count, &step, kStack);
  CHECK(c != NULL);
  CHECK(coro_current() == NULL);
  for(int i = 1; i <= 6; i++) {
    coro_resume(c);
    CHECK(said == i * 10);
    CHECK(coro_current() == NULL);
    CHECK(!coro_done(c));
  }
  coro_resume(c);
  CHECK(coro_done(c));
  said = 0;
  coro_resume(c);  // does nothing now
  CHECK(said == 0);
  coro_destroy(c);
}

static void test_kept_pause(void) {
  int step = 1;
  Coro *c = coro_create(count, &step, kStack);
  void *kept = malloc(coro_state_size(c));
  CHECK(c != NULL && kept != NULL);
  coro_resume(c);
  coro_resume(c);
  long double right = third;
  coro_take(c, kept);
  for(int again = 0; again < 3; again++) {
    for(int i = 3; i <= 5; i++) {
      coro_resume(c);
      CHECK(said == i);
      CHECK(third == right);
      CHECK(rounding == FE_TONEAREST);
    }
    coro_put(c, kept);
  }
  free(kept);
  coro_destroy(c);
}

static volatile double sources[10] = {1.5, 2.5, 3.5, 4.5, 5.5, 6.5, 7.5, 8.5, 9.5, 10.5};

// Holds ten numbers over every call of turn, which is where a compiler uses the registers that a
// call has to leave alone (xmm6 to xmm15 on Windows).
static double hold(double scale, void (*turn)(void)) {
  double a = sources[0] * scale, b = sources[1] * scale, c = sources[2] * scale;
  double d = sources[3] * scale, e = sources[4] * scale, f = sources[5] * scale;
  double g = sources[6] * scale, h = sources[7] * scale, i = sources[8] * scale;
  double j = sources[9] * scale;
  for(int n = 0; n < 4; n++) {
    turn();
    a += b; b += c; c += d; d += e; e += f;
    f += g; g += h; h += i; i += j; j += a;
  }
  return a + 2 * b + 3 * c + 4 * d + 5 * e + 6 * f + 7 * g + 8 * h + 9 * i + 10 * j;
}

static Coro *other;
static double from_other;

static void no_turn(void) {}

static void resume_other(void) {
  coro_resume(other);
}

static void hold_there(void *arg) {
  (void)arg;
  from_other = hold(-3.0, coro_yield);
}

static void test_registers(void) {
  double here = hold(1.0, no_turn), there = hold(-3.0, no_turn);
  other = coro_create(hold_there, NULL, kStack);
  CHECK(other != NULL);
  CHECK(hold(1.0, resume_other) == here);
  coro_resume(other);
  CHECK(coro_done(other));
  CHECK(from_other == there);
  coro_destroy(other);
}

int main(void) {
  test_turns();
  test_kept_pause();
  test_registers();
  if(failures) {
    fprintf(stderr, "test_coro: %d checks failed\n", failures);
    return 1;
  }
  printf("test_coro: OK\n");
  return 0;
}
