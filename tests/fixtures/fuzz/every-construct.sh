#!/usr/bin/env bash
set -euo pipefail

name=${1:-world} # who to greet
declare -A ages=([one]=1 [two]="2 3") list=(a b 'c d')
readonly limit=$((ages[one] * 2 + 1))

function greet() {
	local -r who="$1"
	printf '%s\n' "Hello, ${who^}!" >&2 || return 1
}

while read -r line; do
	case "$line" in
	start | begin) greet "$name" ;;
	[0-9]*)
		((line > limit)) && continue
		;;
	*) echo "unknown: $line" ;;
	esac
done < <(grep -v '^#' settings.txt | sort -u)

cat <<EOF | tr a-z A-Z
Dear $name,
	$(date +%Y) and `hostname`
EOF

if [[ -f $name && ! -d "$name" || $name =~ ^(a|b)+$ ]]; then
	for ((i = 0; i < 3; i++)); do echo "$i"; done
elif [ -n "${list[*]}" ] && test "$name" != x; then
	for item in "${list[@]}" *.txt; do
		( cd "$item" && ls -l ) &
	done
	wait
else
	cat <<-'END'
	plain $text
	END
fi

trap 'rm -f "$tmp"' EXIT
tmp=$(mktemp) && { echo a; echo b; } >"$tmp" 2>&1
diff <(sort a) \
	<(sort b) |
	head -n 5
until false; do break; done
