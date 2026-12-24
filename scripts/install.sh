#!/bin/sh
set -eu

REPO="${SSTV_CRT_REPO:-https://github.com/sleepingtoolate/sstv-crt}"

if ! command -v cargo >/dev/null 2>&1; then
    echo "cargo is required to install sstv-crt" >&2
    exit 1
fi

cargo install --git "$REPO" --locked --force
echo "installed sstv-crt"
echo "run: sstv-crt --help"
