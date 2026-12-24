#!/bin/bash
. ./sourced.sh
wrapped() { echo "$1"; }
plain() { echo x; }
wrapped
late=1
HOST_NAMES=2
cd /tmp
map[$given]=1
echo "$list" $given "$HOST_NAME" "${map[$given]}"
list="x"
list+="y"
echo x | while read -r line; do total=$line; done
echo "$total"
takes
if plain; then echo; fi
x=$(plain)
echo "$x"
[ -n "$(plain)" ]
false | true
stop
echo never
