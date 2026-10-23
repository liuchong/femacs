"""Per-file inventory and mechanical equivalence check for the femacs port.

    python3 tools/extract-abi.py emacs/src/NAME.c            # checklist
    python3 tools/extract-abi.py --check emacs/src/NAME.c femacs/src/NAME.rs
    python3 tools/extract-abi.py --all                       # every pair found

The inventory comes from `tools/cinventory.py`, which strips comments, honours
`#if 0` dead branches and parses declarations properly; both sides of a check use
the same rules.

`--check` is deliberately strict, because a checker that only compares name sets
accepts a file of empty stubs.  It fails on:

  * a missing function, subr, macro, type, struct field or file-scope object;
  * a `DEFUN` whose Lisp name, argument limits or docstring digest changed;
  * a macro whose body digest changed;
  * a constant whose value changed;
  * a struct whose field order, names or bitfield widths changed;
  * a Rust function whose body is empty or a stub (`todo!`, `unimplemented!`,
    `panic!` as the whole body);
  * a line count that drifted by more than 5%.

What it cannot check (by construction) is behavioural equivalence; that is the
job of the ERT suite, the differential runs and the layout assertions.
"""

from __future__ import annotations

import argparse
import fnmatch
import importlib.util
import json
import re
import sys
from collections import Counter
from pathlib import Path

HERE = Path(__file__).resolve().parent
BAR = "# " + "-" * 70


def load(name: str = "cinventory"):
    spec = importlib.util.spec_from_file_location(name, HERE / f"{name}.py")
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


ci = load()

R_FN = re.compile(r"^\s*(?:pub\s+)?(?:const\s+)?(?:unsafe\s+)?(?:extern\s+\"C\"\s+)?fn\s+"
                  r"(?P<name>[A-Za-z_]\w*)", re.M)
R_FN_BODY = re.compile(r"\bfn\s+(?P<name>[A-Za-z_]\w*)[^{;]*\{(?P<body>[^{}]*)\}",
                       re.S)
R_MACRO = re.compile(r"macro_rules!\s*(?P<name>[A-Za-z_]\w*)", re.M)
R_STRUCT = re.compile(r"(?:pub\s+)?(?:unsafe\s+)?(?:struct|union)\s+(?P<name>[A-Za-z_]\w*)"
                      r"[^{;]*\{(?P<body>[^{}]*)\}", re.S)
# Several fields may share one physical line (`pub documentation: Lisp_Object, pub
# interactive_form: Lisp_Object,` in emacs-module.rs's `Lisp_Module_Function`), and a
# line-anchored rule read only the first of them - two `missing field` rows on a struct that
# was complete (docs/status.md 3.555).  A field is recognised by what precedes it instead:
# the body's start, a `{`, a `,` or a `;`.  That is also what keeps the punctuation inside a
# field's type (`Option<unsafe extern "C" fn(*mut c_void, c_int)>`) from reading as fields.
# A field may also be preceded by an attribute's closing bracket: P-51 carries a dead C arm's
# field as `#[cfg (feature = "...")] pub name: T,`, and without this alternative the field is
# invisible to the check (measured on lwlib-widget.h: all five of `_widget_value`'s conditional
# fields reported missing while the mirror carried every one of them, docs/status.md 3.577).
R_FIELD = re.compile(r"(?:\A|[{,;]|\])\s*(?:pub\s+)?(?:r#)?(?P<name>[A-Za-z_]\w*)\s*:", re.M)
# `(?:r#)?` as in R_FIELD: C's `static char *in;` is only `r#in` in Rust, and the gate used to
# report the object as missing (status 3.126's second tool finding).
R_STATIC = re.compile(r"\b(?:pub\s+)?(?:static|const)\s+(?:mut\s+)?(?:r#)?"
                      r"(?P<name>[A-Za-z_]\w*)")
R_CONST_NAME = re.compile(r"\b(?:pub\s+)?const\s+(?:r#)?(?P<name>[A-Za-z_]\w*)\s*:\s*[^=]+?=", re.S)


def scan_const_value(text: str, start: int) -> str | None:
    """The initialiser from START to the terminating `;`, with string and char
    literals kept verbatim: a `;` inside one does not end the value (review B, F6)."""
    out, i, n = [], start, len(text)
    while i < n:
        ch = text[i]
        if ch == '"':
            j = i + 1
            while j < n:
                if text[j] == "\\":
                    j += 2
                    continue
                if text[j] == '"':
                    j += 1
                    break
                j += 1
            out.append(text[i:j])
            i = j
            continue
        if ch == "'":
            m = re.match(r"'(?:\\.|[^\\'])'", text[i:])
            if m:
                out.append(m.group(0))
                i += m.end()
                continue
        if ch == ";":
            break
        out.append(ch)
        i += 1
    value = "".join(out).strip()
    return value or None


def constants_of(text: str) -> dict[str, str]:
    """Every `const NAME: T = VALUE;` with the value exactly as written (whitespace
    collapsed only outside literals)."""
    out: dict[str, str] = {}
    for m in R_CONST_NAME.finditer(text):
        value = scan_const_value(text, m.end())
        if value is not None:
            out.setdefault(m.group("name"), re.sub(r"\s+", " ", value).strip())
    return out
def rust_enum_variants(flat: str) -> dict[str, str]:
    """Every Rust `enum` variant: name -> value text ("" when it has none).

    `flat` is the normalised (comment-free) view, so splitting the body on commas at
    bracket depth 0 is enough to separate variants, including `#[cfg (...)]` attributes
    and generic arguments.
    """
    out: dict[str, str] = {}
    for m in re.finditer(r"\benum\s+[A-Za-z_]\w*\s*\{", flat):
        depth, i, n = 1, m.end(), len(flat)
        while i < n and depth:
            ch = flat[i]
            if ch in "{[(":
                depth += 1
            elif ch in "}])":
                depth -= 1
                if depth == 0:
                    break
            i += 1
        body = flat[m.end():i]
        parts, cur, d = [], "", 0
        for ch in body:
            if ch in "([{<":
                d += 1
            elif ch in ")]}>":
                d -= 1
            if ch == "," and d == 0:
                parts.append(cur)
                cur = ""
            else:
                cur += ch
        parts.append(cur)
        for part in parts:
            mm = re.match(r"^\s*([A-Za-z_]\w*)\s*(?:=\s*(.+?))?\s*$", part, re.S)
            if mm and mm.group(1) not in ("pub", "enum"):
                out.setdefault(mm.group(1), (mm.group(2) or "").strip())
    return out


# C's macro bodies and the port's macro bodies spell the same identifiers, with a few
# documented differences, so a macro body that drops a field/helper/literal is visible
# as a missing token (review B's M2/M3/M5/M6/M8/M9/M10 class).  Numbers count: `40` is
# part of GET_OVERLAYS_AT's meaning.
MACRO_TOKEN_SKIP = {
    # C syntax that either language spells differently or that a body may not need
    "struct", "union", "enum", "const", "static", "void", "int", "char", "long", "short",
    "unsigned", "signed", "bool", "sizeof", "if", "else", "while", "for", "do", "return",
    "offsetof", "defined", "u", "l", "ul", "ll",
}
# The same identity, spelled differently by the two languages.
# Type and keyword tokens are spelled differently by the two languages when they appear at
# all (C needs them for declarations and casts, Rust often infers), so they are skipped on
# both sides of a body comparison.  Procedure names, field names and literals still count.
MACRO_TOKEN_SKIP |= {
    # C's fixed-width integer names are the same class as the Rust spellings already listed
    # below (`u8`/`i64`/...): the two languages name one type differently, so a body that omits
    # the declaration keeps matching (status 3.304; requested by the xterm lane, which was
    # writing a bookkeeping line at each site instead).
    "int8_t", "uint8_t", "int16_t", "uint16_t", "int32_t", "uint32_t", "int64_t", "uint64_t",
    "lisp_object", "emacs_int", "emacs_uint", "lispsym_count", "ptrdiff_t", "size_t",
    "intmax_t", "uintmax_t", "intptr_t", "uintptr_t", "bits_word", "modiff_count",
    "specpdl_ref", "c_int", "c_uint", "c_char", "usize", "isize", "i64", "u64", "i32",
    "u32", "u8", "i16", "u16", "f32", "f64",
    "register", "extern", "inline", "volatile", "typedef", "constexpr", "auto",
}
# Both sides are canonicalised, because a C token may be spelled several ways in Rust (C's
# `x != NULL` becomes `!x.is_null ()` as often as `x != null_mut ()`).
MACRO_TOKEN_EQUIV = {}
for _group in (
    ("offsetof", "offset_of"),
    ("ptrdiff_t", "isize"),
    ("size_t", "usize"),
    ("intptr_t", "isize"),
    ("uintptr_t", "usize"),
    ("null", "null_mut", "is_null"),
    ("unsigned", "c_uint"),
    ("double", "c_double"),
    ("float", "c_float"),
):
    for _spelling in _group:
        MACRO_TOKEN_EQUIV[_spelling] = _group[0]


# `docs/ports/token-aliases.tsv`: token families that denote one operation but are
# spelled differently by the two languages (C's `memcpy` and the port's
# `std::ptr::copy_nonoverlapping`, C's `va_arg` and the port's `next_arg`).  A family
# does two things: both sides canonicalise to the family's canonical spelling for the
# set-based body checks, and the family gets an *occurrence* check -- the port must use
# it at least as often as the C body does.  The occurrence check closes review D's F2:
# a note that merely allowed `memcpy` to be absent let a body with all three of
# `doprnt`'s output copies deleted pass both `--check` and `build-tu`.
TOKEN_ALIASES: dict = {}
TOKEN_ALIAS_EQUIV: dict = {}
TOKEN_ALIAS_WARNINGS: list = []



# `docs/ports/function-aliases.tsv`: C functions the port spells under more than one name (C's own
# `#if`/`#else` around a declarator, or a `#define` that renames).  `--check` tries each listed
# port name as a candidate body, the same way it already tries one definition per arm.
FUNCTION_ALIASES: dict[tuple[str, str], list[str]] = {}


def load_function_aliases(path: Path) -> None:
    FUNCTION_ALIASES.clear()
    if not path.is_file():
        return
    for line in path.read_text(encoding="utf-8").splitlines():
        if not line.strip() or line.startswith("#"):
            continue
        fields = line.split("\t")
        if len(fields) < 3:
            continue
        FUNCTION_ALIASES[(fields[0], fields[1])] = fields[2].split()

def load_token_aliases(path: Path) -> None:
    """Read the families (`canonical<TAB>spelling,spelling<TAB>reason`)."""
    TOKEN_ALIASES.clear()
    TOKEN_ALIAS_EQUIV.clear()
    del TOKEN_ALIAS_WARNINGS[:]
    if not path.is_file():
        return
    for line in path.read_text(encoding="utf-8").splitlines():
        if not line.strip() or line.lstrip().startswith("#"):
            continue
        parts = line.split("\t")
        if len(parts) < 2:
            continue
        canon = parts[0].strip().lower()
        spellings = {x.strip().lower() for x in parts[1].split(",") if x.strip()}
        if not canon or not spellings:
            continue
        spellings.add(canon)
        TOKEN_ALIASES[canon] = spellings
        for one in sorted(spellings):
            other = TOKEN_ALIAS_EQUIV.get(one)
            if other is not None and other != canon:
                TOKEN_ALIAS_WARNINGS.append(
                    f"token {one!r} is claimed by both {other!r} and {canon!r}")
            TOKEN_ALIAS_EQUIV[one] = canon


def canon_token(low: str) -> str:
    """One spelling per token family: the aliases file first, then MACRO_TOKEN_EQUIV."""
    return TOKEN_ALIAS_EQUIV.get(low) or MACRO_TOKEN_EQUIV.get(low, low)

# `docs/ports/macro-body-notes.tsv`: C macros whose Rust body legitimately cannot
# mention one of the C body's tokens (a recorded deviation with a reason).
def read_excluded_objects(path: Path) -> dict[str, dict[str, str]]:
    """`<reference path>\t<object>\t<reason>` rows: a C header's file-scope object a mirror
    deliberately does not carry, because the name's definition is the unit's own (status 3.900).
    Keyed by the reference path as the check sees it (`src/xterm.h`), then by object name."""
    out: dict[str, dict[str, str]] = {}
    if not path.is_file():
        return out
    for line in path.read_text(encoding="utf-8").splitlines():
        if not line.strip() or line.startswith("#"):
            continue
        parts = line.split("\t")
        if len(parts) >= 3:
            out.setdefault(parts[0].strip(), {})[parts[1].strip()] = parts[2].strip()
    return out


def read_macro_notes(path: Path) -> list[tuple[str, set[str]]]:
    """(name pattern, allowed tokens) rows; a `*` token allows any token, and the
    pattern may be a shell glob (`DEFVAR_*`), so a whole family is one recorded row."""
    out: list[tuple[str, set[str]]] = []
    if not path.is_file():
        return out
    for line in path.read_text(encoding="utf-8").splitlines():
        if not line.strip() or line.startswith("#"):
            continue
        parts = line.split("\t")
        if len(parts) >= 3:
            toks = {x.strip().lower() for x in parts[1].split(",") if x.strip()}
            out.append((parts[0], toks))
    return out


# The reference text of one file is asked for hundreds of times: `c_body_text` and
# `body_is_empty` are called once per C function `compare` walks, and each call used to re-run
# the whole-file scans (`blank_comments` walks the file character by character, `blank_literals`
# walks it again, `function_spans`/`defun_spans` parse it, `dead_branch_map` re-evaluates every
# `#if`).  That is quadratic in the file's size, and on `emacs/src/xdisp.c` (39,805 lines) it
# was the gate's own worst case: a 3,000-line slice took 8.6 s, 6,000 took 26.7 s, 12,000 took
# 74.1 s, and the whole file did not finish inside ten minutes (450 MB resident) - which is why
# `femacs-build gate-fast`'s inventory step was reported as ending without its summary (status 3.117).
# The memos are keyed by the *text object*, and the entry keeps a reference to that object so a
# recycled `id` can never answer for a different file.  They are bounded: one `Lines` holds five
# copies of its text, so eight entries stay inside a few tens of MB even for xdisp.c.
_LINES_MEMO: dict[tuple[int, int], tuple[str, Any]] = {}
_SPANS_MEMO: dict[tuple[int, int], tuple[str, list[dict]]] = {}
_MEMO_MAX = 8


def _lines_for(text: str):
    """`ci.Lines (text)`, memoized per text object (see above)."""
    key = (id(text), len(text))
    hit = _LINES_MEMO.get(key)
    if hit is not None and hit[0] is text:
        return hit[1]
    lines = ci.Lines(text)
    if len(_LINES_MEMO) >= _MEMO_MAX:
        _LINES_MEMO.clear()
    _LINES_MEMO[key] = (text, lines)
    return lines


_ROWS_MEMO: dict[tuple[int, int], tuple[str, list[str]]] = {}


def _rows_for(text: str) -> list[str]:
    """`text.split ("\\n")`, memoized for the same reason as `_lines_for`.

    Both body lookups split the *whole* file once per function, and a 39,805-line split per
    function was what still scaled worse than the file size after the first two memos went in
    (6,000 lines 11 s, 12,000 34 s).
    """
    key = (id(text), len(text))
    hit = _ROWS_MEMO.get(key)
    if hit is not None and hit[0] is text:
        return hit[1]
    rows = text.split("\n")
    if len(_ROWS_MEMO) >= _MEMO_MAX:
        _ROWS_MEMO.clear()
    _ROWS_MEMO[key] = (text, rows)
    return rows


_TEXT_MEMO: dict[Path, str] = {}


def _text_for(c_path: Path) -> str:
    """The reference file's text, memoized by path.

    `body_is_empty` runs once per C function (and once per subr) from `compare`, and it used to
    read the file again on every call - which also defeated the memos above, because each read
    is a new string object.  Of the 341 `blank_comments` calls one 6,000-line check made, 82
    came from this one line (status 3.117).  The reference tree is read-only for the whole run,
    so the text cannot go stale under it; the port's own sources are never cached.
    """
    text = _TEXT_MEMO.get(c_path)
    if text is None:
        if len(_TEXT_MEMO) >= _MEMO_MAX:
            _TEXT_MEMO.clear()
        text = c_path.read_text(encoding="utf-8", errors="replace")
        _TEXT_MEMO[c_path] = text
    return text


def _spans_for(text: str) -> list[dict]:
    """`ci.function_spans (text) + ci.defun_spans (text)`, memoized the same way."""
    key = (id(text), len(text))
    hit = _SPANS_MEMO.get(key)
    if hit is not None and hit[0] is text:
        return hit[1]
    spans = ci.function_spans(text) + ci.defun_spans(text)
    if len(_SPANS_MEMO) >= _MEMO_MAX:
        _SPANS_MEMO.clear()
    _SPANS_MEMO[key] = (text, spans)
    return spans


# `fnmatchcase`'s compiled form, memoized.  fnmatch keeps its own 256-entry cache, and
# `docs/ports/macro-body-notes.tsv` carries ~1,100 patterns, so that cache thrashes: a profile
# of one xdisp.c check counted 69,900 `translate` calls - 4.1 s of its 12.0 s.  `re.compile` of
# `fnmatch.translate` with `.match` is exactly what `fnmatchcase` runs, so nothing changes but
# the lookup.
_NOTE_PATTERNS: dict[str, Any] = {}


