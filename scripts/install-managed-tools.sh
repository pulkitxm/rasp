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

mkdir -p checkstyle/.git pmd/.git
echo 'class One {}' | tee checkstyle/One.java >pmd/One.java
cat >checkstyle/checkstyle.xml <<'XML'
<?xml version="1.0"?>
<!DOCTYPE module PUBLIC "-//Checkstyle//DTD Checkstyle Configuration 1.3//EN"
  "https://checkstyle.org/dtds/configuration_1_3.dtd">
<module name="Checker">
  <module name="TreeWalker">
    <module name="JavadocMethod">
      <property name="violateExecutionOnNonTightHtml" value="true"/>
    </module>
  </module>
</module>
XML
cat >pmd/pmd.xml <<'XML'
<?xml version="1.0"?>
<ruleset name="own" xmlns="http://pmd.sourceforge.net/ruleset/2.0.0">
  <description>Own rules</description>
  <rule name="OwnRule" language="java" message="A method"
    class="net.sourceforge.pmd.lang.rule.xpath.XPathRule">
    <priority>3</priority>
    <properties>
      <property name="xpath"><value>//MethodDeclaration</value></property>
    </properties>
  </rule>
</ruleset>
XML
printf '[lint.java]\nengine = "pmd"\n' >pmd/rasp.toml

install_all() {
  "$rasp" init &&
    (cd checkstyle && "$rasp" lint --no-cache .) &&
    (cd pmd && "$rasp" lint --no-cache .)
}

for pause in 0 5 15 45 90; do
  sleep "$pause"
  if install_all; then
    exit 0
  fi
  echo "a tool could not be installed" >&2
done
exit 1
