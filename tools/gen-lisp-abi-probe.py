#!/usr/bin/env python3
"""Type-check lisp.rs's `extern "C"` declarations against the reference lisp.h.

`extract-abi.py` compares *names*, so a mirror declaration can carry the wrong type
forever (round 6's reviewer B found six: `make_string`/`make_unibyte_string`/`intern_1`/
`intern_c_string_1`/`fast_c_string_match_internal`/`egetenv_internal` all said `usize`
where lisp.h says `ptrdiff_t`).  This tool reads those declarations back out of lisp.rs,
reverses the type mapping, and prints

    static RET (*p_NAME) (ARGS) = NAME;

for every declaration it can map, so `clang -Werror=incompatible-pointer-types` against
`emacs/src/lisp.h` turns any wrong width / const-ness / return type into an error.
Declarations whose types it cannot map are counted and reported.  What is still outside the
check is named in the report itself: `/// C:`-annotated declarations are checked for arity
and width but not for the spelling of a nameable pointee, and object declarations
(`pub static …`) are only inventoried (PORTING.md P-63/P-64).

    python3 tools/gen-lisp-abi-probe.py [--mirror src/include/lisp.rs]
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path

REFERENCE_LISP_H = Path("emacs/src/lisp.h")

# Rust -> C, longest spellings first.
RULES = [
    ("*const c_char", "const char *"),
    ("*mut c_char", "char *"),
    ("*const c_void", "const void *"),
    ("*mut c_void", "void *"),
    ("*const Lisp_Object", "const Lisp_Object *"),
    ("*mut Lisp_Object", "Lisp_Object *"),
    ("*mut Lisp_Vector", "struct Lisp_Vector *"),
    ("*mut Lisp_Symbol", "struct Lisp_Symbol *"),
    ("*const Lisp_Symbol", "const struct Lisp_Symbol *"),
    ("Lisp_Object", "Lisp_Object"),
    ("EMACS_INT", "EMACS_INT"),
    ("ptrdiff_t", "ptrdiff_t"),
    ("specpdl_ref", "specpdl_ref"),
    ("isize", "ptrdiff_t"),
    ("usize", "size_t"),
    ("c_double", "double"),
    ("f64", "double"),
    ("i64", "intmax_t"),
    ("u64", "uintmax_t"),
    ("core::ffi::VaList<'_>", "va_list"),
    ("...", "..."),
    ("c_int", "int"),
    ("c_uint", "unsigned int"),
    ("c_long", "long"),
    ("c_ulong", "unsigned long"),
    ("c_char", "char"),
    ("bool", "bool"),
    ("pvec_type", "enum pvec_type"),
    ("specpdl_ref", "specpdl_ref"),
]


# Declarations the harness must not type-check, each with the reason it is out of
# reach.  They are printed with their reasons, so an addition here is visible.
SKIP = {
    # lisp.h 185 declares it inside `#ifdef ENABLE_CHECKING`, and the frozen configuration
    # leaves that undefined (healthy build/emacs-ref/src/config.h); its definition is
    # conditional too (alloc.c 7345-7355), so the frozen reference has no `die` symbol at
    # all.  The mirror's declaration is reachable only through the `#[cfg
    # (enable_checking)]` arms of `eassert!`/`eassume!`.
    "die": "lisp.h 185's `#ifdef ENABLE_CHECKING` is undefined in the frozen configuration",
    # P-05: C's `alloca` has no Rust counterpart, so AVAIL_ALLOCA calls a port-side
    # allocator (alloc.rs).  lisp.h has no such declaration to check against.
    "sa_stack_alloc": "port-side alloca replacement (P-05), not a C name in lisp.h",
    # P-05 again: the SAFE_ALLOCA chain's height.  C spells it `sa_count`, a local in the
    # `SAFE_ALLOCA`/`SAFE_FREE` macros, so lisp.h has no declaration to compare against either.
    "sa_stack_mark": "port-side SAFE_ALLOCA name (P-05), not a C name in lisp.h",
    # The third of the family: C's `SAFE_FREE` sets the chain's height back, again from a macro.
    "sa_stack_release_to": "port-side SAFE_ALLOCA name (P-05), not a C name in lisp.h",
}

TAG_RE = re.compile(r"\b(struct|union|enum)\s+(\w+)")
TYPEDEF_RE = re.compile(r"\btypedef\b[^;]*?(\w+)\s*;", re.S)
# Rust spellings with no C counterpart; seeing one means the mapping is incomplete.
RUST_ONLY = re.compile(r"\b(usize|isize|Option|c_[a-z_]+|f64|i64|u64|never)\b")


def strip_comments(text: str) -> str:
    """TEXT without comments or string literals.

    English prose mentions "a struct and a union", and the reference's own dead `#if`
    branches can define a tag the frozen configuration never uses.
    """
    text = re.sub(r"/\*.*?\*/", " ", text, flags=re.S)
    text = re.sub(r'"(?:\\.|[^"\\])*"', '""', text)
    return re.sub(r"//[^\n]*", " ", text)


# Widths on the frozen darwin-arm64 target, for the `/// C:` cross-check below.  A pointer
# is always 8 bytes; an unlisted name means "unknown, do not compare".
WIDTH = {
    "void": 0, "bool": 1, "char": 1, "signed char": 1, "unsigned char": 1,
    "short": 2, "unsigned short": 2, "int": 4, "unsigned int": 4, "float": 4,
    "long": 8, "unsigned long": 8, "long long": 8, "unsigned long long": 8,
    "ptrdiff_t": 8, "size_t": 8, "intmax_t": 8, "uintmax_t": 8, "EMACS_INT": 8,
    "EMACS_UINT": 8, "Lisp_Object": 8, "double": 8, "specpdl_ref": 8, "time_t": 8,
}


def c_width(c_type: str) -> int | None:
    """C_TYPE's size, or None when the table does not know it."""
    if "*" in c_type:
        return 8
    return WIDTH.get(" ".join(c_type.split()))


