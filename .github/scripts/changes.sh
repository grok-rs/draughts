#!/usr/bin/env bash
# Which jobs of ci.yml does a change need? changes.sh BASE HEAD prints NAME=true or NAME=false for each; without arguments
# everything is needed. The names are those of the jobs, and the last job of ci.yml relies on that. `endings` is a step of
# the job lean. A file that no line below knows needs everything, so a new folder cannot be forgotten.
set -euo pipefail
jobs=(rust engine moves strength offers sanitizer programs site collect lab play verus lean endings)
needed=" "
want() { needed+="$* "; }
list=$(mktemp)
trap 'rm -f "$list"' EXIT
# A file that moves counts for the folder that it leaves, too. If git fails, so does this script: it is no empty change.
if [ $# -eq 2 ]; then git diff --name-only --no-renames -z "$1...$2" > "$list"; fi
[ -s "$list" ] || want "${jobs[@]}"
while IFS= read -r -d '' file; do
  case $file in
    .github/workflows/collect.yml) want collect ;;
    .github/workflows/ci.yml | .github/actions/* | .github/scripts/changes.sh) want "${jobs[@]}" ;;
    .github/scripts/signature.sh) want engine moves ;;
    .github/scripts/strength.py) want strength ;;
    .github/scripts/offers.sh) want offers ;;
    .github/scripts/lean.sh) want play lean ;;
    .github/scripts/verus.sh) want verus ;;
    # The job `quick` always runs, and it looks at these.
    .github/* | .gitignore | .pre-commit-config.yaml | ruff.toml | biome.jsonc | rustfmt.toml | .git-blame-ignore-revs | mise.toml | .envrc.example) ;;
    README.md | assets/status-*) want lab ;; # lab/tests/test_status.py compares them with lab/status.json
    *.md | LICENSE | assets/*) ;;
    # Everything is built on the engine. The proofs are about the text of six of its files.
    shashki/*)
      want rust engine moves sanitizer programs site lab play
      case $file in shashki/src/game.rs | shashki/src/bitboard.rs | shashki/src/tables.rs | shashki/src/moves.rs | shashki/src/board.rs | shashki/src/movegen.rs) want verus lean ;;
        shashki/tests/common/* | shashki/examples/survive.rs) want lean ;; esac
      case $file in shashki/src/* | shashki/Cargo.* | shashki/.cargo/*) want strength ;; esac ;;
    puzzles/offers/*.jsonl) want offers ;;  # nothing else reads them
    puzzles/*) want rust programs site lab play ;;
    lab/exam/*) want rust programs lab ;;  # lab/endnet.py packs it for Kaggle
    lab/selfplay/*) want rust programs lab ;;
    lab/tables/stream/* | lab/tables/men/* | lab/tables/solve/*) want rust programs lab ;;  # jobs.py and judge.py pack them for Kaggle
    lab/*) want lab ;;
    collect/*.py) want collect site ;;  # play/test_words.mjs looks for its texts
    collect/*) want collect ;;
    play/wasm/*) want rust site engine moves lab ;;  # release.json there names the networks of all these
    play/*.py) want site play lean ;;  # play/test_words.mjs looks for its texts
    play/*) want site play ;;
    proofs/verus/*) want verus lean ;;
    proofs/compare/*) want rust lean ;;
    proofs/*.lean | proofs/lakefile.toml | proofs/lean-toolchain | proofs/lake-manifest.json) want lean endings play ;;
    proofs/*) want lean ;;
    *) want "${jobs[@]}" ;;
  esac
done < "$list"
for job in "${jobs[@]}"; do
  case $needed in *" $job "*) echo "$job=true" ;; *) echo "$job=false" ;; esac
done
