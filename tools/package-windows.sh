#!/usr/bin/env bash
# Baut unter Linux das Windows-Paket: dist/Transit-Windows.zip
# Voraussetzung: mingw-w64 und `rustup target add x86_64-pc-windows-gnu`.
set -euo pipefail
cd "$(dirname "$0")/.."
target=x86_64-pc-windows-gnu
cargo build --release --target $target
out=${CARGO_TARGET_DIR:-target}/$target/release/transit.exe
sys=$(cargo metadata --format-version 1 --filter-platform $target |
  python3 -c 'import json,sys,os; print(next(os.path.dirname(p["manifest_path"]) for p in json.load(sys.stdin)["packages"] if p["name"]=="webview2-com-sys"))')
rm -rf dist/Transit dist/Transit-Windows.zip && mkdir -p dist/Transit
cp "$out" "$sys/x64/WebView2Loader.dll" LICENSE DRITTE.md dist/Transit/
grep -v '^<img ' README.md | cat -s > dist/Transit/LIESMICH.md
(cd dist && zip -qr Transit-Windows.zip Transit)
ls -l dist/Transit dist/Transit-Windows.zip
