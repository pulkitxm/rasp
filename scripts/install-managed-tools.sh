#!/usr/bin/env bash
set -euo pipefail

rasp=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
project=$(mktemp -d)
trap 'rm -rf "$project"' EXIT
cd "$project"

mkdir -p .git .github/workflows
echo 'echo hi' >run.sh
echo 'FROM scratch' >Dockerfile
echo 'let one = 1' >one.swift
echo 'val one = 1' >one.kt
echo 'int one;' >one.c
echo 'class One {}' >One.java
echo '<?php' >one.php
echo '# One' >one.md
echo 'on: push' >.github/workflows/one.yml

cat >checkstyle.xml <<'XML'
<module name="Checker">
  <module name="TreeWalker">
    <module name="JavadocMethod">
      <property name="violateExecutionOnNonTightHtml" value="true"/>
    </module>
  </module>
</module>
XML

mkdir -p java/.git
echo 'class One {}' >java/One.java
printf '[lint.java]\nengine = "pmd"\n' >java/rasp.toml
cat >java/pmd.xml <<'XML'
<ruleset name="own" xmlns="http://pmd.sourceforge.net/ruleset/2.0.0">
  <description>Own rules</description>
  <rule name="OwnRule" language="java" message="A loop"
    class="net.sourceforge.pmd.lang.rule.xpath.XPathRule">
    <properties>
      <property name="xpath"><value>//ForStatement</value></property>
    </properties>
  </rule>
</ruleset>
XML

install_all() {
  "$rasp" init &&
    (cd java && "$rasp" init && "$rasp" lint --no-cache .)
}

for pause in 0 5 15 45 90; do
  sleep "$pause"
  if install_all; then
    exit 0
  fi
  echo "a tool could not be installed" >&2
done
exit 1