def _note_pattern(glob: str):
    pat = _NOTE_PATTERNS.get(glob)
    if pat is None:
        pat = re.compile(fnmatch.translate(glob))
        _NOTE_PATTERNS[glob] = pat
    return pat


def note_tokens(notes: list[tuple[str, set[str]]], name: str) -> set[str]:
    """Allowed tokens for NAME; the name column may list several globs, comma-separated."""
    allowed: set[str] = set()
    for pattern, toks in notes:
        for one in pattern.split(","):
            if _note_pattern(one.strip()).match(name):
                allowed |= toks
    return allowed


# `docs/ports/va-arg-types.tsv`: which object each `va_arg (ap, T)` / `next_arg::<T> ()`
# reads.  Neither rustc nor the token gate can see it -- the value is handed to a
# variadic `sprintf`, so reading `%u` as `c_int` compiles and passes everything (review
# D's F4, mutation MV1).  A type that is not recorded is reported, not ignored: the
# table is the record of which C type each read answers for.
VA_ARG_TYPES: dict = {}
VA_ARG_RE = re.compile(r"\bva_arg\s*\(\s*[A-Za-z_]\w*\s*,\s*([^()]*?)\s*\)")
R_NEXT_ARG_RE = re.compile(r"\bnext_arg\s*::\s*<\s*([^<>]*?)\s*>\s*\(\s*\)")


def load_va_arg_types(path: Path) -> None:
    """Read `C type<TAB>rust spelling[,spelling]<TAB>reason` rows."""
    VA_ARG_TYPES.clear()
    if not path.is_file():
        return
    for line in path.read_text(encoding="utf-8").splitlines():
        if not line.strip() or line.lstrip().startswith("#"):
            continue
        parts = line.split("\t")
        if len(parts) < 2:
            continue
        c_type = squash_space(parts[0])
        rust = tuple(x for x in (squash_space(y) for y in parts[1].split(",")) if x)
        if c_type and rust:
            VA_ARG_TYPES[c_type] = rust


def squash_space(text: str) -> str:
    return re.sub(r"\s+", " ", text).strip()


def va_arg_problems(c_text: str, rust_text: str) -> list:
    """C's reads and the port's reads must be the same multiset of objects."""
    if not VA_ARG_TYPES:
        return []
    c_types = [squash_space(t) for t in VA_ARG_RE.findall(strip_comments(c_text))]
    r_types = [squash_space(t) for t in R_NEXT_ARG_RE.findall(strip_comments(rust_text))]
    if not c_types and not r_types:
        return []
    out = []
    for one in c_types:
        if one not in VA_ARG_TYPES:
            out.append(f"va_arg reads {one!r}, which docs/ports/va-arg-types.tsv does not "
                       f"record (add a row, or fix the read)")
    reverse = {spelling: c_type for c_type, spellings in VA_ARG_TYPES.items()
               for spelling in spellings}
    for one in r_types:
        if one not in reverse:
            out.append(f"next_arg reads {one!r}, which docs/ports/va-arg-types.tsv does not "
                       f"record (add a row, or fix the read)")
    if out:
        return out
    c_canon = list(c_types)
    r_canon = [reverse[one] for one in r_types]
    if Counter(c_canon) != Counter(r_canon):
        extra_c = Counter(c_canon) - Counter(r_canon)
        extra_r = Counter(r_canon) - Counter(c_canon)
        out.append("va_arg reads differ: C reads "
                   + ", ".join(f"{k} x{v}" for k, v in sorted(extra_c.items()))
                   + "; the port reads "
                   + ", ".join(f"{k} x{v}" for k, v in sorted(extra_r.items())))
    return out


def strip_char_literals(text: str) -> str:
    """Blank Rust character literals — but only when the closing quote is close by.

    `'(\\.|[^'\\])*'` pairs an apostrophe with some *later* literal's apostrophe in a body
    that uses many of them (`b'%'`, `b'.'`, `'d'`, …) and swallows everything in between:
    that hid 7 KB of `doprnt`'s body from the token check.  A char literal is at most a few
    source characters (`'\\u{10FFFF}'` is the longest), and a lifetime never closes, so a
    bounded scan is exact enough.
    """
    out, i, n = [], 0, len(text)
    while i < n:
        ch = text[i]
        if ch == "'":
            j, steps = i + 1, 0
            while j < n and steps < 12:
                if text[j] == "\\":
                    j += 2
                    steps += 1
                    continue
                if text[j] == "'" or text[j] == "\n":
                    break
                j += 1
                steps += 1
            if j < n and text[j] == "'" and j > i + 1:
                out.append("''")
                i = j + 1
                continue
        out.append(ch)
        i += 1
    return "".join(out)


# Integer literals are compared by *value*.  C's octal constant has no legal Rust
# spelling (`0200` is not a Rust literal), so a port writes `0o200`, and a spelling
# comparison reported every such constant as "missing" (and made the `memcpy` family's
# argument check demand C's `0200`).  The scanner also keeps `0x80` in one piece: it
# used to tokenise as `0` + `x80`, which made `0x80` and `128` compare unequal.
INT_LITERAL = re.compile(
    r"0[xX][0-9a-fA-F][0-9a-fA-F_]*|0[bB][01][01_]*|0[oO][0-7][0-7_]*|0[0-7]+|[0-9]+")


def norm_int_literal(tok: str) -> str:
    """A C/C++/Rust integer literal's decimal value, as the token to compare."""
    body = tok.replace("_", "")
    try:
        if body[:2] in ("0x", "0X"):
            return str(int(body[2:], 16))
        if body[:2] in ("0b", "0B"):
            return str(int(body[2:], 2))
        if body[:2] in ("0o", "0O"):
            return str(int(body[2:], 8))
        if len(body) > 1 and body[0] == "0":
            return str(int(body, 8))         # C's octal, by its value
        return str(int(body))
    except ValueError:
        return tok


def body_token_seq(text: str, *, numbers: bool = True, skip_short: bool = False) -> list:
    """Identifiers (and numbers) of a C macro body or a Rust body, normalised.

    String and character literals are dropped (the constants rule compares their bytes),
    integer suffixes are folded into the number (`1u` is one token), and the `## _`
    suffix idiom of `BVAR`/`PER_BUFFER_VAR_OFFSET` is invisible because a trailing
    underscore is stripped from both sides.  Families from `token-aliases.tsv` are
    folded to their canonical spelling, so the same sequence feeds the set checks and
    the occurrence checks.
    """
    # Character literals first: a `'"'` (or C's `'"'`) contains a quote that the string
    # scanner would take for the start of a string literal, so everything up to the next real
    # string was blanked - on the C side and the Rust side alike.  Measured on a body holding
    # `b'"'` followed by any string: `if`, the callee and both arguments disappeared from the
    # token sequence, which is a gate that reports "the reference does not mention ..." for
    # text it can no longer see (docs/ports/print.md found it through `print_bool_vector`).
    # `strip_char_literals` is bounded (twelve characters, no newline), so it cannot swallow a
    # lifetime or a comment's apostrophe.
    text = strip_char_literals(text)
    # `\\.` does not match a newline, so C's *continued* literals - every one of
    # emacsclient.c's help texts, and every multi-line message in the platform files - were
    # left standing, and their English words entered the token sequence: `if none exists`
    # became a `null`-family token, which the port's spelling of the same text (one escaped
    # literal, on one line) can never produce.  The continuation is part of the literal.
    text = re.sub(r'"(?:[^"\\]|\\.|\\\n)*"', '""', text)
    # C's preprocessor lines inside a body (`#ifdef`, `#endif`, `# define`) are not code,
    # and the whole line goes.  A Rust `#[cfg (...)]` is not a line-based directive
    # though: the port writes it on the same line as the statements it gates (P-51's dead
    # text follows the live arm), so dropping the line erased the whole body --
    # `floatfns.rs`'s `Fround` compared as `[]` (P-78).  Only the directive is removed.
    text = "\n".join(l for l in text.split("\n")
                     if not l.lstrip().startswith("#") or l.lstrip().startswith("#["))
    text = re.sub(r"#\s*\[[^\]]*\]", "", text)
    toks = re.findall(r"[A-Za-z_]\w*|" + INT_LITERAL.pattern, text)
    out = []
    for tok in toks:
        if tok[0].isdigit():
            if numbers:
                out.append(norm_int_literal(tok))
            continue
        low = tok.lower().removeprefix("r#")
        if low in MACRO_TOKEN_SKIP or low.strip("_") == "":
            continue
        low = low.rstrip("_") or low
        if skip_short and len(low) <= 2:
            continue          # C's one/two-letter parameter and local names
        out.append(canon_token(low))
    return out


def body_tokens(text: str, *, numbers: bool = True, skip_short: bool = False) -> set:
    """The body's token *set* (see body_token_seq for the normalisation)."""
    return set(body_token_seq(text, numbers=numbers, skip_short=skip_short))


def family_call_numbers(text: str, spellings: set) -> Counter:
    """The numeric literals inside every call of a family member.

    Counts alone let the argument change: review B's B2 turned
    `mpz_set_uintmax`'s `v.overflowing_add (0)` into `(1)` and every gate stayed
    green, because the body still mentions a `0` (`FASTER_BIGNUM != 0`).  The
    numbers *inside the call* are the part of ckd_*/overflowing_* that carries the
    operation, so they are compared too (the port may add numbers of its own).
    """
    out: Counter = Counter()
    if not spellings:
        return out
    # A Rust macro invocation spells the name with a `!` (`ckd_add! (…)`, which Rust
    # requires and the port may not drop), so the family's own call shape allows it -
    # without this the C call's numbers read as "passed by C and not by the port"
    # (status 3.798, the sixty-fifth `pgtkterm` slice: that was the file's last
    # `--check` row).
    pattern = re.compile(r"\b(" + "|".join(sorted(map(re.escape, spellings))) + r")\s*!?\s*\(")
    for m in pattern.finditer(text):
        depth, i = 0, m.end() - 1
        while i < len(text):
            if text[i] == "(":
                depth += 1
            elif text[i] == ")":
                depth -= 1
                if depth == 0:
                    break
            i += 1
        # Array subscripts are not magnitudes: C's `sizeof s1->keys[0] * n` is a
        # type-size idiom the port expresses with the element type, so `[0]` must not
        # count as "the call passes a 0".
        inside = re.sub(r"\[[^\[\]]*\]", "[]", text[m.end():i])
        for token in re.findall(r"[A-Za-z_]\w*|" + INT_LITERAL.pattern, inside):
            if token[0].isdigit():
                out[norm_int_literal(token)] += 1
    return out


def alias_count_problems(c_text: str, rust_text: str, *, skip_short: bool) -> list:
    """Every registered family must survive the port: rust count >= C count.

    A set check cannot see a *deleted* call when a note exempted its token, and it can
    never see that three calls became one (review D's M2/M3/M8 mutations kept every
    other gate green).  Only deletion is reported: a port may legitimately spell one C
    call as two Rust calls, never fewer.
    """
    if not TOKEN_ALIASES:
        return []
    c_counts = Counter(body_token_seq(c_text, skip_short=skip_short))
    r_counts = Counter(body_token_seq(rust_text, skip_short=skip_short))
    out = []
    for canon in sorted(TOKEN_ALIASES):
        c_n, r_n = c_counts.get(canon, 0), r_counts.get(canon, 0)
        if r_n < c_n:
            family = ",".join(sorted(TOKEN_ALIASES[canon]))
            out.append(f"family {canon}: the C body uses it {c_n} time(s), the port {r_n} "
                       f"({family})")
            continue
        missing_numbers = (family_call_numbers(c_text, TOKEN_ALIASES[canon])
                           - family_call_numbers(rust_text, TOKEN_ALIASES[canon]))
        if missing_numbers:
            out.append(f"family {canon}: the C call passes "
                       + ", ".join(sorted(missing_numbers))
                       + ", which the port's call does not (its arguments must be C's)")
    return out


def c_body_text(text: str, name: str) -> str | None:
    """The reference body of NAME: comments blanked and *dead* lines dropped.

    A body may contain `#ifdef` arms this target does not compile — `SET_FRAME_ICONIFIED`'s
    `HAVE_WINDOW_SYSTEM` half calls `gui_consider_frame_title` and sets `frame_window_p` — and the
    token check must not demand them: those tokens are not in the port because that text is not in
    the reference either (P-75).  The window is evaluated with the file's own macro state, which is
    what the frozen configuration compiles.
    """
    window = _lines_for(text)
    rows = _rows_for(text)
    # A subr's body hangs off a `DEFUN (...)` invocation, which `function_spans` cannot
    # name; `ci.defun_spans` finds those (P-78).  Both kinds are compared now, so a
    # mutation inside a subr body is no longer silent.
    for span in _spans_for(text):
        if span["name"] == name:
            body = rows[span["body_start"] - 1: span["body_end"]]
            live = window.live[span["body_start"] - 1: span["body_end"]]
            return ci.blank_comments("\n".join(l for l, ok in zip(body, live) if ok))
    return None


def macro_body_of(rs: dict, name: str) -> str | None:
    """The Rust text that answers for the C macro NAME: macro body, const value or fn."""
    flat = rs["flat_own"]
    # A name may have several definitions because C had several `#if` branches and P-51 keeps
    # every arm as text (frame.h's `FRAME_WINDOW_P` has one per window system plus the frozen
    # `#ifndef` fallback).  Every one of them answers for the C body: the check asks whether the
    # port *mentions* C's tokens, and which arm carries them is exactly what the configuration
    # decides - taking one arm at random reported `false` missing on `FRAME_WINDOW_P` while the
    # mirror spells it in the fallback arm (measured, docs/status.md 3.577).
    bodies = []
    for m in re.finditer(rf"macro_rules!\s*{re.escape(name)}\s*\{{", flat):
        bodies.append(block_body(flat, flat.index("{", m.end() - 1)))
    for m in re.finditer(rf"\bfn\s+{re.escape(name)}\s*[\\(<]", flat):
        brace = flat.find("{", m.end())
        if brace == -1:
            continue
        # A declaration (`fn name (…);` in an `unsafe extern` block) has no body of its own;
        # the next `{` would belong to a later item, so the signature must end in one.
        if ";" in flat[m.end():brace]:
            continue
        bodies.append(block_body(flat, brace))
    if bodies:
        return "\n".join(bodies)
    if name in rs["constants"]:
        # A const's value may be a block (`{ let …; … }`); take the whole initialiser
        # rather than the first statement the value scanner stops at.
        m = re.search(rf"\bconst\s+{re.escape(name)}\s*:\s*[^=]+?=", flat)
        if m:
            return block_text_until_semicolon(flat, m.end())
        return rs["constants"][name]
    return rs["bodies"].get(name)


def block_text_until_semicolon(flat: str, start: int) -> str:
    """Text from START up to the `;` that closes the item, braces balanced."""
    depth, i, n = 0, start, len(flat)
    while i < n:
        ch = flat[i]
        if ch in "{[(":
            depth += 1
        elif ch in "}])":
            depth -= 1
        elif ch == ";" and depth <= 0:
            break
        i += 1
    return flat[start:i]


R_DEFUN = re.compile(r"DEFUN!\s*\(\s*\"(?P<lisp>[^\"]+)\"\s*,\s*(?P<cname>\w+)\s*,\s*"
                     r"(?P<sname>\w+)\s*,\s*(?P<min>[^,]+?)\s*,\s*(?P<max>[^,]+?)\s*,\s*"
                     r"(?P<n>[^,]+?)\s*,", re.S)
R_DOC_STRING = re.compile(r'doc\s*:\s*"(?P<doc>(?:[^"\\]|\\.)*)"', re.S)
# A `DEFUN!` definition (PORTING.md 5.1): C's DEFUN with the body as the last
# argument, so the parameter tuple and the body follow the docstring.
R_DEFUN_DEF = re.compile(
    r"DEFUN!\s*\(\s*\"(?P<lisp>[^\"]+)\"\s*,\s*(?P<cname>\w+)\s*,\s*(?P<sname>\w+)\s*,"
    r"\s*(?P<min>[^,]+?)\s*,\s*(?P<max>[^,]+?)\s*,\s*(?P<n>[^,]+?)\s*,"
    r"\s*doc\s*:\s*\"(?:[^\"\\]|\\.)*\"\s*,"
    r"(?P<attrs>\s*attributes\s*:\s*noreturn\s*,)?"
    r"\s*\((?P<params>[^)]*)\)\s*,\s*\{", re.S)
R_DOC_COMMENT = re.compile(r"doc\s*:\s*/\*(?P<doc>.*?)\*/", re.S)
STUB_RE = re.compile(r"(unimplemented!|todo!|unreachable!\(\s*\)\s*$)")


def digest(text: str) -> str:
    import hashlib
    # Keep pathname examples portable in source while comparing the same example.
    import os
    text = text.replace("${DEVICE_ROOT}", str(Path(os.sep) / "dev"))
    return hashlib.sha1(re.sub(r"\s+", " ", text).strip().encode()).hexdigest()[:12]


