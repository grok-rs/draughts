# The public notebooks

| Notebook | Kind | Question it answers | Time on Kaggle |
|---|---|---|---|
| [quickstart.ipynb](quickstart.ipynb) | tutorial and benchmark | What can the engine do, and how strong is each champion? | about 30 minutes, estimated |
| [train.ipynb](train.ipynb) | a machine learning project from start to end | Can a network learn the game from nothing, and beat its teacher? | about 35 minutes, estimated |
| [research.ipynb](research.ipynb) | research report | What made the network stronger, what did not, and how do we know? | under a minute |

They are published on [Kaggle](https://www.kaggle.com/dromix) and stand here without their output. `kaggle.ipynb` and `colab.ipynb` are
no reading matter: they start a worker of the lab. [look.py](look.py) has the look they share, [pictures/](pictures) the drawings of
each notebook that are too long for a page.

## How a notebook is built

A reader decides in one screen whether to go on. So the answer comes first, then what it rests on, then the details.

1. **Title and question.** One `#` heading, what this is about in two or three sentences, and for whom.
2. **At a glance.** The headline with its numbers, then a small table: question, answer, data, method, measure, hardware and time, what is
   needed to run it again.
3. **Key findings**, five at most. Each is a sentence with its number and margin, and a link to the section that shows it.
4. **Contents**, with links.
5. **Setup.** Three cells at most: get the code; *all* settings that a reader may want to change in one cell, each with a remark, seeds
   included; versions and hardware. No other cell hides a constant that changes a result.
6. **Background.** What a newcomer has to know: the rules in a minute, the words used here, and the measure of success *before* the first result.
7. **Data.** Where it comes from and from when, a dictionary of its fields, checks of its quality with what they found, and a first look at it.
8. **Method.** The baseline, the rule by which a result counts, and what the test can and cannot see.
9. **Results**, grouped under a few headings and not one after another as they happened.
10. **Limits.** What could be wrong with this, the most serious first.
11. **Conclusions and next steps**, answers to the question of the top, and what is open.
12. **Appendix**: full tables, how to run it again, what changed in each version, references.

## Every result has the same form

- The heading says what it is about. Under it stands **the question** in one line.
- One or two sentences on what was done, then the picture. Its title is the finding, its second line says what is drawn.
- **Finding:** one sentence in bold with number and margin. Then what it means, and after "But" what speaks against it.

## Rules for the code

- Reading from top to bottom is running from top to bottom. *Restart and run all* works, with the same numbers where a seed can give that.
- A cell does one thing and has at most about 25 lines. What is longer goes to `pictures/`, with a docstring.
- Cells that only draw are folded on Kaggle. Cells that teach stay open and are written to be read.
- Numbers in the text come from the run, or name their source and date. Words that depend on a result are made from it.
- Slow steps say how long they take, show progress, and check what they made with an `assert`.
