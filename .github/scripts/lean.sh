#!/usr/bin/env bash
# Installs the Lean that proofs/lean-toolchain names, from its release, for the steps that follow in a job on GitHub.
# A new version needs its checksum here: gh release view vVERSION --repo leanprover/lean4 --json assets
set -euo pipefail
SUM=47bf4bbd78f70c2e9670598ab7124d92b6efb7330ff33e5fbb4030f6fd72e4e4
version=$(sed 's/.*:v//' proofs/lean-toolchain)
curl -fsSL --retry 5 --retry-all-errors -o "$RUNNER_TEMP/lean.tar.zst" \
  "https://github.com/leanprover/lean4/releases/download/v$version/lean-$version-linux.tar.zst"
echo "$SUM  $RUNNER_TEMP/lean.tar.zst" | sha256sum --check || {
  echo "::error::Not the Lean that lean.sh knows. A new version needs its checksum in SUM, see the top of .github/scripts/lean.sh"
  exit 1
}
mkdir "$RUNNER_TEMP/lean"
tar -C "$RUNNER_TEMP/lean" --strip-components=1 --zstd -xf "$RUNNER_TEMP/lean.tar.zst"
rm "$RUNNER_TEMP/lean.tar.zst"
echo "$RUNNER_TEMP/lean/bin" >> "$GITHUB_PATH"
