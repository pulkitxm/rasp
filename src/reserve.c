#include <stdlib.h>
#include <sys/resource.h>

#define MORE_THAN_RESERVED ((rlim_t)16 << 30U)

__attribute__((constructor(100))) static void reserve_no_space(void) {
  struct rlimit limit;
  if (getrlimit(RLIMIT_AS, &limit) == 0 &&
      limit.rlim_cur < MORE_THAN_RESERVED) {
    setenv("MIMALLOC_ARENA_RESERVE", "0", 0);
  }
}
