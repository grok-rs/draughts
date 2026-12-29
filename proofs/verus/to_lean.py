#!/usr/bin/env python3
"""Translates the rules that the Verus proofs use into Lean, where `../Shashki/Link.lean` proves them equal to `Rules.lean`.

    to_lean.py            writes ../Shashki/VerusRules.lean
    to_lean.py --check    fails if that file is not what would be written

It reads the specification functions of `rules.rs`, `fine` of `legal.rs` and the start position of `bitboard.rs`. It knows
only the constructs found there and stops at any other.

`bool` becomes `Prop`, `int` `Int`, `nat` `Nat`, `u32` `BitVec 32`. `../Shashki/Verus.lean` defines the rest. A function
with `when` is `anything` where that condition fails, as in Verus.
"""

import re
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
OUT = HERE.parent / "Shashki" / "VerusRules.lean"
PROOFS_FROM = "// ---- The recursions above end ----"

TOKEN = re.compile(
    r"\s+|//[^\n]*|(?P<t>&&&|\|\|\||==>|<==>|&&|\|\||==|!=|<=|>=|<<|>>|->|=>|::|0x[0-9A-Fa-f_]+(?:u32)?|\d+(?:int|nat|u32)?|\w+|[^\w\s])"
)
TYPES = {"int": "Int", "nat": "Nat", "u32": "U32", "bool": "Prop", "Option<int>": "Option Int", "Seq<int>": "List Int"}
# What the rules ask of a sequence: Verus name, Lean name, type.
OF_SEQUENCES = {"len": ("List.length", "nat"), "first": ("first", "int"), "drop_first": ("dropFirst", "Seq<int>")}
KEYWORDS = {"end", "from", "at", "where", "open", "then", "fun", "have", "show"}

# Binary operators by strength, weakest first.
LEVELS = [["==>"], ["||"], ["&&"], ["==", "!=", "<", "<=", ">", ">="], ["|"], ["&"], ["<<", ">>"], ["+", "-"], ["*", "/", "%"]]


def name(x):
    return f"«{x}»" if x in KEYWORDS else x


