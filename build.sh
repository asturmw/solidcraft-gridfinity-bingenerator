#!/bin/sh
# Build the component, check the package and write bin-maker.zip.
# Needs: rustup target add wasm32-unknown-unknown; cargo install wasm-tools --locked
set -e
cd "$(dirname "$0")"
(cd src-plugin && RUSTFLAGS="--remap-path-prefix=$HOME=~" cargo build --release --target wasm32-unknown-unknown)
wasm-tools component new src-plugin/target/wasm32-unknown-unknown/release/bin_maker.wasm -o bin-maker/bin-maker.wasm
"$HOME/.local/bin/solidcraft-cli" plugin check bin-maker
rm -f bin-maker.zip
python3 -c "
import zipfile
with zipfile.ZipFile('bin-maker.zip', 'w', zipfile.ZIP_DEFLATED) as z:
    for f in ('plugin.json', 'bin-maker.wasm', 'icons/bin.svg'): z.write('bin-maker/' + f)"
echo "$PWD/bin-maker.zip"
