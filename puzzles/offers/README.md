# Offer a puzzle

Here everybody can send hard puzzles for the [collection](https://shashki-champion-4.vercel.app/puzzles), found with a program or by
themselves. A program checks each one: White has one way to win, no piece is spare, it is hard, and it is new. A person accepts it, and
the website names who has sent it.

## Find

You need Rust and Python. The tables take 2.7 GB and a few minutes, once.

```
python3 play/wasm/networks.py
cd shashki && cargo build --release && target/release/shashki tables build --pieces 6 --out db
cd ../puzzles && cargo build --release
target/release/puzzles fill --hard 0.1 --quiet 0.9 --floor 10 --network ../shashki/nets/web-champion.bin --seed 20261230 --minutes 60 --threads 8 --out found.jsonl
```

Few of the puzzles that it finds are good enough: in a minute with 8 threads it was 1 of 224.

Take a seed of your own, any number: with the same one you find what others have found. `fill --types` asks for certain
types, see [puzzles](../README.md#run). A puzzle of your own is a line with the position and the moves, all of them, also Black's:

```
{"fen":"W:Wc1,h2,...:Bc5,e5,...","moves":["f4-g5","c5:a3",...]}
```

## Check

```
target/release/puzzles check found.jsonl --collection collection.jsonl --accepted offers --network ../shashki/nets/web-champion.bin --by YOUR-NAME --source program --out offers/YOUR-NAME-1.jsonl
```

This says of every puzzle what is good and what is not, and writes the good ones into a file here. `YOUR-NAME` is your name
on GitHub; without `--by` nobody is named. `--source` is `program` or `person`. A line may also have a short note, `"found":"..."`.

## Send

Open a pull request with this one new file and nothing else, at most 50 puzzles, with a title like `Puzzles: five from YOUR-NAME`. The name of
the file has letters, digits, `-` and `_`. The job `offers` checks it again with the same tables, and its summary has the answers.

By sending it you say that the puzzles are not taken from a book, a website or another person, and you give them under the
[MIT licence](../../LICENSE) of this repository. If somebody shows an older source, the puzzle gets that name or goes.

## Review

Everybody may review. The program has checked the rules, so please look at what it cannot see:

- Does the job say **A person has to look**? Then it gives the reason.
- Is it known from a book or a website?
- Is it only a small change of a puzzle that is there?
- Is it worth solving?

If another offer was accepted after the job ran, run the job again before the merge: the two may be the same.

Accepted files wait here. From time to time the owner adds them to the collection with `puzzles join collection.jsonl offers/*.jsonl` and
removes them. It names each puzzle that it leaves out, and why.
