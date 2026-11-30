#!/usr/bin/env bash
# Regenerates examples/basic/src/generated from the Zod schemas. Pass --check to fail instead of writing (CI).
set -euo pipefail
cd "$(dirname "$0")/../.."
pnpm --filter zodiac-rs-example-basic export
cargo run -q -p zodiac-rs-codegen -- \
  --ir examples/basic/ir --out examples/basic/src/generated \
  --hooks-path crate::hooks --overrides examples/basic/overrides.json "$@"