class Parser:
    def __init__(self, text, structs=None, functions=None):
        self.t, at = [], 0
        while at < len(text):
            m = TOKEN.match(text, at)
            at = m.end()
            if m.group("t"):
                self.t.append(m.group("t"))
        self.i = 0
        self.structs = {} if structs is None else structs
        self.functions = {} if functions is None else functions
        self.recursive = False

    # ---- Tokens ----

    def peek(self, k=0):
        return self.t[self.i + k] if self.i + k < len(self.t) else ""

    def take(self, want=None):
        t = self.peek()
        if not t or (want and t != want):
            raise SyntaxError(f"expected {want}, found {' '.join(self.t[self.i:self.i + 12])}")
        self.i += 1
        return t

    def has(self, t):
        if self.peek() == t:
            self.i += 1
            return True
        return False

    def type(self):
        t = self.take()
        if self.has("<"):
            t += "<" + self.type() + ">"
            self.take(">")
        if t not in TYPES and t not in self.structs:
            raise SyntaxError(f"unknown type {t}")
        return t

    def skip_attributes(self):
        while self.has("#"):
            self.take("[")
            while self.take() != "]":
                pass

    # ---- Expressions: (Lean text, type); a number without a type has the type "number" ----

    def expr(self, env):
        if self.peek() in ("&&&", "|||"):
            mark = self.peek()
            parts = []
            while self.has(mark):
                parts.append(self.boolean(env))
            if self.peek() in ("&&&", "|||"):
                raise SyntaxError("&&& and ||| mixed")
            return "(" + (" ∧ " if mark == "&&&" else " ∨ ").join(parts) + ")", "bool"
        return self.binary(env, 0)

    def boolean(self, env):
        text, kind = self.expr(env)
        self.same(kind, "bool")
        return text

    def same(self, a, b):
        if a != b and not (a == "number" and b in ("int", "nat", "u32")) and not (a == "none" and b.startswith("Option")):
            raise SyntaxError(f"{a} in place of {b} near {' '.join(self.t[max(0, self.i - 12):self.i])}")

    def as_int(self, text, kind):
        if kind == "nat":
            return f"({text} : Int)"
        self.same(kind, "int")
        return f"({text} : Int)" if kind == "number" else text

    def binary(self, env, level):
        if level == len(LEVELS):
            return self.cast(env)
        # `#[trigger]` is a hint for the solver. It covers what follows, so it may be dropped.
        self.skip_attributes()
        if self.peek() in ("forall", "exists"):
            return self.quantifier(env)
        left = self.binary(env, level + 1)
        ops = LEVELS[level]
        if ops == ["==>"]:
            if self.has("==>"):
                right = self.binary(env, level)
                self.same(left[1], "bool"), self.same(right[1], "bool")
                return f"({left[0]} → {right[0]})", "bool"
            return left
        chain = []
        while self.peek() in ops:
            op = self.take()
            right = self.binary(env, level + 1)
            if op in ("||", "&&"):
                self.same(left[1], "bool"), self.same(right[1], "bool")
                if op == "&&" and self.recursive:
                    # The same as `∧`, and lets Lean use the left side to see that the recursion ends.
                    left = f"(∃ _ : {left[0]}, {right[0]})", "bool"
                else:
                    left = f"({left[0]} {'∧' if op == '&&' else '∨'} {right[0]})", "bool"
            elif level == 3:
                chain.append(self.compare(op, left, right))
                left = right
            elif op in ("|", "&"):
                kind = left[1] if left[1] != "number" else right[1]
                self.same("u32", kind), self.same(left[1], "u32"), self.same(right[1], "u32")
                left = f"({left[0]} {op * 3} {right[0]})", "u32"
            elif op in ("<<", ">>"):
                self.same("u32", left[1]), self.same("u32", right[1])
                left = f"({'shl' if op == '<<' else 'shr'} {left[0]} {right[0]})", "u32"
            else:
                # Arithmetic of specifications is that of whole numbers; `/` and `%` round as in Lean.
                left = f"({self.as_int(*left)} {op} {self.as_int(*right)})", "int"
        return (f"({' ∧ '.join(chain)})", "bool") if chain else left

    def compare(self, op, left, right):
        sign = {"==": "=", "!=": "≠", "<=": "≤", ">=": "≥"}.get(op, op)
        a, b = left[1], right[1]
        if op not in ("==", "!=") and "bool" in (a, b):
            raise SyntaxError("order of truth values")
        if {a, b} == {"int", "nat"}:
            return f"{self.as_int(*left)} {sign} {self.as_int(*right)}"
        if a == "number":
            self.same(a, b)
            if b == "number":
                raise SyntaxError("two numbers without a type")
        else:
            self.same(b, a)
        return f"{left[0]} {sign} {right[0]}"

    def quantifier(self, env):
        word = self.take()
        self.take("|")
        env, names = dict(env), []
        while not self.has("|"):
            x = self.take()
            self.take(":")
            env[x] = self.type()
            names.append(f"({name(x)} : {TYPES.get(env[x], env[x])})")
            self.has(",")
        self.skip_attributes()
        return f"({'∀' if word == 'forall' else '∃'} {' '.join(names)}, {self.boolean(env)})", "bool"

    def cast(self, env):
        text, kind = self.unary(env)
        while self.has("as"):
            to = self.take()
            if to == "nat" and kind == "int":
                text, kind = f"(nat {text})", "nat"
            elif to == "u32" and kind == "int":
                text, kind = f"(u32 {text})", "u32"
            else:
                raise SyntaxError(f"{kind} as {to}")
        return text, kind

    def unary(self, env):
        self.skip_attributes()
        if self.has("!"):
            text, kind = self.unary(env)
            if kind not in ("bool", "u32"):
                raise SyntaxError(f"! of {kind}")
            return (f"(¬ {text})" if kind == "bool" else f"(~~~{text})"), kind
        if self.has("-"):
            text, kind = self.unary(env)
            return f"(-{self.as_int(text, kind)})", "int"
        return self.postfix(env)

    def postfix(self, env):
        text, kind = self.atom(env)
        while True:
            if self.has("."):
                field = self.take()
                if kind == "Seq<int>":
                    self.take("("), self.take(")")
                    function, kind = OF_SEQUENCES[field]
                    text = f"({function} {text})"
                    continue
                kind = self.structs[kind][field]
                text = f"{text}.{name(field)}"
            elif self.peek() == "->" and kind == "Option<int>":
                self.take(), self.take("0")
                text, kind = f"(get {text})", "int"
            elif self.peek() == "is" and kind == "Option<int>":
                self.take(), self.take("Some")
                text, kind = f"({text} ≠ none)", "bool"
            elif kind == "seq" and self.has("["):
                index = self.expr(env)
                self.take("]")
                text, kind = f"(at' {text} {self.as_int(*index)})", "int"
            else:
                return text, kind

    def block(self, env):
        """`{ let x = ...; value }`"""
        self.take("{")
        env, lets = dict(env), ""
        while self.has("let"):
            x = self.take()
            self.take("=")
            value, kind = self.expr(env)
            self.take(";")
            if kind == "number":
                raise SyntaxError("a number without a type")
            env[x] = kind
            lets += f"let {name(x)} := {value}; "
        text, kind = self.expr(env)
        self.take("}")
        return (f"({lets}{text})" if lets else text), kind

    def join(self, a, b):
        """The type of two branches."""
        if a in ("number", "none"):
            a, b = b, a
        self.same(b, a)
        return a

    def atom(self, env):
        t = self.take()
        if t == "(":
            text, kind = self.expr(env)
            self.take(")")
            return text, kind
        if t == "{":
            self.i -= 1
            return self.block(env)
        if t == "if":
            condition = self.boolean(env)
            yes = self.block(env)
            self.take("else")
            no = self.atom(env) if self.peek() == "if" else self.block(env)
            return f"(if {condition} then {yes[0]} else {no[0]})", self.join(yes[1], no[1])
        if t == "match":
            return self.match(env)
        if t in ("true", "false"):
            return t.capitalize(), "bool"
        if m := re.fullmatch(r"(0x[0-9A-Fa-f_]+?|\d+)(int|nat|u32)?", t):
            number, kind = m.group(1).replace("_", ""), m.group(2)
            return (f"({number} : {TYPES[kind]})", kind) if kind else (number, "number")
        if t == "seq":
            self.take("!"), self.take("[")
            parts = []
            while not self.has("]"):
                parts.append(self.as_int(*self.expr(env)))
                self.has(",")
            return f"[{', '.join(parts)}]", "seq"
        if t == "None":
            return "none", "none"
        if t == "Some":
            self.take("(")
            value = self.as_int(*self.expr(env))
            self.take(")")
            return f"(some {value})", "Option<int>"
        if t in env:
            return name(t), env[t]
        if t in self.structs and self.peek() == "{":
            return self.literal(t, env)
        if t in self.functions:
            params, result = self.functions[t]
            if params is None:
                return t, result
            self.take("(")
            args = []
            for k, want in enumerate(params):
                text, kind = self.expr(env)
                self.same(kind, want)
                args.append(text)
                if not self.has(",") and k + 1 < len(params):
                    raise SyntaxError(f"too few arguments of {t}")
            self.take(")")
            return f"({t} {' '.join(args)})", result
        raise SyntaxError(f"unknown: {t} {' '.join(self.t[self.i:self.i + 8])}")

    def literal(self, struct, env):
        self.take("{")
        parts = {}
        while not self.has("}"):
            field = self.take()
            text, kind = self.expr(env) if self.has(":") else (name(field), env[field])
            self.same(kind, self.structs[struct][field])
            parts[field] = text
            self.has(",")
        if set(parts) != set(self.structs[struct]):
            raise SyntaxError(f"fields of {struct}")
        return "({ " + ", ".join(f"{name(f)} := {x}" for f, x in parts.items()) + f" }} : {struct})", struct

    def match(self, env):
        what, kind = self.expr(env)
        self.same(kind, "Option<int>")
        self.take("{")
        arms, result = {}, "none"
        while not self.has("}"):
            inner, arm = env, self.take()
            if arm == "Some":
                self.take("(")
                x = self.take()
                self.take(")")
                inner = {**env, x: "int"}
                pattern = f"some {name(x)}"
            elif arm == "None":
                pattern = "none"
            else:
                raise SyntaxError(f"pattern {arm}")
            self.take("=>")
            text, kind = self.expr(inner)
            self.has(",")
            if arm in arms:
                raise SyntaxError("the same pattern twice")
            arms[arm] = f"| {pattern} => {text}"
            result = kind if result == "none" else self.join(result, kind)
        if set(arms) != {"Some", "None"}:
            raise SyntaxError("patterns of match")
        # The name of the equation lets Lean use it to see that a recursion ends.
        return f"(match {'_h : ' if self.recursive else ''}{what} with {arms['Some']} {arms['None']})", result

    # ---- Items ----

    def items(self):
        """All items up to the end, as Lean text. Functions with `decreases` that call each other have to be neighbours."""
        later = {x for word, x in zip(self.t, self.t[1:]) if word in ("fn", "const")}
        out, waiting = [], []
        while self.i < len(self.t):
            self.skip_attributes()
            self.has("pub"), self.has("open")
            word = self.take()
            if word == "struct":
                out.append(self.struct())
                continue
            if word != "spec":
                raise SyntaxError(f"not a specification: {word} {self.peek()}")
            if self.has("const"):
                x = self.take()
                self.take(":")
                kind = self.type()
                self.take("=")
                value, found = self.expr({})
                self.same(found, kind)
                self.take(";")
                self.functions[x] = None, kind
                out.append(f"def {x} : {TYPES[kind]} := {value}")
            else:
                waiting.append(self.function_head())
            # A function waits until all that it uses has been read.
            if waiting and all(c in self.functions for w in waiting for c in self.t[w[0] : w[4]] if c in later):
                out.append(self.group(waiting))
                waiting = []
        if waiting:
            raise SyntaxError("a function calls one that is not here")
        return out

    def struct(self):
        x = self.take()
        self.take("{")
        fields = {}
        while not self.has("}"):
            self.take("pub")
            field = self.take()
            self.take(":")
            fields[field] = self.type()
            self.has(",")
        self.structs[x] = fields
        return f"@[ext] structure {x} where\n" + "\n".join(f"  {name(f)} : {TYPES.get(k, k)}" for f, k in fields.items())

    def function_head(self):
        """Reads up to the body and steps over that: (start of the body, name, parameters, clauses, end)."""
        self.take("fn")
        x = self.take()
        self.take("(")
        params = {}
        while not self.has(")"):
            p = self.take()
            self.take(":")
            params[p] = self.type()
            self.has(",")
        self.take("->")
        self.functions[x] = list(params.values()), self.type()
        decreases, when = [], None
        if self.has("decreases"):
            while self.peek() not in ("when", "via", "{"):
                decreases.append(self.expr(params))
                self.has(",")
        if self.has("when"):
            when = self.boolean(params)
        if self.has("via"):
            self.take()  # the proof in Verus that the recursion ends
        start, depth = self.i, 0
        while True:
            t = self.take()
            depth += (t == "{") - (t == "}")
            if depth == 0:
                return start, x, params, (decreases, when), self.i

    def group(self, functions):
        texts = []
        end = self.i
        for start, x, params, (decreases, when), stop in functions:
            self.i, self.recursive = start, bool(decreases)
            result = self.functions[x][1]
            body, kind = self.block(params)
            self.same(kind, result)
            if self.i != stop:
                raise SyntaxError(f"the body of {x}")
            if x in self.t[start:stop] and not decreases:
                raise SyntaxError(f"{x} calls itself without `decreases`")
            if when:
                body = f"if _h : {when} then {body} else anything"
            names = " ".join(f"({name(p)} : {TYPES.get(k, k)})" for p, k in params.items())
            text = f"def {x} {names} : {TYPES.get(result, result)} :=\n  {body}"
            if decreases:
                text += f"\ntermination_by {'(' + ', '.join(d for d, _ in decreases) + ')'}\ndecreasing_by all_goals recursion_ends"
            texts.append(text)
        self.i, self.recursive = end, False
        return texts[0] if len(texts) == 1 else "mutual\n" + "\n\n".join(texts) + "\nend"


