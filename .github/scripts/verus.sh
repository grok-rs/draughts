#!/usr/bin/env bash
# Installs the Verus that proofs/verus/check.py names, from its release, for the steps that follow in a job on GitHub.
# A new version needs its checksum here, and maybe another Rust: version.json in the archive names it.
set -euo pipefail
SUM=89abcab3d7c28414c3f6b8a438e67a5d1f45d4432e67a6f565130be60d76e865
version=$(sed -n 's/^VERSION = "\(.*\)"/\1/p' proofs/verus/check.py)
curl -fsSL --retry 5 --retry-all-errors -o "$RUNNER_TEMP/verus.zip" \
  "https://github.com/verus-lang/verus/releases/download/release%2F$version/verus-$version-x86-linux.zip"
echo "$SUM  $RUNNER_TEMP/verus.zip" | sha256sum --check || {
  echo "::error::Not the Verus that verus.sh knows. A new version needs its checksum in SUM, see the top of .github/scripts/verus.sh"
  exit 1
}
unzip -q -d "$RUNNER_TEMP" "$RUNNER_TEMP/verus.zip"
echo "VERUS=$RUNNER_TEMP/verus-x86-linux/verus" >> "$GITHUB_ENV"
