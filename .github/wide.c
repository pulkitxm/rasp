#include <fcntl.h>
#include <spawn.h>
#include <stdarg.h>
#include <stdlib.h>
#include <string.h>
#include <sys/filio.h>
#include <sys/ioctl.h>
#include <sys/stat.h>
#include <unistd.h>

static unsigned int longest;

static int is_rasp(const char *path) {
    const char *name = strrchr(path, '/');
    return strcmp(name ? name + 1 : path, "rasp") == 0;
}

static int wide_ioctl(int fd, unsigned long request, ...) {
    va_list rest;
    va_start(rest, request);
    void *value = va_arg(rest, void *);
    va_end(rest);
    struct stat found;
    if (longest && request == FIOCLEX && fstat(fd, &found) == 0 && S_ISFIFO(found.st_mode)) {
        usleep(arc4random_uniform(longest));
    }
    return ioctl(fd, request, value);
}

static char **without(char *const *env) {
    size_t count = 0;
    while (env[count]) count++;
    char **kept = calloc(count + 1, sizeof(char *));
    size_t next = 0;
    for (size_t at = 0; at < count; at++) {
        if (strncmp(env[at], "DYLD_INSERT_LIBRARIES=", 22) != 0) kept[next++] = env[at];
    }
    return kept;
}

static int wide_spawnp(pid_t *pid, const char *file, const posix_spawn_file_actions_t *actions, const posix_spawnattr_t *attributes, char *const argv[], char *const env[]) {
    if (!env || is_rasp(file)) return posix_spawnp(pid, file, actions, attributes, argv, env);
    char **kept = without(env);
    int result = posix_spawnp(pid, file, actions, attributes, argv, kept);
    free(kept);
    return result;
}

static int wide_execvp(const char *file, char *const argv[]) {
    if (!is_rasp(file)) unsetenv("DYLD_INSERT_LIBRARIES");
    return execvp(file, argv);
}

__attribute__((constructor)) static void begin(void) {
    const char *delay = getenv("WIDE_DELAY");
    longest = delay ? (unsigned int)atoi(delay) : 0;
    const char *path = getenv("WIDE_LOADED");
    if (path) {
        int fd = open(path, O_CREAT | O_WRONLY | O_CLOEXEC, 0644);
        if (fd >= 0) close(fd);
    }
}

#define INTERPOSE(name, now, before) __attribute__((used, section("__DATA,__interpose"))) static struct { const void *a; const void *b; } name = { (const void *)now, (const void *)before }
INTERPOSE(for_ioctl, wide_ioctl, ioctl);
INTERPOSE(for_spawnp, wide_spawnp, posix_spawnp);
INTERPOSE(for_execvp, wide_execvp, execvp);