HEAD = """import Shashki.Verus
/-!
# The rules of `verus/rules.rs`

Written by `verus/to_lean.py`. Do not edit; `Link.lean` proves that these are the rules of `Rules.lean`.
-/
set_option linter.unusedVariables false

namespace VerusRules
open Verus
open scoped Classical
noncomputable section
"""

# Needed to accept the recursions, and checked by Lean like any other proof.
ROOM = """theorem step_comes_nearer : ∀ d ∈ [(0 : Int), 1, 2, 3], ∀ s ∈ (List.range 32).map Int.ofNat,
    ∀ t, step d s = some t → room d t < room d s := by
  have h : ∀ d ∈ [(0 : Int), 1, 2, 3], ∀ s ∈ (List.range 32).map Int.ofNat,
      (step d s).all (fun t => room d t < room d s) = true := by decide +kernel
  intro d hd s hs t ht
  simpa [ht] using h d hd s hs

theorem room_shrinks {d s t : Int} (h : (0 ≤ d ∧ d < 4) ∧ (0 ≤ s ∧ s < 32)) (ht : step d s = some t) :
    room d t < room d s := by
  refine step_comes_nearer d ?_ s ?_ t ht
  · simp only [List.mem_cons, List.not_mem_nil, or_false]; omega
  · simp only [List.mem_map, List.mem_range]; exact ⟨s.toNat, by omega, by simp; omega⟩

theorem one_less {n : Nat} (h : n > 0) : nat ((n : Int) - 1) < n := by
  unfold nat; split <;> omega

macro "recursion_ends" : tactic => `(tactic| first
  | (apply room_shrinks <;> assumption)
  | (apply Prod.Lex.left; apply one_less; assumption)
  | (apply Prod.Lex.right; decide)
  | (apply dropFirst_shorter; assumption))"""


