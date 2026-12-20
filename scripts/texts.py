"""Collect all texts of the application for a translation.

This writes `apps/imperator/lang/imperator.pot`. With `--check` it writes
nothing, and it fails if the template is old. With a `.po` file it adds the new
texts to that file, and it keeps each translation that is there.

    python3 scripts/texts.py
    python3 scripts/texts.py --check
    python3 scripts/texts.py apps/imperator/lang/de.po
"""

import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
APP = ROOT / "apps/imperator"
TEMPLATE = APP / "lang/imperator.pot"
HEADER = """msgid ""
msgstr ""
"Project-Id-Version: imperator\\n"
"MIME-Version: 1.0\\n"
"Content-Type: text/plain; charset=UTF-8\\n"
"Content-Transfer-Encoding: 8bit\\n"
"Plural-Forms: nplurals=2; plural=(n != 1);\\n"
"Language: en\\n"
"X-Language-Name: English\\n"
"""
QUOTED = r'"((?:[^"\\]|\\.)*)"'
# The messages of these parts come to the window as they are.
ERRORS = ("export", "library", "lichess", "link", "models", "opponents", "vision")


def plain(text: str) -> str:
    """Change the text of a program into the real text."""
    text = re.sub(r"\\\n\s*", "", text)
    text = re.sub(r"\\u\{([0-9a-fA-F]+)\}", lambda m: chr(int(m[1], 16)), text)
    ends = {"n": "\n", "t": "\t", '"': '"', "\\": "\\", "'": "'"}
    return re.sub(r"\\(.)", lambda m: ends.get(m[1], m[0]), text)


def code(path: Path) -> str:
    """Give the code of a file with no tests and no comment lines."""
    text = path.read_text(encoding="utf-8").split("#[cfg(test)]\nmod tests")[0]
    return re.sub(r"^\s*//.*$", "", text, flags=re.M)


def first_value(text: str, start: int) -> str:
    """Give the first value of a call. `start` is after its bracket."""
    depth, place = 0, start
    while place < len(text):
        letter = text[place]
        if letter == '"':
            place = re.compile(QUOTED, re.S).match(text, place).end()
            continue
        if letter == "'" and (one := re.compile(r"'(?:[^'\\]|\\.)'").match(text, place)):
            place = one.end()
            continue
        if letter in "([{":
            depth += 1
        elif letter in ")]}":
            if depth == 0:
                break
            depth -= 1
        elif letter == "," and depth == 0:
            break
        place += 1
    return text[start:place]


def rust(text: str):
    """Give each text of `t`, `tf`, and `mark`."""
    for call in re.finditer(r"(?<![\w.])(?:t|tf|mark)\(", text):
        for one in re.finditer(QUOTED, first_value(text, call.end()), re.S):
            yield call.start(), plain(one[1])


def collect() -> dict:
    """Give all texts. The key has the one form and the form for many."""
    found: dict = {}

    def add(path: Path, text: str, many: str = ""):
        if re.search(r"[A-Za-z]{2}", text):
            found.setdefault((text, many), set()).add(path.relative_to(ROOT).as_posix())

    for path in sorted((APP / "ui").glob("*.slint")):
        text = re.sub(r"^\s*//.*$", "", path.read_text(encoding="utf-8"), flags=re.M)
        for one in re.finditer(rf"@tr\(\s*{QUOTED}(?:\s*\|\s*{QUOTED})?", text):
            add(path, plain(one[1]), plain(one[2] or ""))
    for path in sorted((APP / "src").glob("*.rs")):
        text = code(path)
        for _, one in rust(text):
            add(path, one)
        if path.name == "commands.rs":
            for one in re.finditer(rf'^\s+{QUOTED}, {QUOTED}, "', text, re.M):
                add(path, plain(one[2]))
    coach = ROOT / "crates/coach/src"
    path = coach / "explain.rs"
    part = code(path).split("pub fn pattern", 1)[1].split("\n    }\n", 1)[0]
    for one in re.finditer(QUOTED, part, re.S):
        add(path, plain(one[1]))
    path = coach / "endgame.rs"
    for call in re.finditer(r"\bnew\(\n", code(path)):
        values = re.findall(QUOTED, code(path)[call.end() :].split("\n    ),", 1)[0], re.S)
        if len(values) == 4:
            add(path, plain(values[1]))
            add(path, plain(values[3]))
    for name in ERRORS:
        for path in sorted((ROOT / "crates" / name / "src").rglob("*.rs")):
            for one in re.finditer(rf"#\[error\({QUOTED}\)\]", code(path), re.S):
                text = plain(one[1])
                if "{" not in text:
                    add(path, text)
    path = ROOT / "assets/opponents.json"
    for one in json.loads(path.read_text(encoding="utf-8")):
        add(path, one["text"])
    return found


def quote(text: str) -> str:
    """Write a text for a `.po` file."""
    text = text.replace("\\", "\\\\").replace('"', '\\"')
    return '"' + text.replace("\n", "\\n").replace("\t", "\\t") + '"'


def entries(texts: dict, old: dict) -> str:
    """Write all texts, in the order of the first file that has them."""
    parts = []
    for (one, many), places in sorted(texts.items(), key=lambda e: (min(e[1]), e[0])):
        lines = [f"#: {place}" for place in sorted(places)]
        lines.append(f"msgid {quote(one)}")
        if many:
            lines.append(f"msgid_plural {quote(many)}")
        empty = 'msgstr[0] ""\nmsgstr[1] ""' if many else 'msgstr ""'
        lines.append(old.get(quote(one), empty))
        parts.append("\n".join(lines) + "\n")
    return "\n".join(parts)


def update(path: Path, texts: dict) -> None:
    """Add the new texts to a translation, and remove the old ones."""
    head, _, rest = path.read_text(encoding="utf-8").partition("\n\n")
    old = {}
    for part in rest.split("\n\n"):
        name = re.search(r"^msgid (.*)$", part, re.M)
        value = re.search(r"^msgstr.*\Z", part.strip(), re.M | re.S)
        if name and value:
            old[name[1]] = value[0]
    path.write_text(head + "\n\n" + entries(texts, old), encoding="utf-8")


def main(words: list) -> int:
    """Run the script."""
    texts = collect()
    template = HEADER + "\n" + entries(texts, {})
    if words == ["--check"]:
        if TEMPLATE.exists() and TEMPLATE.read_text(encoding="utf-8") == template:
            print(f"The template has all {len(texts)} texts.")
            return 0
        print("The template is old. Start: python3 scripts/texts.py")
        return 1
    if words:
        for word in words:
            update(Path(word), texts)
        return 0
    TEMPLATE.write_text(template, encoding="utf-8")
    print(f"{len(texts)} texts are in {TEMPLATE.relative_to(ROOT)}.")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