def rust_integer_value(expression: str, constants: dict[str, str],
                       macros: dict[str, str] | None, active=None) -> int | None:
    """Evaluate bounded integer arithmetic and target cfg flags; never execute source."""
    import ast
    active = set() if active is None else active
    if 'cfg!' in expression:
        if macros is None:
            return None
        expression = re.sub(r'cfg!\(\s*feature\s*=\s*"(\w+)"\s*\)',
                            lambda m: str(int(macros.get(m[1].upper(), 'undef') != 'undef')),
                            expression)
    expression = re.sub(r'\bas\s+(?:c_int|EMACS_INT|[iu](?:8|16|32|64|size))\b', '', expression)
    def value(node):
        if isinstance(node, ast.Constant) and type(node.value) is int:
            return node.value
        if isinstance(node, ast.Name) and node.id in constants and node.id not in active:
            return rust_integer_value(constants[node.id], constants, macros, active | {node.id})
        if isinstance(node, ast.UnaryOp) and isinstance(node.op, (ast.USub, ast.UAdd)):
            v = value(node.operand)
            return None if v is None else -v if isinstance(node.op, ast.USub) else v
        if isinstance(node, ast.BinOp) and isinstance(node.op, (ast.Add, ast.Sub, ast.Mult)):
            left, right = value(node.left), value(node.right)
            if left is not None and right is not None:
                if isinstance(node.op, ast.Add): return left + right
                if isinstance(node.op, ast.Sub): return left - right
                return left * right
        return None
    try:
        return value(ast.parse(expression.strip(), mode='eval').body)
    except (SyntaxError, ValueError, RecursionError):
        return None


def rust_inventory(path: Path, follow_includes: bool = True) -> dict:
    own = path.read_text(encoding="utf-8", errors="replace")
    # Comments must not be able to create or destroy a definition.  Mirrors quote C
    # prototypes in doc comments (PORTING.md 0.1-2 / P-55), and a doc comment that spells
    # `typedef struct _widget_value { ... } widget_value;` used to match this scan and
    # *replace* the real struct's field list with the comment's empty one, so
    # lwlib-widget.h reported all 18 of its fields missing as soon as 3.146's struct fix made
    # the C side ask about them.  The scan runs on the comment-blanked view, and a later
    # empty match no longer overwrites a non-empty one.
    text = strip_comments(own)
    if follow_includes:
        # a mirror includes the generated files it needs (for example
        # globals.rs); those declarations count as part of it
        here = path.parent
        for m in re.finditer(r'include!\("([^"]+)"\)', text):
            inc = Path(m.group(1))
            if not inc.is_absolute():
                inc = here / inc
            if inc.is_file():
                text += "\n" + strip_comments(inc.read_text(encoding="utf-8", errors="replace"))
    structs = {}
    struct_types = {}
    # `pub type A = B;` aliases: the port may name a C aggregate by the typedef name (etags.c 275's
    # `typedef struct node_st { … } node;` is `pub struct node`) or by the tag, and the
    # missing-type check below accepts either (status 3.152/3.153).
    aliases = set(re.findall(r"^\s*pub\s+type\s+([A-Za-z_]\w*)", text, re.M))
    # A brace-matching scan, because a struct body may contain nested braces
    # (arrays, nested generics) that a single regex would mis-handle.
    for m in re.finditer(r"\b(?:struct|union)\s+([A-Za-z_]\w*)\s*\{", text):
        name = m.group(1)
        depth, i = 1, m.end()
        while i < len(text) and depth:
            if text[i] == "{":
                depth += 1
            elif text[i] == "}":
                depth -= 1
            i += 1
        body = text[m.end(): i - 1]
        fields = [f.group("name").removeprefix("r#") for f in R_FIELD.finditer(body)]
        # The *longest* definition wins.  A mirror may only be able to show C's "only
        # pointers to it appear here" placeholder and says so in a comment next to it
        # (`figure Lisp_Module_Function { _private: [u8; 0] }`, include/lisp.rs 2350-2355),
        # while the unit that owns the record defines it in full inside its own module; both
        # are found by this flat scan, and the one-field placeholder comes later in the
        # mirrored text, so "the last non-empty wins" let it erase nine real fields
        # (measured on emacs-module.c: ten `missing field` rows, docs/status.md 3.555).
        if len(fields) > len(structs.get(name, [])):
            structs[name] = fields
        for f in re.finditer(r"^\s*(?:pub\s+)?(?:r#)?(\w+)\s*:\s*([A-Za-z_]\w*)", body, re.M):
            struct_types[(name, f.group(1))] = f.group(2)
    # Comments and layout must not be able to hide a definition from the checks
    # below, so every pattern that finds a `DEFUN!` runs on the collapsed view
    # (string literals are preserved verbatim by strip_comments).
    flat_own = normalise(own)
    flat = normalise(text)
    subrs = []
    for m in R_DEFUN.finditer(flat):
        tail = flat[m.end():m.end() + 4000]
        sm = R_DOC_STRING.search(tail) or R_DOC_COMMENT.search(tail)
        if sm is None:
            # The window above is a *lookahead*, not a limit: a docstring literal longer
            # than it cannot close inside it, and the subr was then reported as
            # "no docstring found on the Rust side" although its digest was right
            # (`src/process.c`'s `Fmake_network_process` doc is 8 KB; found by the
            # process worker, 2026-10-04).  Re-scan with a window that fits the longest
            # docstring in the tree before giving up.
            tail = flat[m.end():m.end() + 400000]
            sm = R_DOC_STRING.search(tail) or R_DOC_COMMENT.search(tail)
        # C's docstring is a comment; the port's is a Rust string literal, so the
        # literal's escapes are decoded before the digest (PORTING.md 5.1).
        doc = None
        if sm:
            doc = (decode_rust_string(sm.group("doc")) if sm.re is R_DOC_STRING
                   else doc_comment_value(sm.group("doc")))
        subrs.append({"lisp_name": m.group("lisp"), "c_name": m.group("cname"),
                      "min": m.group("min").strip(), "max": m.group("max").strip(),
                      "n": m.group("n").strip(),
                      "doc_digest": digest(doc) if doc is not None else None,
                      "doc_style": ("string" if sm and sm.re is R_DOC_STRING else
                                    "comment" if sm else None)})
    # Stub detection sees everything the unit compiles, including the mirrors it
    # textually includes; the 5% line budget is about the ported file itself.
    subr_defs = []
    for m in R_DEFUN_DEF.finditer(flat_own):
        params = [x for x in split_top_level(m.group("params")) if x.strip()]
        open_brace = flat_own.index("{", m.end() - 1)
        subr_defs.append({"lisp_name": m.group("lisp"), "c_name": m.group("cname"),
                          "s_name": m.group("sname"),
                          "min": m.group("min").strip(), "max": m.group("max").strip(),
                          "n": m.group("n").strip(), "n_params": len(params),
                          "params": [x.strip() for x in params],
                          "noreturn": bool(m.group("attrs")),
                          "body": block_body(flat_own, open_brace)})
    # A regex cannot see a body that contains braces (`{ { unimplemented!() } }` used to
    # slip past the stub gate), so every definition is scanned with block_body.
    bodies = {}
    # Every body of a name, in file order.  C may define one function in each of two mutually
    # exclusive arms (`Fx_menu_bar_open_internal` is defined once in xmenu.c's Xt/GTK arm and
    # once in its oldXMenu arm, C 471 and C 579) and the port carries one definition per arm the
    # same way - so the checks below must compare C's live arm against *all* of the port's arms
    # and accept the port when any of them matches (docs/status.md 3.556).
    bodies_all: dict[str, list[str]] = {}
    for m in re.finditer(r"\bfn\s+(?P<name>[A-Za-z_]\w*)\s*(?:<[^>{}]*>)?\s*\(", flat_own):
        open_brace = flat_own.find("{", m.end())
        if open_brace < 0:
            continue
        # a declaration ends in `;` before any `{`; skip those
        semi = flat_own.find(";", m.end())
        if 0 <= semi < open_brace:
            continue
        body = block_body(flat_own, open_brace)
        bodies.setdefault(m.group("name"), body)
        bodies_all.setdefault(m.group("name"), []).append(body)
    for d in subr_defs:
        bodies[d["c_name"]] = d["body"]
        bodies_all.setdefault(d["c_name"], []).append(d["body"])
    # C's enum members live in Rust enums as often as in `pub const`s
    # (`enum pvec_type { PVEC_BUFFER = 13, … }`), so both count as constants.
    variants = rust_enum_variants(flat)
    return {"lines": own.count("\n"),
            "functions": sorted({m.group("name") for m in R_FN.finditer(text)}),
            "macros": sorted({m.group("name") for m in R_MACRO.finditer(text)}),
            "structs": structs, "struct_types": struct_types, "aliases": aliases,
            "statics": sorted({m.group("name") for m in R_STATIC.finditer(text)}),
            "constants": constants_of(text),
            "variants": variants,
            "subrs": subrs, "subr_defs": subr_defs, "bodies": bodies,
            "bodies_all": bodies_all,
            "flat_own": flat_own, "text": text}


def decode_rust_string(text: str) -> str:
    """Decode the escapes a Rust string literal may carry (PORTING.md 5.1: the
    docstring is a literal, C's is a comment, so `"` in a docstring is `\\"`).
    Handles every escape rustc accepts, including `\\xNN`, `\\u{…}` and the
    line continuation, so two different texts cannot decode to one value."""
    out, i, n = [], 0, len(text)
    simple = {"n": "\n", "t": "\t", "r": "\r", "0": "\0", "\\": "\\",
              '"': '"', "'": "'"}
    while i < n:
        ch = text[i]
        if ch != "\\":
            out.append(ch)
            i += 1
            continue
        if i + 1 >= n:                      # trailing backslash: not valid Rust
            out.append(ch)
            break
        nxt = text[i + 1]
        if nxt == "\n":                     # line continuation: newline and the
            i += 2                           # next line's leading space vanish
            while i < n and text[i] in " \t":
                i += 1
            continue
        if nxt == "x" and i + 3 < n:
            out.append(chr(int(text[i + 2:i + 4], 16)))
            i += 4
            continue
        if nxt == "u" and i + 2 < n and text[i + 2] == "{":
            end = text.find("}", i + 3)
            out.append(chr(int(text[i + 3:end], 16)))
            i = end + 1
            continue
        out.append(simple.get(nxt, nxt))
        i += 2
    return "".join(out)


C_SIMPLE_ESCAPES = {"n": 10, "t": 9, "r": 13, "0": 0, "a": 7, "b": 8,
                    "f": 12, "v": 11, "\\": 92, '"': 34, "'": 39, "?": 63}


def is_string_literal(text: str) -> bool:
    """A Rust string or byte-string literal (the two spellings a C string macro
    can become)."""
    return text.startswith('"') or text.startswith('b"') or text.startswith('c"')


def rust_string_bytes(text: str) -> bytes:
    """The content bytes a Rust string literal holds, without any terminator, so
    `"…"`, `b"…\0"` and `c"…"` all compare as the same string as C's literal."""
    if text.startswith("b\""):
        body = text[2:-1]
        out, i = bytearray(), 0
        while i < len(body):
            ch = body[i]
            if ch == "\\" and i + 1 < len(body):
                nxt = body[i + 1]
                if nxt == "x":
                    out.append(int(body[i + 2:i + 4], 16))
                    i += 4
                    continue
                out.append({"n": 10, "t": 9, "r": 13, "0": 0, "\\": 92,
                            '"': 34, "'": 39}.get(nxt, ord(nxt)))
                i += 2
                continue
            out += ch.encode("utf-8")
            i += 1
        return bytes(out[:-1]) if bytes(out).endswith(b"\0") else bytes(out)
    body = text[2:-1] if text.startswith("c\"") else text[1:-1]
    return decode_rust_string(body).encode("utf-8")


def decode_c_string(text: str) -> bytes:
    """The bytes of a C string-literal body (PORTING.md 5.1: a string-valued
    macro keeps its value, spelled with whichever escapes are portable)."""
    s = text.strip()
    if len(s) >= 2 and s[0] == '"' and s[-1] == '"':
        s = s[1:-1]
    out, i, n = bytearray(), 0, len(s)
    while i < n:
        ch = s[i]
        if ch != "\\" or i + 1 >= n:
            out += ch.encode("utf-8")
            i += 1
            continue
        nxt = s[i + 1]
        if nxt == "\n":                       # line splice: no byte at all
            i += 2
            continue
        if nxt == "x":                         # C: all following hex digits
            j = i + 2
            while j < n and s[j] in "0123456789abcdefABCDEF":
                j += 1
            out.append(int(s[i + 2:j], 16) & 0xFF)
            i = j
            continue
        if nxt in "01234567":                  # up to three octal digits
            j = i + 1
            while j < n and j < i + 4 and s[j] in "01234567":
                j += 1
            out.append(int(s[i + 1:j], 8) & 0xFF)
            i = j
            continue
        out.append(C_SIMPLE_ESCAPES.get(nxt, ord(nxt)))
        i += 2
    return bytes(out)


def strip_comments(text: str) -> str:
    """Rust comments removed without touching string or char literals, so a
    comment can never hide a definition from the static checks."""
    out, i, n, depth = [], 0, len(text), 0
    while i < n:
        ch = text[i]
        if depth == 0 and ch == "'":
            # A character literal is read first, because `'"'` would otherwise open a *string*
            # here and swallow everything up to the next `"` - which is how a comment following
            # such a literal turned into code, hiding definitions and (worse for the token gate)
            # under-reporting what a body does not mention (the ebrowse lane found it with its
            # own scanner, status 3.126).  A lifetime (`<'a>`) finds no closing quote inside the
            # window and falls through as ordinary code.
            j, closed = i + 1, False
            while j < n and text[j] != "\n" and j - i <= 12:
                if text[j] == "\\":
                    j += 2
                    continue
                if text[j] == "'":
                    closed, j = True, j + 1
                    break
                j += 1
            if closed:
                out.append(text[i:j])
                i = j
                continue
        if depth == 0 and ch == '"':
            j = i + 1
            while j < n:
                if text[j] == "\\":
                    j += 2
                    continue
                if text[j] == '"':
                    j += 1
                    break
                j += 1
            out.append(text[i:j])
            i = j
            continue
        if depth == 0 and text.startswith("//", i):
            j = text.find("\n", i)
            i = n if j < 0 else j
            continue
        if text.startswith("/*", i):
            depth += 1
            i += 2
            out.append(" ")
            continue
        if text.startswith("*/", i) and depth:
            depth -= 1
            i += 2
            continue
        if depth:
            i += 1
            continue
        out.append(ch)
        i += 1
    return "".join(out)


# `strip_comments` decides what the static checks *see*, so it needs its own cases: the ebrowse
# lane's differential (status 3.126) found that it tested `"` before the character literal, and a
# `'"'` literal then swallowed everything up to the next `"` - turning a following comment into
# code and, worse, pouring bogus tokens into the Rust side, which made the "does not mention" rule
# under-report for four finished units (status 3.127).  Each case below is a property of the
# scanner, compared with whitespace folded away; the first two are the ones that bug failed.
SELFTEST = (
    ("char literal then comment",
     "let c = '\"' ; // let fake = 1;\nlet d = 2;",
     "let c = '\"' ; \nlet d = 2;"),
    ("escaped quote char literal then comment",
     "let c = '\\'' ; // let fake = 1;\nlet d = 2;",
     "let c = '\\'' ; \nlet d = 2;"),
    ("lifetime is not a literal",
     "fn f<'a>(x: &'a str) -> &'a str { x } // c\nlet d = 1;",
     "fn f<'a>(x: &'a str) -> &'a str { x } \nlet d = 1;"),
    ("raw string keeps its slashes",
     "let s = r#\"// not a comment\"#;\nlet d = 1;",
     "let s = r#\"// not a comment\"#;\nlet d = 1;"),
    ("byte string keeps its slashes",
     "let b = b\"// no\";\nlet d = 1;",
     "let b = b\"// no\";\nlet d = 1;"),
    ("nested block comment",
     "a /* b /* c */ d */ e",
     "a  e"),
    ("string holding an open comment",
     "let s = \"/*\";\nlet d = 1; // gone",
     "let s = \"/*\";\nlet d = 1; "),
    ("block comment hides a definition",
     "/* fn hidden () {} */\nfn seen () {}",
     " \nfn seen () {}"),
    ("char literal holding a slash, string with an escaped quote",
     "let s = '/'; let t = \"\\\"\"; // gone\nlet d = 1;",
     "let s = '/'; let t = \"\\\"\"; \nlet d = 1;"),
)


