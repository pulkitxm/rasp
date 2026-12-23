#!/usr/bin/env bash
set -euo pipefail
readonly NAME="${1:-default}" OTHER='single' # trailing
declare -A map=([a]=1 [b]="two words")
list=(one "two three" $'four\t' "${list[@]}")
function greet() { local x=$1; echo "hello $x" >&2; }
other () (
  cd /tmp && ls -la | grep -v '^total' || true
)
if [[ $NAME == a* && -f "$file" ]] || ! test -d x; then echo yes; elif (( 1 + 2 > 3 )); then :; else echo no; fi
for i in {1..3} "$@"; do printf '%s\n' "$i"; done
for ((i = 0; i < 10; i++)); do continue; done
while read -r line; do echo "$line"; done < <(sort file) > out 2>&1
until false; do break; done
case "$1" in
  a | b) echo ab ;;
  c*) echo c ;& # fall
  *) exit 1 ;;
esac
cat <<EOF | tr a b
text $NAME $(date +%s) `whoami`
  indented
EOF
cat <<-'END'
	tabbed $raw
	END
select opt in a b; do echo $opt; done
long_command --with-a-flag value \
  --another "quoted value" \
  | next_command &
x=$((1 + 2 * (3 - 4))) y=${x//a/b} z=${#list[@]}
[ "$a" = "$b" ] && { echo same; echo again; }
coproc cat
trap 'rm -f "$tmp"' EXIT
eval "$(cmd)"; echo ${var%%.*} ${!ref} ${var:1:2} ${var^^}
