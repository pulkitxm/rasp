#!/bin/bash
B=$1; D=$(mktemp -d /home/wrongXXXX); O=$(mktemp -d /opt/wrongXXXX); cd $D; git init -q .
w() { mkdir -p $(dirname $1); printf '%s\n' "$2" > $1; }
w rasp.toml $'[tasks.test]\nrun = "git --version"\ncache = true'
w $O/Cargo.toml $'[package]\nname = "far"\nversion = "0.1.0"'; w $O/src/lib.rs 'pub fn a() {}'
w Cargo.toml $'[package]\nname = "near"\nversion = "0.1.0"\n\n[dependencies]\nfar = { path = "'$O'" }'; w src/lib.rs 'pub fn b() {}'
$B run test 2>&1 | tail -3 | cut -c1-200;  $B run test 2>&1 | grep -iE 'cached' | tail -1
w $O/src/lib.rs 'pub fn a() { todo!() }'
echo "-- after a change below /opt"; $B run test 2>&1 | grep -iE 'cached|ran' | tail -2
cd /; rm -rf $D $O