def annotation_disagreement(name: str, ann_ret: str, ann_args: list, rust_ret: str,
                            rust_args: list, tags: dict, typedefs: set) -> list:
    """Reasons the `/// C:` prototype and the Rust declaration do not describe one function.

    The annotation is what the probe compiles, so without this the Rust side of an annotated
    declaration is unchecked — review B's F1 turned `charpos: ptrdiff_t` into `c_int`, changed
    the return type and added a parameter, and the probe still printed 68 checked.  Compared
    here: the arity, and the width of every parameter and of the return type, from C's own
    spelling of each side.  A pointer whose pointee is a tag the mirror cannot name (P-55)
    stays allowed: `*mut c_void` against `struct buffer *` is the same 8 bytes.
    """
    problems = []
    if len(ann_args) != len(rust_args):
        problems.append(f"{len(ann_args)} parameters in the `/// C:` prototype, "
                        f"{len(rust_args)} in the Rust declaration")
    for i, (c_ann, c_rust) in enumerate(zip(ann_args, rust_args)):
        w_ann, w_rust = c_width(c_ann), c_width(c_rust)
        if w_ann is not None and w_rust is not None and w_ann != w_rust:
            problems.append(f"parameter {i + 1}: `/// C:` says {c_ann} ({w_ann} bytes), "
                            f"the Rust declaration maps to {c_rust} ({w_rust})")
    w_ann, w_rust = c_width(ann_ret), c_width(rust_ret)
    if w_ann is not None and w_rust is not None and w_ann != w_rust:
        problems.append(f"return type: `/// C:` says {ann_ret} ({w_ann} bytes), "
                        f"the Rust declaration maps to {rust_ret} ({w_rust})")
    return problems


