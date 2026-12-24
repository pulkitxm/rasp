#!/bin/bash
shadow() {
  local first=1 second=$first
  echo "$second"
}
unused() { echo unused; }
shadow
number=5
: ${number:=3}
echo $number
if [ "$1" ]; then echo "$?"; fi
echo hi
echo $?
values=(1 2)
echo $values
late
late() { echo late; }
total=1
total+=1
readonly folder=/tmp
trap "echo $folder" EXIT
if [ $# = "$total" ] || [[ $number > $number ]]; then echo more; fi
exit 0
echo never
