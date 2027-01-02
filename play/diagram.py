"""Reads the picture of a board with Claude, for play.py: Sonnet first, and Opus when Sonnet is not sure.

It needs `pip install anthropic`, and `ant auth login` or ANTHROPIC_API_KEY. Each picture is paid for and goes to Anthropic.
"""
import json
import re
import select

MODELS = ("claude-sonnet-5-6", "claude-opus-5-6")
DARK = {"abcdefgh"[x] + str(y + 1) for x in range(8) for y in range(8) if (x + y) % 2 == 0}
LISTS = ("white", "black", "unsure")
# The squares are not limited to the dark ones here: a piece on a light square shows that the board was misread.
SCHEMA = {"type": "object", "properties": {name: {"type": "array", "items": {"type": "string"}} for name in LISTS},
          "required": list(LISTS), "additionalProperties": False}
# Without the last half sentence Opus leaves a piece of unclear color off the board.
PROMPT = ("Draughts diagram: list the pieces by square, kings as Kc3. a1 is the dark corner at the bottom left unless labels say otherwise. "
          "\"unsure\": squares that are hard to read; still place your best guess.")


def check_credits(error):
    # Most of these errors come as a bad request or as a rate limit, and only their text tells them apart.
    if re.search("credit balance|API usage limits|billing_error", str(error)):
        raise ValueError("Your Claude API credits or spending limit are used up. Check Billing in the Claude Console.") from None


def ask(model, picture):
    """What the model sees, or None if it did not finish its answer."""
    try:
        import anthropic
    except ImportError:
        raise ValueError("To read pictures, run “pip install -U anthropic” and start play.py again.") from None
    try:
        answer = anthropic.Anthropic(timeout=30, max_retries=1).messages.create(
            # With more effort the readings were not better, only slower and dearer.
            model=model, max_tokens=16000, output_config={"effort": "low", "format": {"type": "json_schema", "schema": SCHEMA}},
            messages=[{"role": "user", "content": [
                {"type": "image", "source": {"type": "base64", "media_type": "image/jpeg", "data": picture}}, {"type": "text", "text": PROMPT}]}])
    except anthropic.APITimeoutError:
        raise ValueError("Claude did not answer in time. Please try again.") from None
    except anthropic.APIConnectionError:
        raise ValueError("Claude cannot be reached. Check the internet connection.") from None
    except (anthropic.RateLimitError, anthropic.InternalServerError) as error:
        check_credits(error)
        raise ValueError("Claude is busy. Please try again in a minute.") from None
    except (anthropic.AuthenticationError, anthropic.CredentialsError, TypeError) as error:
        # Without any sign-in the package raises a TypeError. An old package raises one, too, for what it does not know yet.
        if isinstance(error, TypeError) and "authentication" not in str(error):
            raise ValueError("To read pictures, run “pip install -U anthropic” and start play.py again.") from error
        raise ValueError("Claude needs a sign-in: run “ant auth login” in a terminal, or set ANTHROPIC_API_KEY.") from None
    except anthropic.AnthropicError as error:
        check_credits(error)
        raise ValueError(str(error)) from error
    if answer.stop_reason != "end_turn":
        return None
    return json.loads(next(block.text for block in reversed(answer.content) if block.type == "text"))


def possible(reading):
    white, black = reading["white"], reading["black"]
    squares = [piece.removeprefix("K") for piece in white + black]
    return (DARK.issuperset(squares) and len(set(squares)) == len(squares) and 1 <= len(white) <= 12 and 1 <= len(black) <= 12
            and not any(piece[0] != "K" and piece[1] == "8" for piece in white) and not any(piece[0] != "K" and piece[1] == "1" for piece in black))


def read(picture, page=None):
    """The position, always with White to move, and the squares to check. None if `page`, the connection of the page that asks, was
    closed first: nobody waits for the position, and Opus would be paid for nothing."""
    readings = []
    for model in MODELS:
        try:
            reading = ask(model, picture)
        except ValueError:
            # What Sonnet saw is better than nothing.
            if not readings:
                raise
            break
        if page and select.select([page], [], [], 0)[0]:
            return None
        if reading and possible(reading):
            readings.append(reading)
            if not reading["unsure"]:
                break
    if not readings:
        raise ValueError("No position was found in the picture.")
    last = readings[-1]
    first, final = ({(side, piece) for side in ("white", "black") for piece in reading[side]} for reading in (readings[0], last))
    unsure = DARK.intersection(square.removeprefix("K") for square in last["unsure"]) | {piece.removeprefix("K") for _, piece in first ^ final}
    return {"fen": f"W:W{','.join(last['white'])}:B{','.join(last['black'])}", "unsure": sorted(unsure)}