def reference_c_tables() -> tuple:
    """`(tags, typedefs)` read out of lisp.h.

    lisp.h never writes a struct/union tag without its keyword, but the port's mirror
    names the Rust type after the tag (`union Aligned_Lisp_Subr` -> `Aligned_Lisp_Subr`),
    so the reverse mapping has to know which keyword C used.  A name that is *also* a
    typedef is spelled as the typedef: lisp.h 589 defines `struct Lisp_Object` only in
    the `CHECK_LISP_OBJECT_TYPE` branch, which the frozen configuration does not take
    (lisp.h 595 defines `Lisp_Object` as `Lisp_Word`), so `struct Lisp_Object` is not the
    type the reference compiles.
    """
    tags: dict = {}
    text = strip_comments(REFERENCE_LISP_H.read_text(encoding="utf-8", errors="replace"))
    for kind, name in TAG_RE.findall(text):
        if tags.setdefault(name, kind) != kind:
            print(f"warning: tag {name} is both {tags[name]} and {kind}", file=sys.stderr)
    return tags, set(TYPEDEF_RE.findall(text))


def to_c(rust_type: str, tags: dict, typedefs: set) -> str | None:
    t = " ".join(rust_type.split()).strip()
    if t in ("()", "!"):
        return "void"
    # A C function pointer: `void (*)(void *)`.  C's prototypes write the parameters for
    # function-pointer parameters (they have no names there), e.g. lisp.h 4442's
    # `void flush_stack_call_func1 (void (*func) (void *arg), void *arg)`.
    fp = re.fullmatch(r"Option<\s*unsafe extern \"C\" fn\s*\((.*)\)\s*>", t, re.S)
    if fp:
        params = []
        for arg in split_top_level(fp.group(1)):
            ty = arg.split(":", 1)[1] if ":" in arg else arg
            mapped = to_c(ty, tags, typedefs)
            if mapped is None:
                return None
            params.append(mapped)
        return f"void (*) ({', '.join(params) or 'void'})"
    # An array object type, `int[4]` (`[c_int; 4]` in the mirror).
    arr = re.fullmatch(r"\[(.+);\s*(\d+)\]", t, re.S)
    if arr:
        inner = to_c(arr.group(1), tags, typedefs)
        return None if inner is None else f"{inner}[{arr.group(2)}]"
    # A Rust type named after a C tag has to be spelled with the tag's keyword.
    m = re.fullmatch(r"\*(mut|const)\s+(\w+)", t)
    if m and m.group(2) in tags and m.group(2) not in typedefs:
        qual = "" if m.group(1) == "mut" else "const "
        return f"{qual}{tags[m.group(2)]} {m.group(2)} *"
    if t in tags and t not in typedefs:
        return f"{tags[t]} {t}"
    for pat, rep in RULES:
        t = t.replace(pat, rep)
    # A pointer RULES left in Rust's spelling: `*mut ptrdiff_t` -> `ptrdiff_t *`.  Only the
    # pointers to the two primitive C names and to the tags had rules, so `validate_subarray`'s
    # `*mut ptrdiff_t` went into the harness verbatim and clang rejected the whole file
    # (status 3.102).
    ptr = re.fullmatch(r"\*(mut|const)\s+(.+)", t, re.S)
    if ptr:
        inner = to_c(ptr.group(2), tags, typedefs)
        if inner is None:
            return None
        return f"{'const ' if ptr.group(1) == 'const' else ''}{inner} *"
    # Leftovers.  A Rust-only type name, or a C tag spelled without its keyword, would
    # silently compile as *something else* in C (`Lisp_Vector *` is not
    # `struct Lisp_Vector *`), so the declaration is reported unmapped rather than
    # checked.  Names that the reverse mapping did spell (`struct Lisp_Vector *`,
    # `Lisp_Object *`) are fine and are checked.
    if RUST_ONLY.search(t):
        return None
    for name in set(re.findall(r"[A-Za-z_]\w*", t)):
        if (name in tags and name not in typedefs
                and not re.search(rf"\b{tags[name]}\s+{name}\b", t)):
            return None
    return t.strip()




