#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
# Finder does not read the shell's setup, where cargo is usually added.
export PATH="$HOME/.cargo/bin:$PATH"
exec make run
