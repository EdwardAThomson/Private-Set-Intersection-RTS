#!/bin/sh
# Builds the browser page's WebAssembly and puts it beside the page. Then serve web/showcase with any static
# server, for example: python3 -m http.server 8000 --directory web/showcase
set -e
cd "$(dirname "$0")/../.."
cargo build --release --target wasm32-unknown-unknown -p web
cp target/wasm32-unknown-unknown/release/showcase.wasm web/showcase/showcase.wasm
echo "built web/showcase/showcase.wasm"