def split_top_level(args: str) -> list:
    """Split a parameter list on commas that are not inside parentheses."""
    out, depth, cur = [], 0, ""
    for ch in args:
        if ch == "(":
            depth += 1
        elif ch == ")":
            depth -= 1
        if ch == "," and depth == 0:
            out.append(cur)
            cur = ""
            continue
        cur += ch
    if cur.strip():
        out.append(cur)
    return out


OBJECT_RE = re.compile(r"pub (?:safe )?static (?:mut )?(\w+)\s*:\s*([^;]+);")


def frozen_macros(path: str) -> dict:
    """The frozen configuration's macro table, keyed by the Rust feature's own spelling.

    `feature = "have_modules"` asks about `HAVE_MODULES`, and the C harness compiles against
    the *same* frozen `config.h` (`build/emacs-ref/src`), so a gate the mirror holds closed is
    dead text in C too - and dead text has no prototype for this probe to compare against
    (status 4.682: `mark_fringe_data` and `module_finalize_function`, both written under
    `#[cfg (all (feature = "have_window_system", feature = "have_android"))]`, made clang
    reject the whole harness with `use of undeclared identifier`).  The table is the one
    `femacs-build gen-config` reads; `undefined` and `absent` both mean "not defined".
    """
    data = json.loads(Path(path).read_text(encoding="utf-8"))
    return {name.upper(): value not in ("undefined", "absent")
            for name, value in data["macros"].items()}


def cfg_holds(expr: str, macros: dict) -> bool | None:
    """Evaluate a `#[cfg (…)]` expression against MACROS; `None` when it is not a macro gate."""
    expr = expr.strip()
    m = re.match(r"^(all|any)\s*\((.*)\)$", expr, re.S)
    if m:
        vals = [cfg_holds(a, macros) for a in split_top_level(m.group(2))]
        if any(v is None for v in vals):
            return None
        return all(vals) if m.group(1) == "all" else any(vals)
    m = re.match(r"^not\s*\((.*)\)$", expr, re.S)
    if m:
        v = cfg_holds(m.group(1), macros)
        return None if v is None else not v
    m = re.match(r'^feature\s*=\s*"(\w+)"$', expr)
    if m:
        return macros.get(m.group(1).upper())
    return None


def cfg_attrs(line: str) -> list:
    """The `#[cfg (…)]` expressions in one attribute line."""
    return [m.group(1) for m in re.finditer(r"#\[\s*cfg\s*\((.*)\)\s*\]", line)]


def block_is_live(gates: list, macros: dict) -> bool:
    """True when no gate above a block is closed in MACROS (undecided counts as closed)."""
    return all(cfg_holds(expr, macros) is True for line in gates for expr in cfg_attrs(line))


def block_gate_reason(gates: list, macros: dict) -> str:
    """Why a block is dead text here, or the empty string when it is live."""
    out = []
    for line in gates:
        for expr in cfg_attrs(line):
            v = cfg_holds(expr, macros)
            if v is not True:
                out.append(f"#[cfg ({expr})] is " + ("false" if v is False else "undecided")
                           + " in the frozen configuration")
    return "; ".join(out)


def extern_blocks(text: str) -> list:
    """Every `unsafe extern "C" { … }` block in TEXT, with the `#[cfg]`s that gate it.

    Returns `(gates, body)` pairs, GATES being the attribute lines written above the block.
    """
    out = []
    for m in re.finditer(r"unsafe extern \"C(?:-unwind)?\"\s*\{", text):
        depth, i = 0, m.end() - 1
        while i < len(text):
            if text[i] == "{":
                depth += 1
            elif text[i] == "}":
                depth -= 1
                if depth == 0:
                    break
            i += 1
        gates = []
        for line in reversed(text[:m.start()].split("\n")):
            line = line.strip()
            if line.startswith("#[cfg"):
                gates.append(line)
            elif line.startswith("#[") or line.startswith("//") or not line:
                continue
            else:
                break
        out.append((list(reversed(gates)), text[m.end():i]))
    return out