# PORTING.md P-86's widened reference set (see `whole_file_*` above).  The unit's whole body
# hangs on a condition the configuration disables, so the *live* extraction finds nothing;
# `#if 0` stands in for such a condition here because it is dead even without the frozen
# macro table, which `--selftest` does not load.
WHOLE_FILE_SELFTEST = (
    ("a dead arm's names are the whole file's",
     "#if 0\n"
     "DEFUN (\"x-thing\", Fx_thing, Sx_thing, 0, 0, 0,\n"
     "       doc: /* Doc.  */)\n"
     "(Lisp_Object a)\n"
     "{\n"
     "  return a;\n"
     "}\n"
     "static int\n"
     "hidden_thing (void)\n"
     "{\n"
     "  return 0;\n"
     "}\n"
     "int\n"
     "exported_thing (void)\n"
     "{\n"
     "  return 1;\n"
     "}\n"
     "void\n"
     "syms_of_x (void)\n"
     "{\n"
     "  defsubr (&Sx_thing);\n"
     "}\n"
     "#endif\n",
     {"defun": {"Fx_thing"}, "function": {"exported_thing", "syms_of_x"},
      "defsubr": {"Sx_thing"}}),
    # ... but the set is still the extractor's: a bare mention in a comment, a call, and a
    # `static` (or subr-shaped) definition are not definitions, so none can back an invented
    # symbol or an unregistered subr.
    ("a mention in a comment or a call is not a definition",
     "#if 0\n"
     "/* Fx_thing (0); exported_thing; defsubr (&Sx_thing); */\n"
     "static void called_only (void) { }\n"
     "static void caller (void) { called_only (); }\n"
     "#endif\n",
     {"defun": set(), "function": set(), "defsubr": set()}),
    # A dead arm's *static prototype* must not make the dead arm's own definition internal:
    # with every line looking live, the prior-declaration rule would otherwise read the two
    # lines as one live program (frame.c 82 vs 5409, the shape that kept a correct port
    # failing on `gui_report_frame_params`).
    ("a dead arm's static prototype does not make its definition internal",
     "#ifdef HAVE_WINDOW_SYSTEM\n"
     "static void gui_thing (void *);\n"
     "\n"
     "void\n"
     "gui_thing (void *p)\n"
     "{\n"
     "}\n"
     "#endif\n",
     {"defun": set(), "function": {"gui_thing"}, "defsubr": set()}),
)


# The token side's own cases (`body_token_seq`): a word inside a literal must not become a
# token, in either spelling C uses - single line, or backslash continuation - while real code
# still yields the family's canonical spelling.  `BS`/`NL` spell the two characters so this
# file's own escaping cannot change what the cases mean.
BS = chr (92)
NL = chr (10)
TOKEN_SELFTEST = (
    # name, source, tokens that must be present, tokens that must be absent
    ("a continued C literal hides its words",
     'message (false, "Create a new frame if none exists' + BS + NL + 'and more");',
     {"message", "false"}, {"none", "create", "and", "more"}),
    ("a one-line C literal hides its words",
     'message (false, "if none exists");',
     {"message", "false"}, {"none", "exists"}),
    ("real code still yields the family spelling",
     'if (p == NULL) { return none_of_them; }',
     {"p", "none_of_them", "null"}, set ()),   # `if`/`return` are in MACRO_TOKEN_SKIP
    ("a continued literal does not swallow the code after it",
     'fputs ("a ' + BS + NL + 'b", stdout); exit (EXIT_SUCCESS);',
     {"fputs", "stdout", "exit", "exit_success"}, {"a", "b"}),
)


FAMILY_SELFTEST = (
    # name, source, the family's spellings, the numbers the call reader must count
    ("a C call's numbers are read",
     "if (ckd_add (&n, a, b + 2)) memory_full_up ();", {"ckd_add"}, {"2": 1}),
    ("a Rust macro invocation is a call too",
     "if ckd_add! (n, a, b + 2) { memory_full_up (); }", {"ckd_add"}, {"2": 1}),
    ("a subscript is not a magnitude",
     "ckd_add (&n, n, sizeof (s->keys[0]) * n)", {"ckd_add"}, {}),
)


def family_selftest() -> int:
    """Prove the two shapes above: a `!`-spelled macro invocation is read, a subscript is not."""
    bad = 0
    for name, source, spellings, want in FAMILY_SELFTEST:
        got = family_call_numbers (source, spellings)
        ok = got == Counter (want)
        print (f"{'ok  ' if ok else 'FAIL'} {name}: {dict (got)}"
               + ("" if ok else f" (want {dict (want)})"))
        bad += 0 if ok else 1
    return bad


def token_selftest() -> int:
    """Prove the cases above, and that a family word in a literal cannot reach the check."""
    bad = 0
    for name, source, want, unwanted in TOKEN_SELFTEST:
        got = body_tokens (source)
        missing = want - got
        leaked = unwanted & got
        ok = not missing and not leaked
        print (f"{'ok  ' if ok else 'FAIL'} {name}: {sorted (got)}"
               + ("" if ok else f" (missing {sorted (missing)}, leaked {sorted (leaked)})"))
        bad += 0 if ok else 1
    return bad


def object_selftest() -> int:
    """docs/ports/excluded-objects.txt (status 3.900): a recorded object is skipped and printed,
    an unrecorded one still fails, and a row naming an object its reference lacks is a failure."""
    import tempfile
    bad = 0
    cases: list[tuple[str, dict[str, dict[str, str]], list[str]]] = [
        ("no row: both objects are gaps", {},
         ["missing file-scope object demo_object", "missing file-scope object other_object"]),
        ("a row for one object", {"src/demo.h": {"demo_object": "its definition is the unit's"}},
         ["missing file-scope object other_object"]),
        ("a stale row", {"src/demo.h": {"nope": "reason"}},
         ["missing file-scope object demo_object", "missing file-scope object other_object",
          "excluded object nope is not declared by this reference "
          "(docs/ports/excluded-objects.txt row is stale)"]),
    ]
    for name, rows, want in cases:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "emacs/src").mkdir(parents=True)
            (root / "femacs/src/include").mkdir(parents=True)
            (root / "emacs/src/demo.h").write_text(
                "extern int demo_object;\nextern int other_object;\n", encoding="utf-8")
            (root / "femacs/src/include/demo.rs").write_text(
                "// femacs: mirror of src/demo.h @ deadbeef.\n", encoding="utf-8")
            got = compare(root / "emacs/src/demo.h", root / "femacs/src/include/demo.rs",
                          excluded_objects=rows)
        ok = got == want
        print(f"{'ok  ' if ok else 'FAIL'} excluded objects, {name}: {got}"
              + ("" if ok else f" (want {want})"))
        bad += 0 if ok else 1
    # The reader itself: comments, blank lines and a short row are ignored rather than crash.
    with tempfile.TemporaryDirectory() as tmp:
        table = Path(tmp) / "t.txt"
        table.write_text("# comment\n\nsrc/demo.h\tdemo_object\twhy\nshort\n", encoding="utf-8")
        got = read_excluded_objects(table)
    ok = got == {"src/demo.h": {"demo_object": "why"}}
    print(f"{'ok  ' if ok else 'FAIL'} excluded objects, table reading: {got}")
    bad += 0 if ok else 1
    return bad


def exported_substitution_selftest() -> int:
    """docs/ports/exported-symbol-substitutions.tsv: the reader, and all three conditions.

    A row only ever exempts a symbol whose reference twin the reference text *composes*
    (`substituted_exports`), so the cases below pin each half: the composing macro must be in
    the file or a header it includes, the invocation must pass the candidate's own suffix, and
    a stale row (a macro the reference does not compose with) must exempt nothing.
    """
    import tempfile
    bad = 0
    rows = [("NATIVE_NAME", "Java_org_renamed_EmacsNative_", "why")]
    header = "#define NATIVE_NAME(name) Java_org_reference_EmacsNative_##name\n"
    source = ('#include "demo.h"\n'
              "NATIVE_NAME (demoEntry) (int x);\n"
              "NATIVE_NAME (otherEntry) (int x);\n")
    cases: list[tuple[str, str, str, list[tuple[str, str, str]], set[str], set[str]]] = [
        ("the composing macro and the invocation", header, source, rows,
         {"Java_org_renamed_EmacsNative_demoEntry"}, {"Java_org_renamed_EmacsNative_demoEntry"}),
        ("a stale row (no composing macro anywhere)", "", source, rows, set(), set()),
        ("the invocation's suffix differs (no call passes it)", header, source, rows, set(),
         {"Java_org_renamed_EmacsNative_notInvoked"}),
        ("no row at all", header, source, [], set(),
         {"Java_org_renamed_EmacsNative_demoEntry"}),
    ]
    for name, head, src, table, want, invented in cases:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "demo.h").write_text(head, encoding="utf-8")
            (root / "demo.c").write_text(src, encoding="utf-8")
            got = substituted_exports(root / "demo.c", src, set(invented), table)
        ok = got == want
        print(f"{'ok  ' if ok else 'FAIL'} exported substitutions, {name}: {sorted (got)}"
              + ("" if ok else f" (want {sorted (want)})"))
        bad += 0 if ok else 1
    with tempfile.TemporaryDirectory() as tmp:
        table = Path(tmp) / "t.tsv"
        table.write_text("# c\n\nNATIVE_NAME\tJava_org_femacs_EmacsNative_\twhy\nshort\n",
                         encoding="utf-8")
        got = read_exported_substitutions(table)
    ok = got == [("NATIVE_NAME", "Java_org_femacs_EmacsNative_", "why")]
    print(f"{'ok  ' if ok else 'FAIL'} exported substitutions, table reading: {got}")
    bad += 0 if ok else 1
    return bad


def selftest() -> int:
    bad = 0
    for name, source, want in SELFTEST:
        got = re.sub(r"\s+", " ", strip_comments(source)).strip()
        expected = re.sub(r"\s+", " ", want).strip()
        ok = got == expected
        print(f"{'ok  ' if ok else 'FAIL'} {name}: {got!r}"
              + ("" if ok else f" (want {expected!r})"))
        bad += 0 if ok else 1
    for name, source, want in WHOLE_FILE_SELFTEST:
        got = {"defun": whole_file_defun_names(source),
               "function": whole_file_exported_names(source),
               "defsubr": whole_file_defsubr_names(source)}
        ok = got == want
        print(f"{'ok  ' if ok else 'FAIL'} {name}: {got}"
              + ("" if ok else f" (want {want})"))
        bad += 0 if ok else 1
    bad += token_selftest ()
    bad += family_selftest ()
    bad += object_selftest ()
    bad += exported_substitution_selftest ()
    print(f"{len(SELFTEST) + len(WHOLE_FILE_SELFTEST)} cases, {len(TOKEN_SELFTEST)} token "
          f"cases, {len(FAMILY_SELFTEST)} family cases, 4 excluded-object cases, "
          f"5 exported-substitution cases, {bad} failures")
    return 1 if bad else 0


def normalise(text: str) -> str:
    """The code with comments and layout taken out: whitespace runs collapse to
    one space *outside* string literals, whose own bytes are data and are kept."""
    text = strip_comments(text)
    out, i, n, pending = [], 0, len(text), False
    while i < n:
        ch = text[i]
        if ch == '"':
            j = i + 1
            while j < n:
                if text[j] == "\\":
                    j += 2
                    continue
                if text[j] == '"':
                    j += 1
                    break
                j += 1
            if pending and out:
                out.append(" ")
            pending = False
            out.append(text[i:j])
            i = j
            continue
        if ch.isspace():
            pending = True
            i += 1
            continue
        if pending and out:
            out.append(" ")
        pending = False
        out.append(ch)
        i += 1
    return "".join(out)


def block_body(text: str, open_index: int) -> str:
    """Body of the `{ … }` block that starts at OPEN_INDEX, literals skipped."""
    depth, i, n = 0, open_index, len(text)
    while i < n:
        ch = text[i]
        if ch == '"':
            i += 1
            while i < n:
                if text[i] == "\\":
                    i += 2
                    continue
                if text[i] == '"':
                    break
                i += 1
        elif ch == "'":
            # Character literals hold the very braces being counted: the port writes
            # C's `'{' as c_int` / `'}' as c_int` directly, and the closing quote of
            # the second one ended the body early -- `syntax.rs`'s `init_syntax_once`
            # compared as a truncated body, so every token after it (the
            # `char_table_set_range` call, `MAX_CHAR`, `0x80`) was invisible to the
            # containment check.  A Rust lifetime (`&'a str`) has no closing quote
            # after one character, so the lookahead leaves those untouched.
            m = re.match(r"'(?:\\.|[^\\'])'", text[i:])
            if m:
                i += m.end ()
                continue
        elif ch == "{":
            depth += 1
        elif ch == "}":
            depth -= 1
            if depth == 0:
                return text[open_index + 1:i]
        i += 1
    return ""


def spec_value(spec: str) -> str | None:
    """The runtime value of a C `intspec` / Rust `intspec` literal: `0` and
    `NULL` are the null pointer, a string literal decodes like C/Rust do."""
    s = spec.strip().rstrip(",").strip()
    if s in ("0", "NULL"):
        return None
    if len(s) >= 2 and s[0] == '"' and s[-1] == '"':
        return decode_rust_string(s.replace("\\\n", ""))
    return s


def split_top_level(text: str) -> list[str]:
    """Split on commas that are not nested in any bracket."""
    out, depth, cur = [], 0, ""
    for ch in text:
        if ch in "([{<":
            depth += 1
        elif ch in ")]}>":
            depth -= 1
        if ch == "," and depth == 0:
            out.append(cur)
            cur = ""
        else:
            cur += ch
    if cur.strip():
        out.append(cur)
    return out


def body_is_empty(c_path: Path, name: str) -> bool:
    """True when the reference function's body has no live statements.

    The body's comments are removed before the test, whole comments included: the old rule
    only recognised a line that *starts* with `/*`, `*` or `//`, so a comment whose second
    line begins mid-sentence read as code.  `finalize_runtime_unwind` (emacs-module.c
    1648-1652) is exactly that shape - its whole body is a two-line comment - and the port,
    which carries the same comment, was reported as a stub for it (docs/status.md 3.555).
    """
    text = _text_for(c_path)
    window = _lines_for(text)
    for span in _spans_for(text):
        if span["name"] == name:
            body = _rows_for(text)[span["body_start"] - 1: span["body_end"]]
            live = window.live[span["body_start"] - 1: span["body_end"]]
            kept = "\n".join(l for l, ok in zip(body, live) if ok)
            return not strip_comments(kept).strip("\t ;{}\n")
    return False


def doc_comment_value(comment: str) -> str:
    """The C `doc: /* … */` value; cinventory owns the rule (make-docfile's)."""
    return ci.doc_comment_value(comment)


def read_exclusions(path: Path) -> dict[str, str]:
    """name -> reason, from docs/ports/excluded-macros.txt."""
    out = {}
    for line in path.read_text(encoding="utf-8").splitlines():
        if not line.strip() or line.startswith("#"):
            continue
        parts = line.split("\t")
        if len(parts) >= 3:
            out[parts[0]] = f"{parts[1]}: {parts[2]}"
    return out


LEDGER_HEAD = re.compile(r"^#\s+(emacs/[A-Za-z0-9._/+-]+\.(?:c|h|cc|m|el))\b")

# A checklist row is a *line* that starts with `- [ ]`; the raw substring test also matched prose
# and fenced commands that quote the shape, and the places that ask "is this ledger finished?" used
# it that way: a unit whose Evidence quotes the grep (`src/process.c`'s ledger carries
# `grep -c '^- [ ]' docs/ports/process.md -> 0`, status 3.198) reads as unfinished, so its
# differences are reported as "still being ported" instead of failing (measured again 2026-10-15;
# `femacs/femacs-build/src/main.rs`'s `has_unchecked_box` is the same reading).
UNCHECKED_BOX = re.compile(r"(?m)^\s*- \[ \]")


def ledger_names(c: Path, reference: Path) -> list[str]:
    """The ledger file names for a C source, best first.

    A unit's ledger is `<stem>.md`; a header's is `include-<stem>.md`, with the unit
    form as the second candidate (resolving by stem alone once made `character.c`
    report "in progress" because the *header* ledger had an unchecked box - review B,
    F3).  A stem is not unique across the tree, though: `nt/inc/sys/acl.h` and
    `lib/acl.h` are both `acl`, and the plain name belongs to whichever file wrote it
    first.  The third candidate therefore carries the reference path's own directories
    (`include-nt-inc-sys-acl.md`), and `ledger_for` accepts a candidate only when the
    ledger's first line names this file - which settles the ambiguity without
    rewriting a ledger that is already in use (status 3.102).
    """
    stem = c.stem
    names = ([f"include-{stem}.md", f"{stem}.md"] if c.suffix == ".h"
             else [f"{stem}.md"])
    names.append("include-" + "-".join(c.relative_to(reference).with_suffix("").parts)
                 + ".md")
    return names


def ledger_for(c: Path, reference: Path, checklists: Path) -> Path | None:
    """The ledger of `c`, or None.  Ownership decides (see `ledger_names`).

    A candidate whose first line names a *different* reference file is passed over,
    and the first existing candidate is kept as a fallback: a header that has no
    ledger of its own has always read its unit's (`src/indent.h` reads `indent.md`),
    and that looseness is older than this rule - what changed is only that a
    collision `ledger_names` can name (`nt/inc/sys/acl.h`) now gets its own file.
    """
    want = "emacs/" + c.relative_to(reference).as_posix()
    first: Path | None = None
    for name in ledger_names(c, reference):
        cand = checklists / name
        if not cand.is_file():
            continue
        if first is None:
            first = cand
        head = cand.read_text(encoding="utf-8", errors="replace").split("\n", 1)[0]
        m = LEDGER_HEAD.match(head)
        if m and m.group(1) != want:
            continue        # that ledger belongs to a different reference file
        return cand
    return first


