#!/bin/bash
set -eo pipefail
shopt -s lastpipe
declare -A map
list=(a b)
given=1
HOST_NAME=here
takes() { echo "$1"; }
stop() { exit 1; }
wrapped "x"
echo "$late"
