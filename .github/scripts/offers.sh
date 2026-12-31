#!/usr/bin/env bash
# Judges the puzzles that a pull request adds to puzzles/offers: offers.sh BASE HEAD, with the tree of HEAD in the current
# folder. TABLES names a folder with the tables of six pieces, NETWORK a network, AUTHOR who has sent it. What `puzzles check`
# says goes to the summary, too. The status is 0 if every puzzle is good.
# The program is the one of the pull request, so the answer counts only if nothing but new files is in it. This says so.
set -euo pipefail
base=$1 head=$2 summary=${GITHUB_STEP_SUMMARY:-/dev/null} folder=puzzles/offers
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
new=() other=() bad=0
while IFS= read -r -d '' kind && IFS= read -r -d '' file; do
  if [[ $kind == A && $file == "$folder"/*.jsonl ]]; then new+=("$file"); else other+=("$kind $file"); fi
done < <(git diff --name-status --no-renames -z "$base...$head")
[ ${#new[@]} -gt 0 ] || { echo "No new file in $folder" | tee -a "$summary"; exit 0; }
for file in "${new[@]}"; do
  # The name goes into messages and commands. A link could lead to any file.
  if ! [[ $file =~ ^$folder/[A-Za-z0-9][A-Za-z0-9_-]*\.jsonl$ ]] || [ -L "$file" ] || [ ! -f "$file" ]; then
    printf 'Not a plain file with a name of letters, digits, - and _: %q\n' "$file" | tee -a "$summary"; bad=1
  fi
done
[ $bad = 0 ] || exit 1
# What was accepted before keeps others away, too.
mkdir -p "$work/before/$folder"
git archive "$base" | tar -x -C "$work/before" --wildcards "$folder/*" 2> /dev/null || true
status=0
puzzles/target/release/puzzles check "${new[@]}" --most 50 --threads "$(nproc)" --collection puzzles/collection.jsonl \
  --accepted "$work/before/$folder" --network "$NETWORK" --tables "$TABLES" > "$work/said" 2>&1 || status=$?
{
  if [ $status = 0 ]; then echo "### Every puzzle is good"; else echo "### Not every puzzle is good"; fi
  echo
  if [ ${#other[@]} -gt 0 ]; then
    echo "**A person has to look:** this changes more than new files in \`$folder\`, so the program that judges may be another one."
    echo
  fi
  names=$(sed -n 's/.*"by" *: *"\([A-Za-z0-9-]*\)".*/\1/p' "${new[@]}" | sort -u | grep -vixF -- "${AUTHOR:-}" | paste -sd ' ' || true)
  if [ -n "$names" ]; then echo "**A person has to look:** \`by\` names somebody else than who has sent this: $names"; echo; fi
  sed "s|$work/before/||g; s/^/    /" "$work/said"  # as code: nothing in it is a link or a heading
} | tee "$work/report" >> "$summary"
# Nothing that is printed here is a command to GitHub.
stop=$(od -An -N16 -tx1 /dev/urandom | tr -d ' \n')
echo "::stop-commands::$stop"; cat "$work/report"; echo "::$stop::"
exit $status