def own_ledger(c: Path, reference: Path, checklists: Path) -> Path | None:
    """`ledger_for`, but only when the ledger names this file.

    The fallback (`src/indent.h` reads `indent.md`) is how a header without a ledger of its own
    has always been read, and for *prose* it is right: the unit's ledger documents the header's
    items too.  It is wrong for the `--all` state machine, where the checklist decides whether
    differences are the expected "not done yet" or a defect: a unit's fully ticked checklist
    would stand in for a header whose own mirror is half written.  Measured while the xterm lane
    was starting `src/include/xterm.rs` - the row read `done` against `xterm.c`'s ledger, while
    `--check emacs/src/xterm.h femacs/src/include/xterm.rs` reported seven problems.  With this
    function, a file with no checklist of its own is judged against its *full* item set: a header
    whose mirror is complete is legitimately `done` (`src/indent.h`), and one that is not is
    reported, not hidden.
    """
    found = ledger_for(c, reference, checklists)
    if found is None:
        return None
    head = found.read_text(encoding="utf-8", errors="replace").split("\n", 1)[0]
    m = LEDGER_HEAD.match(head)
    return found if (m and m.group(1) == "emacs/" + c.relative_to(reference).as_posix()) else None


def c_live_lines(c_path: Path, total: int) -> int:
    """The reference file's lines the frozen configuration actually compiles.

    Only used for the files whose tolerance row says `live` (see `line_drift_basis`): the
    drift check's default baseline is the file's *total* line count, because a gnulib port
    keeps its dead arms as `#[cfg (feature = ...)]` text (P-51) and those files are longer
    than C's live text by design.  A file that instead *records* its dead region in the
    ledger (comp.c, treesit.c, gnutls.c, systhread.c, sqlite.c) has no such text, so the
    total-line baseline would force a ~0.99 tolerance that silences the check; for those the
    row asks for the live baseline and the signal stays meaningful.

    The branch verdicts come from the same evaluator the declarations use, under
    `blind_conditions`, which drops the macro table for a file outside cond-eval-verified.txt
    (an unverified file therefore keeps both branches live).  `#if 0` is dead everywhere, as
    it is for the inventory.
    """
    try:
        text = c_path.read_text(encoding="utf-8", errors="replace")
    except OSError:
        return total
    with ci.blind_conditions(c_path):
        live = ci.dead_branch_map(text)
    if len(live) != text.count("\n") + 1:
        return total
    n = sum(1 for flag in live if flag)
    return n or total


_REFERENCE_SYMBOLS: dict[str, set[str]] | None = None
_REFERENCE_RENAMES: list[tuple[str, str]] | None = None


def reference_source_key(path: Path) -> str:
    """The reference-relative key the two `docs/baseline/reference-*` tables use."""
    parts = path.as_posix().split("/")
    if "emacs" in parts:
        parts = parts[parts.index("emacs") + 1:]
    return "/".join(parts)


def reference_object_symbols(path: Path) -> set[str]:
    """The symbols the frozen build's own object for `path` exports.

    The authoritative answer to "does the reference define this symbol": gnulib's wrapper
    shape (`lib/endian.c` is eleven lines that include the header whose inline definitions
    the object exports), the `_gl_*` renames of `lib/malloc/*.c` and the `#include`d
    translation units of `lib/regex.c` all put the definition somewhere the source text of
    the file does not show.  `tools/gen-reference-symbols.py` harvests the table from the
    objects and their deps; `docs/status.md` 3.67 gives the object that authority.
    """
    global _REFERENCE_SYMBOLS
    if _REFERENCE_SYMBOLS is None:
        _REFERENCE_SYMBOLS = {}
        table = HERE.parent / "docs" / "baseline" / "reference-symbols.tsv"
        try:
            text = table.read_text(encoding="utf-8")
        except OSError:
            text = ""
        for line in text.splitlines():
            if not line or line.startswith("#"):
                continue
            parts = line.split("\t")
            if len(parts) >= 2:
                _REFERENCE_SYMBOLS.setdefault(parts[0], set()).add(parts[1])
    return _REFERENCE_SYMBOLS.get(reference_source_key(path), set())


def reference_rename_pairs() -> list[tuple[str, str]]:
    """`(name, rpl_name)` for the renames the frozen build's generated headers spell.

    Answers for a source the frozen build does not compile at all (`lib/gettimeofday.c`,
    `lib/pthread_sigmask.c`): their rename lives in the generated `<sys/time.h>`/`<signal.h>`,
    never in the file's own text.  The caller still requires the left-hand name to be a
    function the reference itself defines, so this cannot accept an arbitrary macro.
    """
    global _REFERENCE_RENAMES
    if _REFERENCE_RENAMES is None:
        _REFERENCE_RENAMES = []
        table = HERE.parent / "docs" / "baseline" / "reference-renames.tsv"
        try:
            text = table.read_text(encoding="utf-8")
        except OSError:
            text = ""
        for line in text.splitlines():
            if not line or line.startswith("#"):
                continue
            parts = line.split("\t")
            if len(parts) >= 2:
                _REFERENCE_RENAMES.append((parts[0], parts[1]))
    return _REFERENCE_RENAMES


def line_drift_rule(rs_path: Path, default: float = 0.05) -> tuple[float, str]:
    """The line-count tolerance and baseline for a ported file.

    docs/ports/line-drift-tolerance.tsv's rows come from two situations, and the fourth column
    says which one the row is:

      * the port carries *more* text than C - a form Rust cannot spell in the same number of
        physical lines (tparam.c's shared-statement chain, itree.c's bitfield masks and
        `match` arms), or a P-51 `#[cfg (feature = ...)]` dead arm kept as text (the gnulib
        files).  The baseline is the reference file's **total** line count, which is the
        default.
      * the port carries *less* text - the file's dead region is recorded in its ledger instead
        of transcribed (comp.c, treesit.c, gnutls.c, systhread.c, sqlite.c).  Those rows say
        `live`, and the baseline is the C text this configuration compiles (`c_live_lines`),
        so the check keeps pointing at the text the port is supposed to have instead of
        demanding a ~0.99 tolerance that would silence it.

    The per-function token check is unaffected by either.
    """
    table = HERE.parent / "docs" / "ports" / "line-drift-tolerance.tsv"
    try:
        text = table.read_text(encoding="utf-8")
    except OSError:
        return default, "total"
    # The table is an append-only log (`printf … >>`, the general rule for docs/ports/*.tsv),
    # so a stem can have several rows and the *newest* one governs: a row written when a unit
    # was half-ported ("the tolerance is derived from the finished prefix's density and must be
    # re-derived when the remainder lands") is superseded by the row a later round appends,
    # not by deleting the first (that is what the `process` rows of 2026-10-04 assume).  The
    # reading used to stop at the first match, which silently gave the older row the last word.
    found: tuple[float, str] | None = None
    for line in text.splitlines():
        if not line or line.startswith("#"):
            continue
        parts = line.split("\t")
        if len(parts) >= 2 and parts[0] == rs_path.stem:
            try:
                tolerance = max(default, float(parts[1]))
            except ValueError:
                return default, "total"
            basis = parts[3].strip() if len(parts) >= 4 else "total"
            found = (tolerance, basis if basis in ("total", "live") else "total")
    if found is not None:
        return found
    return default, "total"



def _load_frozen_build_sources() -> set[str] | None:
    """The `src/*.c` paths the frozen configuration compiles (docs/status.md 3.31).

    `build/emacs-ref/src/Makefile`'s platform object variables are empty for this target, so the
    platform backends (`w32*`, `cygwin*`, `haiku*`, `pgtk*`, `xrdb`, `widget`, `gfilenotify`,
    …) are never compiled here — their functions are live text to the preprocessor but nothing
    in this configuration builds them, and their headers are not on the target.  The list is
    generated from `make -n` (its header records the command), and this function is what turns
    those files into "the port is an empty unit plus a note" instead of demanding Windows/X11
    code.  `lib/` is not in the list: every lib object the frozen build wants was built.
    """
    path = Path(__file__).resolve().parent.parent / "docs" / "baseline" / "frozen-build-sources.txt"
    if not path.is_file():
        return None
    return {line.strip() for line in path.read_text(encoding="utf-8").splitlines()
            if line.strip() and not line.startswith("#")}


FROZEN_BUILD_SOURCES = _load_frozen_build_sources()


# The directories a ported unit can live in, the same set `femacs-build` walks (docs/port-map.md pairs
# every reference file with a target path).  `not_built_on_target` and the empty-unit note used
# to look at `src/` alone, which is why a lib-src or nt file could never be recognised as one the
# frozen configuration excludes (2026-10-04, the batch-F opening).
UNIT_DIRS = ("src", "lib", "lib-src", "lwlib", "oldXMenu", "exec", "nt", "msdos")


def not_built_on_target(c_path) -> bool:
    """True for an `src/*.c` translation unit the frozen build's source lists exclude (§3.31).

    Only `.c` files: the baseline lists the translation units `make -n` compiles, and a header
    (`blockinput.h`) is never in it — treating headers as "not built" made every mirror compare
    trivially clean, which is exactly the kind of silent hole the rule was meant to close.
    """
    if FROZEN_BUILD_SOURCES is None:
        return False
    path = Path(c_path)
    if path.suffix != ".c":
        return False
    parts = path.parts
    key = "/".join(parts[-2:]) if len(parts) >= 2 else str(c_path)
    return key.split("/")[0] in UNIT_DIRS and key not in FROZEN_BUILD_SOURCES


def clear_unbuilt_inventory(inv: dict) -> int:
    """Blank an inventory for a file the frozen build does not compile; return the item count.

    The line count stays (the ledger header keeps it); `not_built_on_target` is what tells the
    drift check to stay out of the way, since an empty port is naturally shorter than the C.

    `struct_fields` is cleared too: the ledger's "Types and their fields" section is printed from
    it, so leaving it behind made a not-built ledger say "nothing is required here" and then list
    the deferred struct fields (several under the anonymous containers `inventory` names
    `<anon@N>` — noise, not documentation).  The count moves into the header's "deferred"
    sentence instead, which is what the ledger is for.
    """
    total = 0
    for key in ("functions", "defuns", "macros", "constants", "globals", "types", "subrs",
                "struct_fields"):
        if key in inv and isinstance(inv[key], (list, dict)):
            total += len(inv[key])
            inv[key] = {} if isinstance(inv[key], dict) else []
    inv["not_built_on_target"] = total
    return total


def _without_dead_branches(fn):
    """Call FN with `ci`'s dead-branch filter replaced by "every line is live".

    PORTING.md P-86 transcribes a file whose whole body hangs on an `#if` the frozen
    configuration makes false (both arms kept, the gate written as a lowercase feature of
    the macro the reference tests).  For such a file the *live* line subset `ci.inventory`
    computes has none of that text, so the three existence rules below read a correct port
    as inventing names.  The widened reference set is the file's **entire** text, extracted
    by `ci`'s own extractors and comment blanking - only the liveness map is dropped, so a
    name still has to sit where the extractor recognises a definition (a mention in a
    comment, or a call, is not one).
    """
    saved, saved_blinded = ci.dead_branch_map, ci.BLINDED
    ci.dead_branch_map = lambda text, path=None: [True] * (text.count("\n") + 1)
    # `BLINDED` as well, and for `cinventory`'s own reason (its `function_spans` says it): with
    # every line looking live, a `static` prototype inside a *dead* arm would wrongly give a
    # definition internal linkage - frame.c 82's `static void gui_report_frame_params (...)` is
    # inside the same `#ifdef HAVE_WINDOW_SYSTEM` its definition at 5409 is, so reading the two
    # lines as one live program would make the port's `no_mangle` look invented when the frozen
    # configuration simply has neither line.  `BLINDED` turns that back-off on: linkage is read
    # from the definition's own specifiers, which is the only text that decides it here.
    ci.BLINDED = True
    try:
        return fn()
    finally:
        ci.dead_branch_map, ci.BLINDED = saved, saved_blinded


def whole_file_defun_names(text: str) -> set[str]:
    """The `DEFUN (...)` C names of TEXT, dead arms included (P-86).

    `ci.defuns` is the live rule's own extractor; it matches the raw text (the docstring is
    a comment, so the text cannot be comment-blanked before the match) and consults the
    liveness map only to skip dead lines - which is the one thing dropped here.
    """
    return {d["c_name"] for d in _without_dead_branches(lambda: ci.defuns(text))}


def whole_file_exported_names(text: str) -> set[str]:
    """The non-`static` function definitions of TEXT, dead arms included (P-86).

    `ci.functions` is `ci.inventory`'s function scan (the same `static` verdict the live
    rule uses); a `DEFUN (...)` is a macro invocation, not a definition, so it is absent
    here as it is there.
    """
    return {f["name"] for f in _without_dead_branches(lambda: ci.functions(text))
            if not f.get("static")}


def whole_file_defsubr_names(text: str) -> set[str]:
    """The `defsubr (&S...)` spellings of TEXT, dead arms included (P-86).

    A `defsubr` is a call site rather than a definition, so the live rule's extraction is
    the regex over the comment-blanked text; the same regex runs here with no liveness
    filter, and `blank_comments` is what keeps a `defsubr` written inside a comment out.
    """
    return set(re.findall(r"defsubr\s*\(\s*&\s*(S\w+)\s*\)", ci.blank_comments(text)))


def read_exported_substitutions(path: Path) -> list[tuple[str, str, str]]:
    """`<composing macro>\t<port prefix>\t<reason>` rows for exported-symbol renames.

    `docs/ports/exported-symbol-substitutions.tsv`: a reference name that a *function-like*
    macro composes and that this tree renames in the same position (PORTING.md 0.1-19's name
    half - `android.h` 344's `NATIVE_NAME(name)` pastes the reference's own Java package in
    front of its argument, and the class this tree loads is `org.femacs.EmacsNative`, so every
    JNI definition carries the renamed prefix as `#[unsafe(export_name = "Java_org_femacs_…")]`,
    `docs/ports/excluded-macros.txt` 150 / status 3.503).  The first column names the *macro*,
    not the reference symbol: the reference's own package identity is read out of the reference
    text (the paste's prefix) and is deliberately not spelled in this tree's prose
    (`tools/check-declarations.py`'s own-voice rule - the `docs/ports/excluded-macros.txt` 150
    elision).
    """
    out: list[tuple[str, str, str]] = []
    if not path.is_file():
        return out
    for line in path.read_text(encoding="utf-8").splitlines():
        if not line.strip() or line.startswith("#"):
            continue
        parts = line.split("\t")
        if len(parts) >= 3:
            out.append((parts[0].strip(), parts[1].strip(), parts[2].strip()))
    return out


def substituted_exports(c_path: Path, c_source: str, invented: set[str],
                        rows: list[tuple[str, str, str]]) -> set[str]:
    """Port symbols whose reference twin a function-like paste macro composes.

    A row names the composing macro and the port's prefix.  The reference's own prefix is read
    from the *reference text*: a `#define <macro> (x) <reference prefix>##x` (in the file or one
    of the headers it includes, with the `.in.h` twin tried too) is the evidence that a name of
    the composed shape exists.  A candidate is then an `invented` symbol carrying the port
    prefix; it is accepted only when that same C text invokes the macro with exactly the
    candidate's suffix as its argument.  The macro definition, the invocation and the recorded
    pair are all required, so no other symbol is accepted by this path.
    """
    if not invented or not rows:
        return set()
    texts = [c_source]
    for inc in re.findall(r'#\s*include\s+"([^"]+)"', c_source):
        candidates = [c_path.parent / inc]
        if inc.endswith(".h"):
            candidates.append(c_path.parent / (inc[:-2] + ".in.h"))
        for cand in candidates:
            if cand.is_file():
                texts.append(cand.read_text(encoding="utf-8", errors="replace"))
    out: set[str] = set()
    for macro, port_prefix, _reason in rows:
        composing = any(re.search(r"#\s*define\s+" + re.escape(macro)
                                  + r"\s*\(\s*(\w+)\s*\)\s*[A-Za-z_]\w*\s*##\s*\1\b", text)
                        for text in texts)
        if not composing:
            continue
        for symbol in invented:
            if not symbol.startswith(port_prefix):
                continue
            suffix = symbol[len(port_prefix):]
            if re.search(rf"\b{re.escape(macro)}\s*\(\s*{re.escape(suffix)}\s*\)", c_source):
                out.add(symbol)
    return out


