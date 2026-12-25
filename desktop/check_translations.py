"""Validate desktop catalogs and report missing translations. Python 3.9+, no dependencies."""

import json
import re
import sys
from pathlib import Path

DESKTOP = Path(__file__).resolve().parent
PLACEHOLDER = re.compile(r"%\{[a-z][a-z0-9_]*\}")

# Keep comments and literals opaque so their punctuation can't start or end
# a macro call. Match single characters in quotes, not Rust lifetimes.
TOKEN = re.compile(
    r"(?P<comment>//[^\n]*|/\*.*?\*/)"
    r'|[bc]?r(?P<hashes>#*)".*?"(?P=hashes)'
    r'|"(?:[^"\\]|\\.)*"'
    r"|'(?:[^'\\]|\\.)'|\w+|::|\S",
    re.DOTALL,
)


def unique_keys(pairs):
    result = {}
    for key, value in pairs:
        if key in result:
            raise ValueError(f"duplicate key: {key!r}")
        result[key] = value
    return result


def read_catalog(path):
    try:
        data = json.loads(path.read_text(encoding="utf-8"), object_pairs_hook=unique_keys)
        if not isinstance(data, dict) or "language.name" not in data:
            raise ValueError("expected a JSON object with language.name")
        for key, value in data.items():
            if not re.fullmatch(r"[a-z][a-z0-9_]*(\.[a-z][a-z0-9_]*)+", key):
                raise ValueError(f"invalid key: {key!r}")
            if not isinstance(value, str) or not value.strip():
                raise ValueError(f"{key}: expected a nonempty string")
            if re.search(r"[{}]", PLACEHOLDER.sub("", value)):
                raise ValueError(f"{key}: use %{{name}} for placeholders")
        return data
    except (OSError, ValueError) as error:
        raise ValueError(f"{path.name}: {error}") from error


def argument_names(tokens, start):
    # Rust checks the argument syntax. Only count top-level `, name =`
    # prefixes, ignoring anything inside calls, blocks and arrays.
    depth = 0
    for i in range(start, len(tokens)):
        token = tokens[i]
        if token in "([{":
            depth += 1
        elif token in ")]}":
            if depth == 0:
                return
            depth -= 1
        elif depth == 0 and token == "," and i + 2 < len(tokens) and tokens[i + 2] == "=":
            yield tokens[i + 1]
    raise ValueError("unterminated t! invocation")


def check_calls(path, english):
    source = path.read_text(encoding="utf-8")
    matches = [m for m in TOKEN.finditer(source) if not m["comment"]]
    tokens = [m[0] for m in matches]
    for i in range(len(tokens) - 3):
        if tokens[i] != "t" or tokens[i + 1] != "!" or tokens[i + 2] not in "([{":
            continue
        line = source.count("\n", 0, matches[i].start()) + 1
        location = f"{path}:{line}"
        # The backend also uses rust_i18n::t!(key) and its locale selector.
        backend = i >= 2 and tokens[i - 2 : i] == ["rust_i18n", "::"]
        literal = tokens[i + 3]
        if not literal.startswith('"'):
            if backend:
                continue
            raise ValueError(f"{location}: expected a double-quoted t! key")
        key = literal[1:-1]
        if key not in english:
            raise ValueError(f"{location}: missing English key: {key!r}")
        if not backend:
            expected = sorted({p[2:-1] for p in PLACEHOLDER.findall(english[key])})
            actual = sorted(argument_names(tokens, i + 4))
            if actual != expected:
                raise ValueError(f"{location}: {key}: expected arguments {expected}, got {actual}")


def check(desktop=DESKTOP):
    locales = desktop / "locales"
    english = read_catalog(locales / "en.json")
    # The shared t! macro requires literal keys. Check both platforms, even
    # when the current build excludes the other platform's source files.
    for src in (desktop / "src", desktop.parent / "gui/src"):
        for path in sorted(src.rglob("*.rs")):
            check_calls(path, english)

    for path in sorted(locales.iterdir()):
        if not re.fullmatch(r"[a-z]{2,3}(-[A-Z][a-z]{3})?(-[A-Z]{2}|-[0-9]{3})?\.json", path.name):
            raise ValueError(f"{path.name}: expected a locale filename like fr.json or zh-TW.json")
        catalog = read_catalog(path)
        for key, value in catalog.items():
            if key not in english:
                raise ValueError(f"{path.name}: unknown key: {key}")
            expected = sorted(PLACEHOLDER.findall(english[key]))
            if sorted(PLACEHOLDER.findall(value)) != expected:
                raise ValueError(f"{path.name}: {key}: expected placeholders {expected}")
        print(f"{path.stem}: {len(catalog)}/{len(english)} ({len(catalog)/len(english):.1%})")
        for key in sorted(english.keys() - catalog.keys()):
            print(f"  Missing (uses fallback): {key}")


if __name__ == "__main__":
    try:
        check()
    except ValueError as error:
        sys.exit(str(error))
