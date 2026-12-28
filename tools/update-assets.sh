#!/usr/bin/env bash
# Erneuert die eingebauten Filterlisten, Scriptlets und das Twitch-Skript in assets/.
set -euo pipefail
cd "$(dirname "$0")/.."
raw=https://raw.githubusercontent.com
ua=$raw/uBlockOrigin/uAssets/master
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
get() { curl -fsSL --retry 3 "$1"; }
# Lädt eine Liste und setzt "!#include" an Ort und Stelle ein.
list() {
  get "$2/$3" | tr -d '\r' | while IFS= read -r line || [ -n "$line" ]; do
    case $line in '!#include '*) get "$2/${line#'!#include '}"; echo ;; *) printf '%s\n' "$line" ;; esac
  done | gzip -9n > "$tmp/$1.txt.gz"
}
for n in filters badware privacy quick-fixes unbreak; do list "ubo-$n" "$ua/filters" "$n.txt" & done
list easylist "$ua/thirdparties/easylist" easylist.txt &
list easyprivacy "$ua/thirdparties/easylist" easyprivacy.txt &
( g=$raw/easylist/easylistgermany/master
  get "$g/easylistgermany.template" | sed -n 's/^%include easylistgermany:\(.*\)%$/\1/p' |
  while read -r f; do get "$g/$f"; echo; done | gzip -9n > "$tmp/easylist-germany.txt.gz" ) &
get $raw/ryanbr/TwitchAdSolutions/master/vaft/vaft.user.js | gzip -9n > "$tmp/twitch.js.gz" &
( curl -fsSL https://codeload.github.com/gorhill/uBlock/tar.gz/refs/heads/master | tar xz -C "$tmp"
  node tools/build-resources.mjs "$tmp"/uBlock-master "$tmp/resources.json"
  gzip -9n "$tmp/resources.json" ) &
for j in $(jobs -p); do wait "$j"; done
mkdir -p assets && mv "$tmp"/*.gz assets/ && ls -l assets
