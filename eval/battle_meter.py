import json
import os
import sys

report, *command = sys.argv[1:]
child = os.fork()
if child == 0:
    try:
        os.execvp(command[0], command)
    except OSError as error:
        print(error, file=sys.stderr)
    os._exit(127)
_, status, usage = os.wait4(child, 0)
with open(report, "w") as out:
    json.dump(
        {
            "code": os.waitstatus_to_exitcode(status),
            "cpu_s": usage.ru_utime + usage.ru_stime,
            "memory_kb": usage.ru_maxrss,
        },
        out,
    )
