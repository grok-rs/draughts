#!/bin/bash
# rustfmt.sh FILE...: formats these files with the version of Rust that ci.yml names, or with the one there is if that is not
# installed. rustfmt alone would go on to every file that a `mod` in them names, and those may not be part of the commit.
set -euo pipefail
version=$(sed -n 's/^  RUSTUP_TOOLCHAIN: \([0-9.]*\).*/\1/p' .github/workflows/ci.yml)
rustfmt=(rustup run "$version" rustfmt)
"${rustfmt[@]}" --version > /dev/null 2>&1 || rustfmt=(rustfmt)
new=$(mktemp)
trap 'rm -f "$new"' EXIT
for file in "$@"; do
  "${rustfmt[@]}" < "$file" > "$new" || { echo "This is in $file" >&2; exit 1; }
  cmp -s "$file" "$new" || cat "$new" > "$file"  # not `mv`, which would change the rights
done