def logical_lines(block: str) -> list:
    """BLOCK's `(annotation, declaration)` pairs, continuations joined.

    A declaration whose C type the mirror cannot spell (an incomplete pointee such as
    `struct buffer *`) records the reference prototype in a `/// C: <prototype>` line
    right above it; the annotation is checked against lisp.h instead of the Rust
    spelling (PORTING.md 0.1-2, P-55).
    """
    out, cur, annotation = [], "", None
    for line in block.split("\n"):
        if line.strip().startswith("/// C:"):
            annotation = line.strip()[len("/// C:"):].strip()
            cur = ""
            continue
        if "//" in line:
            line = line[:line.index("//")]
        cur = (cur + " " + line.strip()) if cur else line.strip()
        if cur.endswith(";"):
            out.append((annotation, " ".join(cur.split())))
            cur, annotation = "", None
    return out


def main() -> int:
    global REFERENCE_LISP_H
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--reference-header", type=Path, default=REFERENCE_LISP_H)
    ap.add_argument("--mirror", default="src/include/lisp.rs")
    ap.add_argument("--config", default="docs/baseline/config/darwin-arm64.json",
                    help="the frozen configuration the C harness compiles against; a "
                         "declaration gated off here has no C prototype to compare with")
    ap.add_argument("--baseline", default="docs/ports/lisp-decl-abi-baseline.txt",
                    help="declarations whose type is known to differ from lisp.h's; "
                         "listed with a reason, so a *new* deviation still fails")
    args = ap.parse_args()
    REFERENCE_LISP_H = args.reference_header
    text = Path(args.mirror).read_text(encoding="utf-8")
    macros = frozen_macros(args.config)

    baselined = set()
    base_path = Path(args.baseline)
    if base_path.is_file():
        for line in base_path.read_text(encoding="utf-8").splitlines():
            line = line.split("#")[0].strip()
            if line:
                baselined.add(line)
    baselined_used: list[str] = []

    print("/* Generated by tools/gen-lisp-abi-probe.py from src/include/lisp.rs;")
    print("   do not edit.  Each line's type must equal the reference lisp.h's.  */")
    print("#include <config.h>")
    print("#include \"lisp.h\"")
    print()
    tags, typedefs = reference_c_tables()
    objects: list[str] = []
    for gates, block in extern_blocks(text):
        if not block_is_live(gates, macros):
            continue
        for match in OBJECT_RE.finditer(block):
            objects.append(match.group(1))
    checked: list[str] = []
    skipped: list[str] = []
    gated: dict[str, str] = {}
    unmapped: list[str] = []
    for gates, block in extern_blocks(text):
        reason = block_gate_reason(gates, macros)
        for annotation, decl in logical_lines(block):
            name_m = re.match(r"(?:#\[[^\]]*\]\s*)*pub (?:safe |unsafe )?fn (\w+)", decl)
            if reason and name_m:
                # Dead text in this configuration: skip it *by name*, so an addition to the
                # gated list is visible in the probe's own output (status 4.682).
                gated[name_m.group(1)] = reason
                continue
            attrs = re.match(r"((?:#\[[^\]]*\]\s*)+)(.*)$", decl, re.S)
            if attrs and "cfg" in attrs.group(1):
                inner = []
                for expr in cfg_attrs(attrs.group(1)):
                    v = cfg_holds(expr, macros)
                    if v is not True:
                        inner.append(f"#[cfg ({expr})] is "
                                     + ("false" if v is False else "undecided") + " here")
                decl = attrs.group(2)
                if inner:
                    name_m = re.match(r"pub (?:safe |unsafe )?fn (\w+)", decl)
                    if name_m:
                        gated[name_m.group(1)] = "; ".join(inner)
                        continue
            m = re.match(r"pub (?:safe |unsafe )?fn (\w+)\s*\((.*)\)\s*(?:->\s*([^;]+?))?;\s*$", decl)
            if not m:
                continue
            name, args, ret = m.group(1), m.group(2).strip(), (m.group(3) or "()").strip()
            if name in SKIP:
                skipped.append(name)
                continue
            if name in baselined:
                baselined_used.append(name)
                continue
            if annotation:
                am = re.match(r"(.+?)\s*(\w+)\s*\((.*)\)\s*$", annotation)
                if not am or am.group(2) != name:
                    print(f"error: {name}: unparsable `/// C:` annotation "
                          f"{annotation!r} (it must name {name})", file=sys.stderr)
                    return 1
                # C spells the empty parameter list `(void)`: it is zero parameters,
                # not one named `void` (`ptrdiff_t current_column (void)` in lisp.h 5110
                # is the declaration that showed it - the probe reported "1 parameters in
                # the `/// C:` prototype, 0 in the Rust declaration" and refused to run).
                ann_params = am.group(3).strip()
                ann_args = [] if ann_params == "void" else split_top_level(ann_params)
                rust_args = [a.split(":", 1)[1] if ":" in a else a
                             for a in split_top_level(args)] if args else []
                rust_mapped = [to_c(a, tags, typedefs) for a in rust_args]
                rust_ret = to_c(ret, tags, typedefs)
                bad = annotation_disagreement(name, am.group(1).strip(), ann_args,
                                              rust_ret or "?", rust_mapped,
                                              tags, typedefs)
                if bad:
                    for problem in bad:
                        print(f"error: {name}: {problem}", file=sys.stderr)
                    return 1
                print(f"static {am.group(1).strip()} (*p_{name}) "
                      f"({am.group(3).strip()}) = {name};   /* /// C: */")
                checked.append(name)
                continue
            ret_c = to_c(ret, tags, typedefs)
            params = []
            if args:
                for arg in split_top_level(args):
                    ty = arg.split(":", 1)[1] if ":" in arg else arg
                    mapped = to_c(ty, tags, typedefs)
                    if mapped is None:
                        params = None
                        break
                    params.append(mapped)
            if ret_c is None or params is None or not params and args:
                unmapped.append(name)
                continue
            print(f"static {ret_c} (*p_{name}) ({', '.join(params) or 'void'}) = {name};")
            checked.append(name)
    print()
    print("int main (void)")
    print("{")
    for name in checked:
        print(f"  (void) p_{name};")
    print("  return 0;")
    print("}")
    print(f"/* {len(checked)} declarations type-checked, {len(unmapped)} unmapped, "
          f"{len(baselined_used)} baselined, {len(skipped)} skipped */", file=sys.stderr)
    if unmapped:
        print("/* unmapped (no C type inferred, not checked): "
              + ", ".join(sorted(unmapped)) + " */", file=sys.stderr)
    if objects:
        # They were invisible until review B's F2: 61 of the mirror's 138 declarations are
        # objects, and `extern const int chartab_size[4]` against `pub static mut
        # chartab_size: [c_int; 4]` is not compared by anything yet (PORTING.md P-64).
        print(f"/* {len(objects)} object declarations not type-checked yet "
              "(PORTING.md P-64): " + ", ".join(sorted(objects)[:8])
              + (" ... */" if len(objects) > 8 else " */"), file=sys.stderr)
    for name in sorted(skipped):
        print(f"/* skipped {name}: {SKIP[name]} */", file=sys.stderr)
    for name in sorted(gated):
        print(f"/* skipped {name}: {gated[name]} */", file=sys.stderr)
    if len(checked) < 40:
        print(f"error: only {len(checked)} declarations mapped (floor 40)", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
