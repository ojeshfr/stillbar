#!/usr/bin/env bash
set -eu
gate(){ awk '/^      - name: It says what it should$/{f=1;next} f&&/^        run: \|$/{next} f&&/^        run: /{sub(/^        run: /,"");print;exit} f&&/^          /{sub(/^          /,"");print;next} f{exit}' "$1"; }
check(){ local step status=0; step=$(gate "$1"); test -n "$step"; TAG=v0.4.7 FIXTURE_EXIT="$2" bash --noprofile --norc -eo pipefail -c 'function target/release/stillbar.exe { printf "Stillbar 0.4.7\r\n"; return "$FIXTURE_EXIT"; }; eval "$1"' fixture "$step" || status=$?; printf '%s: executable=%s gate=%s wanted=%s\n' "$1" "$2" "$status" "$3"; test "$status" -eq "$3"; }
check baseline.yml 7 0
check candidate.yml 7 7
check candidate.yml 0 0