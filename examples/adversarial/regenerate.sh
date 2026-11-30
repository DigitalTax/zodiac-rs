#!/usr/bin/env bash
# Regenerates examples/adversarial/src/generated from the Zod schemas. Pass --check to fail instead of writing (CI).
set -euo pipefail
cd "$(dirname "$0")/../.."
pnpm --filter zodiac-rs-example-adversarial export
cargo run -q -p zodiac-rs-codegen -- \
  --ir examples/adversarial/ir --out examples/adversarial/src/generated \
  --hooks-path crate::hooks --overrides examples/adversarial/overrides.json "$@"