def compare(c_path: Path, rs_path: Path, strict_lines: bool = True,
            excluded: dict[str, str] | None = None,
            macro_notes: dict[str, set[str]] | None = None,
            excluded_objects: dict[str, dict[str, str]] | None = None,
            exported_substitutions: list[tuple[str, str, str]] | None = None,
            ledger: Path | None = None) -> list[str]:
    c = ci.inventory(c_path)
    # status 3.31: nothing in this configuration compiles such a file, so a unit that ports it
    # as the empty shape (no `fn` at all — the note file) is complete as it stands.
    # A unit that *did* port the text (vm-limit.rs, tparam.rs, … were ported before this rule)
    # keeps the full comparison: the exemption is for the empty shape, not for the file.
    #
    # The drift check below reads this same predicate instead of
    # `not_built_on_target`'s item count: a file whose *whole* body is dead
    # (dbusbind.c's `#ifdef HAVE_DBUS`, msdos.c's `#ifdef MSDOS`) clears zero
    # items, and a count of 0 is falsy — the exception then stopped applying and
    # an empty port was reported as ~99% line drift (status 3.58).
    empty_unbuilt = not_built_on_target(c_path) and not re.search(
        r"\bfn\s+\w+", rs_path.read_text(encoding="utf-8", errors="replace"))
    if empty_unbuilt:
        clear_unbuilt_inventory(c)
    r = rust_inventory(rs_path)
    excluded = excluded or {}
    macro_notes = macro_notes or {}
    excluded_objects = excluded_objects or {}
    exported_substitutions = exported_substitutions or []
    problems: list[str] = []

    # PORTING.md P-86: a unit whose whole body hangs on an `#if` the frozen configuration
    # makes false is transcribed as it stands, so its DEFUNs, `defsubr` calls and non-`static`
    # definitions are all *absent* from the live subset `ci.inventory` gives `c`.  The three
    # existence rules below therefore also consult a set extracted from the file's **entire**
    # text (`whole_file_*` above); each is computed only when the live sets already disagree,
    # and the extractor is the same one, so this only widens "does this name exist in the
    # reference", never "does the port have what the reference's live text requires".
    whole: dict[str, set[str]] = {}

    def whole_reference(which: str) -> set[str]:
        names = whole.get(which)
        if names is None:
            text = _text_for(c_path)
            names = {"defun": whole_file_defun_names,
                     "function": whole_file_exported_names,
                     "defsubr": whole_file_defsubr_names}[which](text)
            whole[which] = names
        return names

    c_funcs = {f["name"] for f in c["functions"]}
    # Only a *definition* answers for a C function.  The mirrors a unit includes declare
    # things they do not define (`indirect_function` is data.c's, declared in lisp.rs), and
    # counting those declarations as definitions hid five functions from this rule and from
    # the stub check (review A's F2): `r["bodies"]` is exactly the names with a body.
    rust_names = (set(r["bodies"]) | set(r["macros"]) | set(r["statics"])
                  | set(r["constants"]))
    for name in sorted(c_funcs - rust_names - set(excluded)):
        problems.append(f"missing function {name}")

    for name in sorted(set(c["macros"]) - set(r["macros"]) - set(r["constants"]) - set(r["functions"])
                       - set(excluded)):
        problems.append(f"missing macro {name}")
    known_excluded = sorted(set(c["macros"]) & set(excluded))
    if known_excluded:
        print(f"  ({len(known_excluded)} C macros have a recorded Rust counterpart: "
              + ", ".join(known_excluded[:6]) + (" ..." if len(known_excluded) > 6 else "") + ")")
    # A name C defines in more than one configuration branch: `c["macros"]` keeps the *last*
    # definition, which for a frozen configuration is often the wrong one (`No_Cursor` is
    # `(NULL)` for this target and `0` in the Android branch; `GCForeground` is `0x01` and
    # `ANDROID_GC_FOREGROUND`).  The port spells the frozen branch (P-08), and until the
    # extractor evaluates `#if`s against the frozen configuration (P-66) the body of such a
    # macro is not compared — its presence still is.  The constants rule above already skips
    # them for the same reason.
    branch_macros = sorted(name for name in c["macros"]
                           if c["macro_duplicates"].get(name, 0) > 1 and name not in excluded)
    if branch_macros:
        print(f"  ({len(branch_macros)} C macros have several definitions (configuration "
              "branches), body not compared: " + ", ".join(branch_macros[:6])
              + (" ..." if len(branch_macros) > 6 else "") + ")")
    for name, macro in sorted(c["macros"].items()):
        if name in excluded:
            continue
        if c["macro_duplicates"].get(name, 0) > 1:
            continue
        rust_body = macro_body_of(r, name)
        if rust_body is None:
            continue          # absence is reported by the missing-macro rule above
        if not rust_body.strip():
            problems.append(f"macro {name} has an empty body")
            continue
        allowed = note_tokens(macro_notes, name)
        # A macro's own parameter names are not semantics: Rust metavariables may be
        # spelled differently (C's `VAR`/`lastlispfield` vs `$var`/`$field`).
        params = {x.strip().lower() for x in macro["args"].split(",") if x.strip()}
        missing = ((body_tokens(macro["body"]) - params) - body_tokens(rust_body))
        missing = set() if "*" in allowed else (missing - allowed)
        if missing:
            problems.append("macro " + name + " does not mention "
                            + ", ".join(sorted(missing)) + " (C body: "
                            + re.sub(r"\s+", " ", macro["body"])[:60] + ")")
        if "*" in allowed:
            # A note that exempts *every* token of the body (lisp.h's XUNTAG and the other
            # "the port writes this with Rust spellings" rows) leaves nothing for an
            # occurrence floor to count: C's body has no counterpart in the port by
            # construction, so requiring the family count would fail on the port's own
            # spelling (the function loop already skips these, line ~1240).
            continue
        problems.extend(alias_count_problems(macro["body"], rust_body, skip_short=False))
    # PORTING.md P-05: the stack pool's two entry points are the port's own names - C has no
    # `alloca` symbol and no pool, and every unit that takes `SAFE_ALLOCA` bytes calls them
    # across crates - so they are the one deliberate class of port-only exports.  Everything
    # else that carries `#[unsafe(no_mangle)]` must correspond to a C definition (the
    # `emacs_fclose`/P-52 rule).
    PORT_ONLY_EXPORTS = {"sa_stack_alloc", "sa_stack_mark",
                         "sa_stack_release_to"}

    def norm_const (v: str) -> str:
        v = v.strip()
        v = {"true": "1", "false": "0"}.get (v, v)
        # C spells an integer literal with a type suffix (`1ul`, `0xffffffffUL`,
        # `0xc96996dcUL`) and Rust has no such suffix, so the two spellings are the
        # same value; the suffix used to force an exact-text comparison that only
        # `1ul` could satisfy, which Rust cannot even write (regex.h 76's
        # `RE_BACKSLASH_ESCAPE_IN_LISTS`).  Normalising to the decimal value is what
        # the comparison means, and it subsumes the notes rows that exempted the
        # hex spelling one by one.
        m = re.fullmatch (r"(-?)(0[xX][0-9a-fA-F]+|0[bB][01]+|0[oO][0-7]+|[0-9]+)[uUlL]*", v)
        if m:
            sign, digits = m.group (1), m.group (2)
            # C's octal form is a leading 0 with no `x`/`b` (`0200` is 128, and
            # syntax.c's `skip_chars` writes `0400`/`0200`): reading it as decimal made
            # the port's correct `0o400`/`0o200` look like a missing constant.  Binary is
            # C23's `0b` (or `0B`), hex the usual pair.
            if digits[:2].lower () == "0x":
                base, digits = 16, digits[2:]
            elif digits[:2].lower () == "0b":
                base, digits = 2, digits[2:]
            elif digits[:2].lower () == "0o":
                # Rust spells an octal literal `0o4000`; C's is `04000` with no prefix of its
                # own, so without this the port's faithful spelling was reported as a missing
                # constant (nt/inc/ms-w32.h 132's O_NONBLOCK, found by the nt/inc lane).
                base, digits = 8, digits[2:]
            elif len (digits) > 1 and digits[0] == "0":
                base = 8
            else:
                base = 10
            try:
                return sign + str (int (digits, base))
            except ValueError:
                return v
        return v

    for name, value in sorted(c["constants"].items()):
        if name not in r["constants"] and name not in r["variants"]:
            # A constant C names is a constant the port must name: dropping an enum
            # member or a literal `#define` used to pass unnoticed (review B's M14).
            if name in excluded or c["macro_duplicates"].get (name, 0) > 1:
                continue
            problems.append(f"missing constant {name}")
            continue
        if name not in r["constants"]:
            # C's enum member lives in a Rust enum: compare the values when both sides
            # spell a literal, and stay quiet when either side is an alias/expression.
            rust_variant = r["variants"][name]
            if value.strip().isdigit() and rust_variant.strip().isdigit() \
                    and value.strip() != rust_variant.strip():
                problems.append(f"constant {name}: C {value} vs Rust enum {rust_variant}")
            continue
        # A macro the C defines more than once depends on a configuration branch; the
        # port spells the frozen branch's value (P-08), so neither comparison applies.
        if c["macro_duplicates"].get (name, 0) > 1:
            continue
        # Values that are not literals (an expression, a cast, an alias) used to be
        # skipped entirely, so `DBL_MAX_10_EXP + 50` could become `+ 500` with every
        # gate green (review D's F3).  They are compared by the tokens of the
        # expression now; the literal cases below keep the value comparison.
        if not re.fullmatch (r"-?0[xX][0-9a-fA-F]+|-?\d+|[0-9]+[uUlL]*|'.*'|\".*\"", value.strip ()):
            expr_allowed = note_tokens(macro_notes, name)
            if "*" not in expr_allowed:
                rust_expr = r["constants"][name]
                missing_expr = body_tokens(value) - body_tokens(rust_expr) - expr_allowed
                if missing_expr:
                    problems.append ("constant " + name + " does not mention "
                                     + ", ".join(sorted(missing_expr))
                                     + " (C value: " + re.sub(r"\s+", " ", value.strip())[:60] + ")")
            continue
        # A string literal is compared as its *value*: C spells a code point with
        # byte escapes (`"\xE2\x80\x98"`), Rust with `"\u{2018}"`, and the two
        # are the same bytes (PORTING.md 5.1).
        rust_value = r["constants"][name].strip()
        if value.strip().startswith('"') and is_string_literal(rust_value):
            if decode_c_string(value) != rust_string_bytes(rust_value):
                problems.append(f"constant {name}: C {value} vs Rust "
                                f"{r['constants'][name]} (different bytes)")
            continue
        if r["constants"][name] in ("", "0") and norm_const (value) == "0":
            continue
        rust_normalized = norm_const(r["constants"][name])
        if re.fullmatch(r'-?\d+', norm_const(value)):
            with ci.blind_conditions(c_path):
                evaluated = rust_integer_value(r["constants"][name], r["constants"],
                                               ci.CONDITION_MACROS_BASE)
            if evaluated is not None:
                rust_normalized = str(evaluated)
        if rust_normalized != norm_const (value):
            problems.append (f"constant {name}: C {value} vs Rust {r['constants'][name]}")

    for subr in c["defuns"]:
        # One C subr can have *two* `DEFUN`s - one per arm (`x-file-dialog` is
        # `USE_MOTIF`'s first and the toolkit-less one's second, and C's first carries
        # only the `SKIP: real doc` placeholder) - and the frozen configuration makes
        # exactly one of them live.  C's live arm is therefore matched by the candidate
        # with the fewest complaints, not by file order: which one is live is the C
        # side's business (P-86), and the port carries both arms in C's order.
        candidates = [x for x in r["subrs"] if x["c_name"] == subr["c_name"]]
        if not candidates:
            problems.append(f"missing subr {subr['c_name']} ({subr['lisp_name']})")
            continue
        def subr_problems(match):
            rows = []
            if match["lisp_name"] != subr["lisp_name"]:
                rows.append(f"subr {subr['c_name']}: Lisp name {match['lisp_name']} "
                            f"vs {subr['lisp_name']}")
            for key in ("min", "max"):
                if match[key].strip() != subr[key].strip():
                    rows.append(f"subr {subr['c_name']}: {key} {match[key]} vs {subr[key]}")
            # The interactive spec is compared by value: C splices a multi-line
            # literal away, and a prompt's own spacing is meaning (P-24).
            if spec_value(match["n"]) != spec_value(subr["n"]):
                rows.append(f"subr {subr['c_name']}: n {match['n']} vs {subr['n']}")
            if match["doc_digest"] is None:
                rows.append(f"subr {subr['c_name']}: no docstring found on the Rust side")
            elif match["doc_digest"] != subr["doc_digest"]:
                rows.append(f"subr {subr['c_name']}: docstring differs")
            return rows
        best = min((subr_problems(x) for x in candidates), key=len)
        problems.extend(best)

    # P-28 (PORTING.md 0.1-11): the generated `EXFUN` prototype is shadowed by the
    # definition in the unit that defines the subr, so Rust itself cannot compare
    # them (a wrong arity or a missing `-> !` would compile).  The gate compares
    # each `DEFUN!` definition against the DEFUN table of the reference file.
    def param_types(maxargs: str) -> list[str] | None:
        """C's DEFUN_ARGS_<maxargs>, the parameter list the generated EXFUN gives
        every translation unit (src/lisp.h 835-854)."""
        if maxargs == "MANY":
            return ["isize", "*mut Lisp_Object"]
        if maxargs == "UNEVALLED":
            return ["Lisp_Object"]
        if maxargs.isdigit():
            return ["Lisp_Object"] * int(maxargs)
        return None

    def param_type(decl: str) -> str:
        return decl.split(":", 1)[1].strip() if ":" in decl else decl.strip()

    c_by_name = {d["c_name"]: d for d in c["defuns"]}
    defs_by_name: dict[str, list[dict]] = {}
    for d in r.get("subr_defs", []):
        defs_by_name.setdefault(d["c_name"], []).append(d)

    for name, defs in sorted(defs_by_name.items()):
        # P-86's widening is "exists anywhere in the reference's text", so the whole-file set
        # is consulted before this is called an invention; a name in neither is still one.
        if name not in c_by_name and name not in whole_reference("defun"):
            problems.append(f"DEFUN! {name}: the reference file has no such DEFUN")
        if len(defs) > 1:
            # C's own text is the authority: a subr it defines once per arm (see the note on
            # `bodies_all`) is defined the same number of times in the port, and only a
            # *surplus* definition is a defect.
            # Counted in the reference's *text*, not in the arm-filtered inventory: the point
            # is that C's file writes this DEFUN once per arm, and the port - which carries both
            # arms, P-86 (1) - must do the same.
            c_times = len(re.findall(
                r'DEFUN\s*\(\s*"[^"]*"\s*,\s*' + re.escape(name) + r'\s*,',
                c_path.read_text(encoding="utf-8", errors="replace")))
            if not c_times or len(defs) > c_times:
                problems.append(f"DEFUN! {name}: defined {len(defs)} times in this file")
    # A subr the port does not define at all is already one problem ("missing subr"
    # above); the second report is the same fact twice (review B's D6).
    undefined = {d["c_name"] for d in c["defuns"]
                 if not any(x["c_name"] == d["c_name"] for x in r["subrs"])}
    for name in sorted(c_by_name):
        if name in undefined:
            continue
        if name not in defs_by_name:
            problems.append(f"DEFUN! {name}: the reference DEFUN has no `DEFUN!` definition")

    for d in r.get("subr_defs", []):
        ref = c_by_name.get(d["c_name"])
        if ref is None:
            continue
        want_types = param_types(ref["max"])
        if want_types is None:
            problems.append(f"DEFUN! {d['c_name']}: unparsable reference maxargs "
                            f"{ref['max']!r}")
        else:
            got_types = [param_type(x) for x in d["params"]]
            if len(got_types) != len(want_types):
                problems.append(f"DEFUN! {d['c_name']}: {len(got_types)} parameters, "
                                f"maxargs {ref['max']} needs {len(want_types)}")
            elif got_types != want_types:
                problems.append(f"DEFUN! {d['c_name']}: parameters {got_types} but "
                                f"maxargs {ref['max']} needs {want_types}")
        want_noreturn = "noreturn" in ref.get("flags", "")
        if d["noreturn"] != want_noreturn:
            problems.append(f"DEFUN! {d['c_name']}: attributes noreturn "
                            f"{'missing' if want_noreturn else 'unexpected'} "
                            f"(the reference declares it, so the definition must be `-> !`)")

    # `syms_of_*` registers the file's subr records; the reference file's own
    # calls are the source of truth, because a few are not what the DEFUN table
    # suggests (upstream never registers minibuf.c's Fread_function, and font.c /
    # frame.c register records that live in the .m side, PORTING.md P-31).
    # Only the *live* calls are required: a `defsubr` inside an untaken `#if` is not part of
    # the reference's own program for this configuration, and neither is the subr it names
    # (data.c's three HAVE_NATIVE_COMP registrations and w32fns.c's HAVE_NTGUI ones).  The
    # condition table is the one `main` installed, so the verdict is the frozen build's.
    c_defsubr_text = ci.blank_comments(c_path.read_text(encoding="utf-8", errors="replace"))
    c_defsubr_live = ci.dead_branch_map(c_defsubr_text)
    c_defsubr = set()
    for m in re.finditer(r"defsubr\s*\(\s*&\s*(S\w+)\s*\)", c_defsubr_text):
        line = c_defsubr_text.count("\n", 0, m.start())
        if line < len(c_defsubr_live) and not c_defsubr_live[line]:
            continue
        c_defsubr.add(m.group(1))
    r_defsubr = set(re.findall(r"defsubr\s*\(\s*&\s*(?:raw\s+(?:const|mut)\s+)?(S\w+)\s*\)",
                               r.get("flat_own", "")))
    for name in sorted(c_defsubr - r_defsubr):
        if c.get("not_built_on_target"):
            break                     # status 3.31: nothing here is compiled on this target
        problems.append(f"missing defsubr (&raw const {name})")
    # `r_defsubr` names the port registers; the reference must register each of them
    # *somewhere* - the live checklist below is unchanged, but a registration the frozen
    # configuration does not compile still exists in the file's text (P-86).
    unexpected = sorted(r_defsubr - c_defsubr)
    if unexpected:
        unexpected = sorted(set(unexpected) - whole_reference("defsubr"))
    for name in unexpected:
        problems.append(f"unexpected defsubr (&{name}): the reference file does not register it")

    # A crate-root declaration of a subr name collides with the unit's own
    # definition (E0428); C's prototypes come from globals.h only.
    if not str(rs_path).endswith("globals.rs"):
        for name in re.findall(
                r"\b(?:pub(?:\([^)]*\))?\s+)?(?:unsafe\s+)?(?:extern\s+\"C\"\s+)?fn\s+"
                r"(F\w+)\s*\([^;{]*?\)\s*[^;{]*?;", r.get("flat_own", "")):
            if name in c_by_name:
                problems.append(f"{name} is declared at crate root; C's prototype for a "
                                f"subr comes from globals.h (E0428)")

    def flatten_with_wrappers (name: str, seen: set[str]) -> list[str]:
        if name in seen:
            return []
        seen.add(name)
        out: list[str] = []
        for field in r["structs"].get(name, []):
            out.append(field)
            nested = r["struct_types"].get((name, field))
            if nested and nested in r["structs"]:
                out.extend(flatten_with_wrappers(nested, seen))
        return out

    def flatten (name: str, seen: set[str]) -> list[str]:
        """Rust field names of a struct, recursing into named nested structs, so
        the comparison matches cinventory's flattened C view."""
        if name in seen:
            return []
        seen.add(name)
        out: list[str] = []
        for field in r["structs"].get(name, []):
            nested = r["struct_types"].get((name, field))
            if nested and nested in r["structs"]:
                # cinventory flattens nested members away, so the wrapper name is
                # not part of the C field list either
                out.extend(flatten(nested, seen))
            else:
                out.append(field)
        return out

    for field in c["struct_fields"]:
        if field["bitfield"]:
            continue
        rust_fields = flatten(field["container"], set()) + flatten_with_wrappers (field["container"], set ())
        if not rust_fields:
            continue          # struct is declared in another file's mirror
        if field["name"] not in rust_fields:
            problems.append(f"missing field {field['container']}.{field['name']}")
    # Field *membership* is compared by name; field *order* is enforced by the
    # generated layout assertions (femacs-build layout-check), which use the C compiler's
    # own offsets, and by the fact that the mirror keeps the C declaration order.
    # Bitfields are skipped on the C side because the port packs them explicitly
    # (PORTING.md 1.3), and anonymous unions are flattened differently by the two
    # extractors, so names are collected from both views.
    for name in sorted(r["structs"]):
        c_fields = [f["name"] for f in c["struct_fields"]
                    if f["container"] == name and not f["bitfield"]]
        if not c_fields:
            continue
        rust_names = set(flatten(name, set())) | set(flatten_with_wrappers(name, set()))
        missing = [f for f in c_fields if f not in rust_names]
        if missing:
            problems.append(f"struct {name}: missing fields {missing}")

    # An object the mirror does not carry on purpose (docs/ports/excluded-objects.txt, status
    # 3.900): the name's definition is the unit's own, so the mirror may not repeat it - the
    # declaration would be `E0428` in the single-crate layout - and the readers declare it at
    # their use sites.  The skip prints its own count, and a row that names an object the
    # reference does not declare is a problem, so the table cannot rot.
    object_rows = excluded_objects.get("/".join(c_path.parts[-2:]), {})
    recorded: list[str] = []
    for obj in c["globals"]:
        if obj["name"] not in set(r["statics"]) | set(r["constants"]):
            if obj["name"] in object_rows:
                recorded.append(obj["name"])
                continue
            problems.append(f"missing file-scope object {obj['name']}")
    declared_objects = {o["name"] for o in c["globals"]}
    for name in object_rows:
        if name not in declared_objects:
            problems.append(f"excluded object {name} is not declared by this reference "
                            f"(docs/ports/excluded-objects.txt row is stale)")
    if recorded:
        print(f"  ({len(recorded)} file-scope object(s) recorded as not carried, with their "
              f"reasons: {', '.join(sorted(recorded))})")

    # A C aggregate the frozen build compiles has to appear on the Rust side under one of its names
    # - the tag or the typedef alias.  Nothing asked that until now: the field loop above walks the
    # *Rust* containers, so a whole struct the mirror lacks was invisible (haikuterm.h's
    # `haikufont_info` is the live example, visible only through its ledger's unchecked box, status
    # 3.149/3.151).  The scope is the one 3.152 measured: frozen translation units only (a platform
    # backend's text is deferred to the platform target and its unit is the recorded empty shape),
    # headers included (a mirror carries its header's live declarations), and anonymous aggregates
    # without an alias skipped - they have no name the two sides could agree on.
    rel = "/".join(c_path.parts[-2:])
    in_scope = c_path.suffix == ".h" or FROZEN_BUILD_SOURCES is None or rel in FROZEN_BUILD_SOURCES
    if in_scope:
        containers: dict[str, dict] = {}
        for field in c["struct_fields"]:
            entry = containers.setdefault(field["container"],
                                          {"fields": 0, "alias": field.get("alias")})
            entry["fields"] += 1
        for name, info in sorted(containers.items()):
            if info["fields"] == 0:
                continue                     # a forward declaration, not a definition
            if name.startswith("<anon") and not info["alias"]:
                continue                     # no contract name
            candidates = {name} | ({info["alias"]} if info["alias"] else set())
            if candidates & (set(r["structs"]) | r["aliases"]):
                continue
            # A file whose own ledger still has unchecked boxes already says "not done yet", and
            # the reason is usually a dependency the port cannot satisfy in this round:
            # haikuterm.h's `haikufont_info` needs `struct font` by value, and include/font.rs is a
            # WIP slice that does not carry it yet, so the record can only be written once font.h's
            # mirror grows it.  Rather than force a stub or hide the gap, the check names the
            # deferral on stderr and leaves the ledger's box as the signal (status 3.154).
            if ledger is not None and UNCHECKED_BOX.search(ledger.read_text(encoding="utf-8")):
                print(f"missing type deferred: {rel} "
                      f"{'/'.join(sorted(candidates))} (the ledger has unchecked boxes)",
                      file=sys.stderr)
                continue
            problems.append("missing type " + "/".join(sorted(candidates)))

    # Function bodies get the same token containment as macro bodies (review C's 13-
    # mutation matrix for casetab.rs: a wrong setter, a dropped call or a changed field
    # all passed every gate).  Numbers count, so `i < 128` vs `i < 127` is visible.
    c_source = c_path.read_text(encoding="utf-8", errors="replace")
    # A type name declared in this very file (a struct/union tag, a typedef) is part of a
    # declaration, not of the body's meaning, and the port spells them per its own rules.
    local_types = {f["container"].lower() for f in c["struct_fields"]}
    local_types |= {m.group(1).lower()
                    for m in re.finditer(r"^\s*typedef\b[^;{}]*\b([A-Za-z_]\w*)\s*;", c_source, re.M)}
    # `[ \t]*`, not `\s*`: the loose form let a `}` at one line and a `return;`/`break;` at
    # the next register as "a type this file declares", which silently exempted `break`
    # (and any other word that follows a closing brace on the next line) from *every* body
    # in the file -- a deleted `break` compiled and passed every gate (review B's D1).
    local_types |= {m.group(1).lower()
                    for m in re.finditer(r"^[ \t]*\}[ \t]*([A-Za-z_]\w*)[ \t]*;", c_source, re.M)}
    # C's declaration specifiers (`struct`, `union`, `const`, `signed`, ...) are already in
    # MACRO_TOKEN_SKIP, so a `struct Lisp_Symbol *sym;` declaration costs only the type
    # name, which the mirror spells too (`let mut sym: *mut Lisp_Symbol`).  Review B's D4
    # measured that adding them here again changes no body's verdict.
    # Subrs are `DEFUN` invocations, so `c["functions"]` has never listed them and their
    # bodies were compared by nothing at all (P-78: a `Feq` body mutation passed every
    # gate).  Both kinds go through the same check now.
    body_names = [("function", f["name"]) for f in c["functions"]]
    body_names += [("subr", d["c_name"]) for d in c["defuns"]]
    for kind, name in body_names:
        if name in excluded:
            continue
        allowed = note_tokens(macro_notes, name) | local_types
        if "*" in allowed:
            continue
        rust_body = r["bodies"].get(name)
        # `c_body_text`/`body_is_empty` run `dead_branch_map` again through
        # `ci.function_spans`, i.e. *after* `inventory()` left its scope.  Without this the
        # macro table decided liveness for files that must stay blind, and a dead branch
        # made the body compare as "absent" (review A's F2: `doprnt.c`'s `exprintf`).
        with ci.blind_conditions(c_path):
            c_text = c_body_text(c_source, name)
        if rust_body is None or c_text is None:
            continue
        # The port may carry one definition per arm, and C's live arm corresponds to exactly
        # one of them: the candidates are tried in file order and the arm with the fewest
        # complaints wins, so a faithful second arm is not reported as a broken first one.
        candidates = r.get("bodies_all", {}).get(name) or [rust_body]
        # The tables spell a reference file the way the reference tree does (`src/emacs.c`),
        # while this loop holds a repository-relative path (`emacs/src/emacs.c`).
        c_rel = str(c_path.relative_to(HERE.parent)) if str(c_path).startswith(
            str(HERE.parent)) else str(c_path)
        c_rel = c_rel[len("emacs/"):] if c_rel.startswith("emacs/") else c_rel
        for alias in FUNCTION_ALIASES.get((c_rel, name), []):
            candidates = candidates + (r.get("bodies_all", {}).get(alias)
                                       or ([r["bodies"][alias]] if alias in r["bodies"] else []))
        best: list[str] | None = None
        for candidate in candidates:
            rows: list[str] = []
            missing = (body_tokens(c_text, skip_short=True)
                       - body_tokens(candidate, skip_short=True)) - allowed
            if missing:
                rows.append(f"{kind} {name} does not mention " + ", ".join(sorted(missing)))
            rows.extend(alias_count_problems(c_text, candidate, skip_short=True))
            rows.extend(va_arg_problems(c_text, candidate))
            if not rows:
                best = []
                break
            if best is None or len(rows) < len(best):
                best = rows
        problems.extend(best or [])

    with ci.blind_conditions(c_path):
        empty_in_c = {f["name"] for f in c["functions"]
                      if body_is_empty(c_path, f["name"])}
    # A Rust function whose name the reference also uses — as a function, a macro or a
    # constant — must not be a stub.  Helpers with no C counterpart (lisp_h_*,
    # pointee_size, …) belong to no ledger and are not scanned here.
    c_any_name = c_funcs | set(c_by_name) | set(c["macros"]) | set(c["constants"]) | set(excluded)
    for name, body in sorted(r["bodies"].items()):
        if name not in c_any_name:
            continue
        flat = re.sub(r"\s+", "", body)
        if name in empty_in_c:
            continue          # the C body is empty too (for example a no-op hook)
        if STUB_RE.search(body) or flat in ("", "()"):
            problems.append(f"stub or empty body in fn {name}")

    is_header_like = str(c_path).endswith(".h")
    # C's non-`static` definitions are *exported symbols* (PORTING.md 0.2): a plain
    # `pub fn` compiles but carries no C name, so the next translation unit that calls it
    # cannot link — and no single-unit gate can see that (review A's F1 named
    # floatfns.c's extract_float, fmod_float and double_integer_scale).  The `DEFUN!`
    # macro emits `#[unsafe(no_mangle)]` itself, so subrs are excluded.
    # Header definitions are `INLINE` (the port maps them to `#[inline(always)] fn`,
    # P-12/P-37) and need no symbol, so the rule only applies to unit files.
    subr_names = {sub["c_name"] for sub in r["subrs"]}
    own_text = rs_path.read_text(encoding="utf-8", errors="replace")

    def defined_name_after_attribute(text: str, pos: int) -> str | None:
        """The `fn NAME` an attribute at POS attaches to, skipping the attributes,
        comments and whitespace in between.

        The previous rule looked back a fixed 400 characters from the first `fn NAME`
        in the file, which is both fragile (a long comment between the attribute and the
        definition reads as "no attribute") and blind in the other direction: an extra
        `#[unsafe(no_mangle)]` on a C-`static` helper inventing an exported symbol was
        never reported (review B's M2, with mutation evidence).
        """
        i = pos
        while True:
            m = re.compile(r"(?:\s+|/\*.*?\*/|//[^\n]*|#!?\[[^\]]*\])+", re.S).match(text, i)
            if m is None:
                break
            i = m.end()
        # `extern "system"`/`"stdcall"` are what the port spells C's WINAPI/CALLBACK with
        # (PORTING.md §5.1), so a definition that keeps C's linkage must be recognised here too:
        # `nt/runemacs.c`'s `WinMain` is the first non-static WINAPI definition in the tree, and
        # the narrower rule reported it as missing `#[unsafe(no_mangle)]` (status 3.468).
        m = re.compile(r'(?:pub\s+)?(?:unsafe\s+)?'
                       r'(?:extern\s+"(?:C|system|stdcall)"\s+)?fn\s+([A-Za-z_]\w*)').match(text, i)
        return m.group(1) if m else None

    # `#[unsafe(export_name = "X")]` exports a symbol the same way `#[unsafe(no_mangle)]`
    # does, and it is what a gnulib replacement needs: where a module *replaces* a libc
    # function, C's object defines the renamed symbol - measured, `T _rpl_mktime` in
    # `build/emacs-ref/lib/mktime.o` and `T _rpl_re_search` in the reference
    # `src/regex-emacs.o` (PORTING.md 10.13).  The `mempcpy` example this comment used to
    # give was wrong: that rename sits inside the generated <string.h>'s `# if 0` (line 1025)
    # and C's object emits `T _mempcpy` (status 3.205, correcting 3.112).  Rust forbids
    # combining the two attributes, so the port's rule is "one of them"; the exported-name
    # comparison below then still catches an invented symbol.
    #
    # A *conditional* export is the same statement, and the port has one spelling for it:
    # C's `TEST_STATIC` (empty in the frozen configuration, `static` under TEST) becomes
    # `#[cfg_attr (not (feature = "test"), unsafe (no_mangle))]`, i.e. exported exactly when
    # the frozen configuration is the one being built - sfnt.c has 51 `TEST_STATIC` uses, and
    # the rule below read all of them as "the port keeps no symbol".  The other polarity is
    # deliberately not accepted: `#[cfg_attr (feature = "x", unsafe (no_mangle))]` means the
    # opposite (exported only where the feature is *on*), which is not what this rule asks.
    #
    # The *symbol* an item exports is what the linker sees, and it is not always the item's
    # own name: `#[unsafe(export_name = "X")]` renames it.  gmalloc.c is the case that made
    # this matter - C 61-71 renames `malloc`/`realloc`/`calloc`/`free`/`aligned_alloc` to
    # `g*` for the file's own calls and C 1657-1691 `#undef`s them and defines the plain
    # symbols in the same file, so the object exports `_malloc` *and* `_gmalloc`.  Rust
    # needs one item per symbol and the crate root already has the mirrors' declarations of
    # those names, so the port names the items `rpl_malloc` and keeps C's symbol in the
    # attribute.  Reading only the item name made those five read as invented symbols
    # (docs/status.md 3.553 records the measurement); the check below therefore compares the
    # exported symbol, in both the plain and the `cfg_attr` spelling.
    SYMBOL_ATTR = (r"#\[unsafe\((?:(no_mangle)|export_name\s*=\s*\"([^\"]*)\")\)\]"
                   r"|#\[cfg_attr\s*\(not\s*\(feature\s*=\s*\"[^\"]*\"\)\s*,"
                   r"\s*unsafe\s*\((?:(no_mangle)|export_name\s*=\s*\"([^\"]*)\")\)\s*\)\]")
    no_mangle_names = set()
    exported_symbol: dict[str, str] = {}
    for m in re.finditer(SYMBOL_ATTR, own_text):
        name = defined_name_after_attribute(own_text, m.end())
        if name is None:
            continue
        no_mangle_names.add(name)
        symbol = m.group(2) or m.group(4)
        exported_symbol[name] = symbol if symbol else name

    for f in c["functions"]:
        name = f["name"]
        if is_header_like or f.get("static") or name in excluded or name in subr_names:
            continue
        if f.get("conditional_static"):
            # The linkage is decided by the preprocessor (`#ifdef _LIBC / static / #endif`), so
            # the source text cannot say whether C exports a symbol: the object can, and
            # tools/check-symbols.py compares it wherever a reference object exists
            # (docs/status.md 3.67).
            continue
        if re.search(r"\bINLINE\b[^;{]{0,200}\b" + re.escape(name) + r"\s*\(", c_source):
            continue          # C's INLINE: internal linkage, no symbol to keep
        if not re.search(r"\bfn\s+" + re.escape(name) + r"\b", own_text):
            continue          # not defined here: the missing-function rule owns that
        if name not in no_mangle_names:
            problems.append(f"function {name} is not static in C but has no "
                            f"#[unsafe(no_mangle)] in the port (no C symbol to link)")

    # The other direction of the same rule: a `#[unsafe(no_mangle)]` in the port that C
    # does not back with a non-static definition of that name exports a symbol the
    # reference has not got (and, worse, links to whatever it finds).
    if not is_header_like:
        c_exported = {f["name"] for f in c["functions"] if not f.get("static")}
        # Functions whose linkage the preprocessor decides are exempt from this direction:
        # `#ifdef _LIBC / static / #endif` in lib/tempname.c makes an internal definition
        # external in this configuration (the reference object exports `_try_tempname_len`),
        # and the source text cannot tell the two cases apart.  The object-level gates can, and
        # they are the authority for that class (docs/status.md 3.67).
        unknown_linkage = {f["name"] for f in c["functions"] if f.get("conditional_static")}
        # gnulib's `<stem>.c` wrappers set the header's inline qualifier to
        # `_GL_EXTERN_INLINE` (`_GL_U64_INLINE`, and c-ctype.c's bare `C_CTYPE_INLINE`) —
        # the C99 inline model's "this translation unit emits the
        # external definitions" file (u64.c 18, memeq.c 17, …).  Their own text defines no
        # function, yet the object exports the *header*'s, so the header's non-static
        # functions belong to this unit's exported set (PORTING.md P-81).
        if re.search(r"#\s*define\s+\w*_INLINE\s+_GL_EXTERN_INLINE\b", c_source):
            for inc in re.findall(r'#\s*include\s+[<"]([^>"]+)[>"]', c_source):
                candidates = [c_path.parent / inc]
                if inc.endswith(".h"):
                    candidates.append(c_path.parent / (inc[:-2] + ".in.h"))
                for cand in candidates:
                    if cand.is_file():
                        c_exported |= {f["name"] for f in ci.inventory(cand)["functions"]
                                       if not f.get("static")}
                        # A header's `_GL_*_INLINE` definitions whose declarator carries
                        # attributes after the parameter list (`string.in.h` 1264-1265's
                        # `_gl_strnul`) are a shape the field scanner does not key, so the
                        # qualifier's own line is read for the name as well.
                        c_exported |= set(re.findall(
                            r"_GL_\w+_INLINE\b[^;{}\n]*?\b(\w+)\s*\(",
                            cand.read_text(encoding="utf-8", errors="replace")))
                        break
        # P-86: a non-`static` definition inside an arm the frozen configuration disables is
        # still a definition in the reference's text, so it backs the port's `no_mangle`.
        # gmalloc's five are the reason this set is built from the *exported symbols*: an
        # item named `rpl_malloc` whose attribute says `export_name = "malloc"` exports
        # `malloc`, and C 1695-2005 defines exactly that non-static function in its own text.
        symbols = {exported_symbol.get(n, n): n for n in no_mangle_names}
        invented = set(symbols) - c_exported - unknown_linkage - PORT_ONLY_EXPORTS
        if invented and exported_substitutions:
            # A *function-like* macro can compose an exported name from an argument
            # (`android.h` 344's `#define NATIVE_NAME(name) Java_org_…_EmacsNative_##name`),
            # which neither the raw-text inventory nor `reference_object_symbols` sees for a
            # file the frozen build does not compile; and this tree renames the reference's
            # package identity in that same position (PORTING.md 0.1-19's name half).  The
            # recorded prefix pair, the macro definition and the invocation are all required
            # (`substituted_exports`), so no other symbol is accepted by this path.
            invented -= substituted_exports(c_path, c_source, invented,
                                            exported_substitutions)
        if invented:
            known = whole_reference("function")
            # gnulib's rename chain is the other half of the same reading: `#define malloc
            # gmalloc` (gmalloc.c 61-71) makes the *preprocessed* name of the definition this
            # file writes as `malloc` the symbol `gmalloc`, and the `#undef`+redefinition at
            # C 1657-1691 puts the plain `malloc` back as a second definition of the same text.
            # Neither name appears in the raw text as a definition, so a rename target counts as
            # a real symbol when the word it replaces is itself a function the reference defines
            # (that is what keeps this from accepting every macro in the tree).
            renames = re.findall(r"#\s*define\s+(\w+)\s+(\w+)\s*$", c_source, re.M)
            # ... and the same rename spelled by the frozen build's *generated* headers, for the
            # sources whose own text has it nowhere (`lib/pthread_sigmask.c`).
            renames += reference_rename_pairs()
            for word, target in renames:
                if word in known:
                    known.add(target)
            invented -= known
        # The object the frozen build produced is the authority wherever one exists (status
        # 3.67): it is what the linker sees, and it names the symbol even when no source text
        # in the reference tree does (the gnulib wrapper/rename shapes above).
        if invented:
            invented -= reference_object_symbols(c_path)
        for symbol in sorted(invented):
            name = symbols[symbol]
            where = (f"fn {name} carries #[unsafe(no_mangle)] and exports `{symbol}`, but the "
                     f"reference does not define a non-static function of either name"
                     if symbol != name else
                     f"fn {name} carries #[unsafe(no_mangle)] but the reference "
                     f"does not define a non-static function of that name")
            problems.append(f"{where} (invented exported symbol)")

    if (strict_lines and not is_header_like and not empty_unbuilt
            and c["lines"] and r["lines"]):
        # The baseline is the C text this configuration compiles, not the file's total: a
        # disabled arm is not text the port is supposed to carry (see live_c_lines).
        tolerance, basis = line_drift_rule(rs_path)
        base = c_live_lines(c_path, c["lines"]) if basis == "live" else c["lines"]
        drift = abs(r["lines"] - base) / max(base, 1)
        if drift > tolerance:
            shown = f"C {base} live (of {c['lines']})" if basis == "live" else f"C {base}"
            problems.append(f"line count drifted {drift:.1%}: {shown} vs Rust {r['lines']}")
    return problems


