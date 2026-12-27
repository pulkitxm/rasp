NOT SAFE (review still running, see "What is missing")

# review-75-fixes: the last review of land-75

Base: main 9266c924f. Reviewed: origin/land-75 at cad5f03b2. The repairs below go on top of it.

## Repairs, worst first

1. `Leave a shell script whose strings need their carriage returns`: a script with LF lines and a CR LF inside a quoted string or a here-document lost the CR when it was formatted, as with shfmt, so it sent or wrote something else. rasp now leaves the file as it is and says why.
2. `Keep arithmetic in a script for sh together`: `((i++))` below `#!/bin/sh` became `( (i++))`, as with shfmt. A shell such as bash in its sh mode ran arithmetic before and a command in two subshells after.
3. `Refuse an .editorconfig that is a pipe or a device`: the new formatter waited for ever for a pipe and read `/dev/zero` until the memory was full. The shfmt program was stopped by a time limit.

## What is missing

The rest of the diff, the whole test suite and the speed measurement.
