#!/bin/bash
# Read a product identity field without adding a runtime to the build tooling.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
key="${1:-}"
case "$key" in
  name) pattern="^[A-Za-z0-9][A-Za-z0-9 -]*$" ;;
  slug) pattern="^[a-z0-9][a-z0-9-]*$" ;;
  bundle_id) pattern="^[A-Za-z0-9-]+(\\.[A-Za-z0-9-]+)+$" ;;
  *) echo "Usage: scripts/product.sh name|slug|bundle_id" >&2; exit 1 ;;
esac

value="$(sed -n "s/^$key = \"\([^\"]*\)\"$/\1/p" "$root/product.toml")"
if [[ ! "$value" =~ $pattern ]]; then
  echo "Expected one valid $key in product.toml." >&2
  exit 1
fi
printf '%s\n' "$value"