# Only these directories are ported; everything else in the reference tree is
# copied verbatim, so its files must never be paired with a ported mirror.
PORTED_DIRS = ("src", "lib", "lib-src", "lwlib", "oldXMenu", "exec", "nt", "msdos")


def pairs(reference: Path, root: Path):
    """Pair every C source with its port.

    PORTING.md 0.1 fixes the layout: a `.c` is `femacs/<same path>.rs` and a `.h` is
    `femacs/<dir>/include/NAME.rs`.  The earlier fallback list let a *header* mirror
    stand in for the `.c` of the same stem (character.c was checked against the
    character.h mirror), so the kind of the reference file decides now.
    """
    candidates = [p for top in PORTED_DIRS for p in reference.joinpath(top).rglob("*")
                  if p.suffix in (".c", ".h")]
    for c in sorted(candidates):
        rel = c.relative_to(reference)
        name = Path(rel.name).with_suffix(".rs")
        if c.suffix == ".h":
            cand = [root / rel.parent / "include" / name]
        else:
            cand = [root / rel.parent / name,
                    # the port keeps the reference's directory names, but a few
                    # directories are flattened (nt/inc/*.c, exec/*.c)
                    root / "src" / name]
        for x in cand:
            if x.is_file():
                yield c, x
                break


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("paths", nargs="*")
    ap.add_argument("--check", action="store_true")
    ap.add_argument("--selftest", action="store_true",
                    help="run the scanner's own cases (strip_comments)")
    ap.add_argument("--all", action="store_true")
    ap.add_argument("--reference", default="emacs")
    ap.add_argument("--root", default="femacs")
    ap.add_argument("--json", action="store_true")
    ap.add_argument("--loose-lines", action="store_true")
    ap.add_argument("--checklists", default="docs/ports",
                    help="directory holding the per-file checklists")
    ap.add_argument("--excluded", default="docs/ports/excluded-macros.txt",
                    help="C macros with no Rust counterpart, with reasons")
    ap.add_argument("--exported-substitutions",
                    default="docs/ports/exported-symbol-substitutions.tsv",
                    help="exported symbols whose reference name a function-like macro composes "
                         "and whose port name is the project's rename of the reference's own "
                         "package identity")
    ap.add_argument("--excluded-objects", default="docs/ports/excluded-objects.txt",
                    help="C header objects a mirror deliberately does not carry")
    ap.add_argument("--macro-notes", default="docs/ports/macro-body-notes.tsv",
                    help="C macros whose Rust body legitimately omits a named token")
    ap.add_argument("--token-aliases", default="docs/ports/token-aliases.tsv",
                    help="token families that mean the same thing in both languages")
    ap.add_argument("--cond-macros",
                    default="docs/baseline/config/darwin-arm64.macros.tsv",
                    help="the frozen configuration's macro table (tools/gen-cond-macros.py): "
                         "`#if`/`#ifdef` conditions are then evaluated against it, so a mirror "
                         "is compared with the text this target compiles (PORTING.md P-08/P-66). "
                         "ON by default; pass --cond-macros '' for the old blind behaviour")
    ap.add_argument("--cond-macro-paths",
                    default="docs/baseline/config/cond-eval-verified.txt",
                    help="files allowed to consult that table: the ones "
                         "tools/check-cond-eval.py found zero disagreements for.  Elsewhere "
                         "the table is ignored and every condition but a literal `#if 0` "
                         "leaves both branches live — a gate that answers wrongly is worse "
                         "than one that answers `unknown` (PORTING.md P-66)")
    ap.add_argument("--va-arg-types", default="docs/ports/va-arg-types.tsv",
                    help="which object each va_arg/next_arg reads")
    args = ap.parse_args()

    excluded = read_exclusions(Path(args.excluded)) if Path(args.excluded).is_file() else {}
    notes_path = Path(args.macro_notes)
    macro_notes = read_macro_notes(notes_path) if notes_path.is_file() else {}
    object_rows_path = Path(args.excluded_objects)
    if not object_rows_path.is_file():
        # The other tables are given as paths relative to the repository root, and this one is
        # read by `femacs-build gate-fast` through that same relative form; the tool's own directory is
        # the fallback so a run from another working directory still finds its table.
        object_rows_path = HERE.parent / object_rows_path
    object_rows = read_excluded_objects(object_rows_path)
    exported_rows = read_exported_substitutions(Path(args.exported_substitutions))
    load_token_aliases(Path(args.token_aliases))
    load_function_aliases(HERE.parent / "docs/ports/function-aliases.tsv")
    cond_macros = Path(args.cond_macros)
    cond_paths = Path(args.cond_macro_paths)
    if cond_paths.is_file():
        verified = [line.strip() for line in cond_paths.read_text(encoding="utf-8").split("\n")
                    if line.strip() and not line.startswith("#")]
        ci.set_condition_paths(verified, reference=args.reference)
    else:
        # Fail instead of widening: `None` means "every file may consult the table", which
        # is the state the verified list exists to prevent (review A's F3).  A typo in the
        # path, or running from another directory, must be loud.  (`fail` used to be an
        # undefined name here, so this path raised NameError instead of the message -
        # reviewer A's round-9 note.)
        print(f"{cond_paths} is missing: the `#if` evaluator may only run for files that "
              "tools/check-cond-eval.py has verified; regenerate it with "
              f"`python3 tools/check-cond-eval.py --write-verified {cond_paths} <headers>`",
              file=sys.stderr)
        return 2
    if cond_macros.is_file():
        table = ci.read_condition_macros(cond_macros)
        ci.set_condition_macros(table)
        where = ("every file" if verified is None else
                 f"the {len(verified)} files in {cond_paths} (tools/check-cond-eval.py "
                 "verifies them; elsewhere the table is not consulted, since it cannot "
                 "decide a gnulib template's `@PLACEHOLDER@` conditions — P-66)")
        print(f"conditions: {len(table)} macros from {cond_macros} "
              f"({sum(1 for v in table.values() if v != 'undef')} defined), applied to {where}",
              file=sys.stderr)
    else:
        print(f"conditions: {cond_macros} is missing — `#if`s other than a literal `#if 0` "
              "leave both branches live (tools/gen-cond-macros.py regenerates it)",
              file=sys.stderr)
    if args.selftest:
        return selftest()
    load_va_arg_types(Path(args.va_arg_types))
    for warning in TOKEN_ALIAS_WARNINGS:
        print(f"token-aliases: {warning}", file=sys.stderr)
    if args.all:
        reference, root = Path(args.reference), Path(args.root)
        done = in_progress = failing = 0
        for c, rs in pairs(reference, root):
            # The checklist has to be the file's *own* (`own_ledger`): a unit's ledger standing
            # in for a header is what let a half-written header read `done` (status 3.218).
            checklist = own_ledger(c, reference, Path(args.checklists))
            problems = compare(c, rs, strict_lines=not args.loose_lines, excluded=excluded,
                               macro_notes=macro_notes, excluded_objects=object_rows,
                               exported_substitutions=exported_rows,
                               ledger=checklist)
            if not problems:
                done += 1
                continue
            # A file that is still being ported keeps its generated checklist with
            # unchecked boxes; the gate fails when the checklist says the file is
            # finished, and when there is no checklist of its own at all.
            if checklist is not None and UNCHECKED_BOX.search(checklist.read_text(encoding="utf-8")):
                in_progress += 1
                print(f"WIP  {c.relative_to(reference)} -> {rs} "
                      f"({len(problems)} differences, {checklist} has unchecked boxes)")
                continue
            failing += 1
            print(f"FAIL {c.relative_to(reference)} -> {rs}"
                  + ("" if checklist is not None else "  (no checklist of its own)"))
            for problem in problems[:20]:
                print(f"  - {problem}")
        print(f"\nchecked {done + in_progress + failing} ported files: "
              f"{done} done, {in_progress} in progress, {failing} failing")
        return 1 if failing else 0

    if args.check:
        if len(args.paths) != 2:
            print("error: --check takes a C file and a Rust file", file=sys.stderr)
            return 2
        c, rs = Path(args.paths[0]), Path(args.paths[1])
        ex = read_exclusions(Path(args.excluded)) if Path(args.excluded).is_file() else {}
        problems = compare(c, rs, strict_lines=not args.loose_lines, excluded=ex,
                           macro_notes=macro_notes, excluded_objects=object_rows,
                           exported_substitutions=exported_rows,
                           ledger=ledger_for(c, Path(args.reference), Path(args.checklists)))
        for p in problems:
            print(f"- {p}")
        print(f"{'FAIL' if problems else 'OK'} {c} -> {rs}")
        return 1 if problems else 0

    if len(args.paths) != 1:
        print("error: pass one C file, or use --all", file=sys.stderr)
        return 2
    inv = ci.inventory(Path(args.paths[0]))
    if not_built_on_target(args.paths[0]):
        stem = Path(args.paths[0]).stem
        rs = next((Path(args.root) / d / f"{stem}.rs" for d in UNIT_DIRS
                   if (Path(args.root) / d / f"{stem}.rs").is_file()),
                  Path(args.root) / "src" / f"{stem}.rs")
        if not rs.is_file() or not re.search(r"\bfn\s+\w+",
                                            rs.read_text(encoding="utf-8", errors="replace")):
            clear_unbuilt_inventory(inv)
    if args.json:
        print(json.dumps(inv, indent=2, ensure_ascii=False))
        return 0
    print(f"# {inv['path']} ({inv['lines']} lines)\n")
    if inv.get("not_built_on_target"):
        print(f"> **This file is not compiled by the frozen configuration** "
              f"(docs/baseline/frozen-build-sources.txt, docs/status.md 3.31): {inv['not_built_on_target']} "
              f"declaration(s) are deferred to the platform target, and the port is an empty unit "
              f"plus the note that names the gate.  Nothing in this file is required here.\n")
    print(BAR)
    print(f"## Subrs (DEFUN) — {len(inv['defuns'])}")
    for d in inv["defuns"]:
        print(f"- [ ] {d['lisp_name']}  ({d['c_name']}, {d['min']}/{d['max']}, "
              f"doc {d['doc_digest']}, line {d['line']})")
    print()
    print(f"## Functions defined — {len(inv['functions'])}")
    for f in inv["functions"]:
        print(f"- [ ] {f['name']}  (line {f['line']}"
              f"{', static' if f['static'] else ''})")
    print()
    print(f"## Macros defined — {len(inv['macros'])}")
    for name, m in sorted(inv["macros"].items()):
        print(f"- [ ] {name}  (line {m['line']}, body {m['digest']})")
    print()
    print(f"## Types and their fields — {len({f['container'] for f in inv['struct_fields']})}")
    for container in sorted({f["container"] for f in inv["struct_fields"]}):
        fields = [f for f in inv["struct_fields"] if f["container"] == container]
        summary = ", ".join(f"{f['c_type']}{'*' * f['pointer_depth']} {f['name']}"
                            f"{' : ' + f['bitfield'] if f['bitfield'] else ''}"
                            for f in fields)
        print(f"- [ ] {container}: {summary}")
    print()
    print(f"## File-scope objects — {len(inv['globals'])}")
    for g in inv["globals"]:
        print(f"- [ ] {g['c_type']} {g['name']}  (line {g['line']}"
              f"{', static' if g['static'] else ''})")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
