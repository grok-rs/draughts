#!/bin/bash
# What has to be the same on every processor: signature.sh PROGRAM NETWORKS prints the searches of `bench`, with the
# hand-written evaluation and with each kind of network, and the sums of the endgame tables of up to 4 pieces. NETWORKS is
# shashki/nets as networks.py fills it. Works with the old Bash of macOS.
set -euo pipefail
program=$1 networks=$2
work=$(mktemp -d)
trap 'rm -r "$work"' EXIT
for name in none bots/champion1 bots/champion4 bots/champion5-plus web-champion; do
  echo "network: $name"
  if [ "$name" = none ]; then network=(); else network=(--network "$networks/$name.bin"); fi
  "$program" bench 11 ${network[@]+"${network[@]}"} > "$work/bench.txt"
  grep ' nodes  score ' "$work/bench.txt"  # without the last line, which has the speed
done
"$program" tables build --pieces 4 --threads 2 --out "$work/db" > "$work/log.txt"
for pieces in 2 3 4; do echo "$pieces.tbl $(shasum -a 256 < "$work/db/$pieces.tbl")"; done
