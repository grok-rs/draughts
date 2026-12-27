# Security

Please report a weakness in private: [Report a vulnerability](https://github.com/grok-rs/draughts/security/advisories/new).
One person reads these reports, so an answer can take some days.

These are the places to look at:

- **Online play.** Somebody plays, renames or deletes for another player, or learns the secret of their browser.
- **The workflows.** A pull request from a fork gets at a secret, or writes to this repository or to the data collection.
- **Files from others.** A game, a network or a table that does more to the page or the engine than fail to open.
- **`play.py`.** Another website, or another computer, gets the board on your computer to do something.

Only `main` and the website are looked after. Please try things on a copy that runs on your own computer, see
[Online play](https://github.com/grok-rs/draughts/blob/main/play/README.md#online-play), and not on the games of other people.

A wrong move or a wrong result is an ordinary issue.
