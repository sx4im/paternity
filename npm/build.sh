#!/bin/sh
# Builds the engine for the npm package and the web page.
set -e
cd "$(dirname "$0")/.."
rustup target add wasm32-unknown-unknown
cargo build --release --locked -p paternity-wasm --target wasm32-unknown-unknown --target-dir target
cp target/wasm32-unknown-unknown/release/paternity_wasm.wasm npm/paternity.wasm