def between(text, file):
    """The text of the rules: up to the proofs about them."""
    body = text[text.index("verus! {") + len("verus! {") :]
    if body.count(PROOFS_FROM) != 1:
        raise SyntaxError(f"{file}: no line `{PROOFS_FROM}`")
    return body[: body.index(PROOFS_FROM)]


def translate():
    rules = (HERE / "rules.rs").read_text()
    fine = re.findall(r"^pub open spec fn fine\(.*?^}\n", (HERE / "legal.rs").read_text(), re.S | re.M)
    start = re.findall(r"^pub const (WHITE_START|BLACK_START): u32 = /\*@\*/(0x\w+)/\*@\*/", (HERE / "bitboard.rs").read_text(), re.M)
    if len(fine) != 1 or len(start) != 2:
        raise SyntaxError("`fine` or the start position is not where it was")
    text = between(rules, "rules.rs") + fine[0] + "".join(f"pub spec const {x}: u32 = {value};\n" for x, value in start)
    out = Parser(text).items()
    after = next(i for i, x in enumerate(out) if x.startswith("def room ")) + 1
    out.insert(after, ROOM)
    return HEAD + "\n" + "\n\n".join(out) + "\n\nend\n\nend VerusRules\n"


def is_current():
    return OUT.exists() and OUT.read_text() == translate()


if __name__ == "__main__":
    if "--check" in sys.argv:
        sys.exit(None if is_current() else f"{OUT.name} is out of date: run {Path(__file__).name}")
    OUT.write_text(translate())
