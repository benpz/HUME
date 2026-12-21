#!/usr/bin/env python3
"""Compile the user manual's pages into plain Markdown for HUME's `:help`.

Usage: compile-manual.py <docs-dir> <dest-dir> <sidebar-json>

Rewrites the VitePress-only markup the manual uses into Markdown a terminal
editor can show, and writes every page to the same relative path under
<dest-dir>, which must not exist yet. Each table row becomes a block under a
level 4 heading, laid out to read on an 80-column screen. Markup it does not
know stops it with the page and line, so a new construct in the manual is
handled here before a release ships it.

<sidebar-json> is the website's sidebar. A help buffer has no sidebar, so the
compiler writes the same list as a contents page and opens every page with a
link to it.
"""

import json
import re
import sys
from pathlib import Path

CODE_SPAN = re.compile(r"(`[^`]*`)")
SIGNATURE_RUN = re.compile(r"((?:`[^`]+`\{\.sig\}[ \t]*)+)")
FENCE = re.compile(r"^(\s*)(`{3,}|~{3,})(.*)$")
CONTAINER = re.compile(r"^:::\s*(\S+)\s*(.*)$")
INCLUDE = re.compile(r"^<<<\s+@/(\S+?)\{(\w+)\}\s*$")
IMAGE = re.compile(r"^\s*<img\s[^>]*>\s*$")
LEFTOVER = re.compile(r"<[A-Za-z!/][^>]*>?|\{\.[\w-]+\}|^\s*:::")
DEMO_TOKEN = re.compile(r'<span class="(sel|head)">|</span>|&nbsp;|[<&]|[^<&]+')
TABLE_SEPARATOR = re.compile(r"^\s*\|?\s*:?-+:?\s*(\|\s*:?-+:?\s*)*\|?\s*$")
CELL_BORDER = re.compile(r"(?<!\\)\|")
ROW_HEADING = re.compile(r"^#{4}\s")

CONTENTS = "contents.md"

BOX_TITLES = {"info": "Info", "tip": "Tip", "warning": "Warning", "danger": "Danger"}
SELECTION_OPEN, SELECTION_CLOSE = "«", "»"


class ManualError(Exception):
    pass


def outside_code(line, transform):
    """Apply `transform` to the parts of `line` outside its code spans."""
    return "".join(
        part if CODE_SPAN.fullmatch(part) else transform(part) for part in CODE_SPAN.split(line)
    )


def join_signatures(line):
    def replace(match):
        spans = " ".join(re.findall(r"`[^`]+`", match.group(1)))
        rest = line[match.end():].lstrip()
        if rest and not rest.startswith("|"):
            return spans + ": "
        return spans + (" " if match.group(1) != match.group(1).rstrip() else "")

    return SIGNATURE_RUN.sub(replace, line)


def inline(line):
    line = join_signatures(line)
    if line.lstrip().startswith("|"):
        line = outside_code(line, lambda part: part.replace("<br>", "; "))
    return line


def check(line, where):
    text = "".join(part for part in CODE_SPAN.split(line) if not CODE_SPAN.fullmatch(part))
    found = LEFTOVER.search(text)
    if found:
        raise ManualError(f"{where}: markup the compiler does not know: {found.group(0).strip()}")


def demo_text(line, where):
    out, stack = [], []
    for token in DEMO_TOKEN.finditer(line):
        kind, text = token.group(1), token.group(0)
        if kind == "sel" or (kind == "head" and "sel" not in stack):
            out.append(SELECTION_OPEN)
            stack.append(kind)
        elif kind == "head":
            stack.append("inner")
        elif text == "</span>":
            if not stack:
                raise ManualError(f"{where}: unmatched </span> in a key demo")
            if stack.pop() != "inner":
                out.append(SELECTION_CLOSE)
        elif text == "&nbsp;":
            out.append(" ")
        elif text in ("<", "&"):
            raise ManualError(f"{where}: markup the compiler does not know in a key demo: {line}")
        else:
            out.append(text)
    if stack:
        raise ManualError(f"{where}: unclosed <span> in a key demo")
    return "".join(out)


def key_demo(lines, where):
    """A demo's captions, each over a text block of its lines."""
    groups = []
    for raw in lines:
        line = raw.strip()
        if line.endswith("<br>"):
            line = line[: -len("<br>")]
        if not line:
            continue
        caption = re.fullmatch(r"<strong>(.*)</strong>", line)
        if caption:
            groups.append((re.sub(r"<code>(.*?)</code>", r"`\1`", caption.group(1)), []))
        elif groups:
            groups[-1][1].append(demo_text(line, where))
        else:
            groups.append((None, [demo_text(line, where)]))
    out = []
    for i, (caption, body) in enumerate(groups):
        if i:
            out.append("")
        if caption is not None:
            out += [f"**{caption}**", ""]
        out += ["```text", *body, "```"]
    return out


def cells(row):
    """The trimmed cells of the table row `row`, each `\\|` read as `|`."""
    inner = row.strip()
    inner = inner[1:] if inner.startswith("|") else inner
    inner = inner[:-1] if inner.endswith("|") and not inner.endswith("\\|") else inner
    return [cell.strip().replace("\\|", "|") for cell in CELL_BORDER.split(inner)]


def table_blocks(header, rows):
    """Each row as a level 4 heading naming its first cell, a line for each
    middle cell labelled by its header, and its last cell as a paragraph."""
    out = []
    for row in rows:
        row = row + [""] * (len(header) - len(row))
        labels = [f"{header[i]}: {row[i]}" for i in range(1, len(header) - 1) if row[i]]
        description = row[len(header) - 1] if len(header) > 1 else ""
        if out:
            out.append("")
        out += [f"#### {row[0]}", ""]
        if labels:
            out += labels + [""]
        if description:
            out.append(description)
        if out[-1] == "":
            out.pop()
    return out


def compile_page(text, src_dir, name):
    lines = text.splitlines()
    out = []
    fence = None
    box = None
    centered = False
    i = 0

    def emit(line):
        if box == "quote":
            out.append(f"> {line}" if line else ">")
        else:
            out.append(line)

    def blank_line_before():
        if out and out[-1].strip() not in ("", ">"):
            emit("")

    while i < len(lines):
        line = lines[i]
        where = f"{name}:{i + 1}"
        i += 1
        opener = FENCE.match(line)
        if fence:
            emit(line)
            if opener and opener.group(2)[0] == fence[0] and len(opener.group(2)) >= len(fence) and not opener.group(3).strip():
                fence = None
            continue
        if opener:
            fence = opener.group(2)
            label = re.match(r"^(\S*)\s*\[([^\]]+)\]\s*$", opener.group(3))
            if box == "group" and label:
                emit(f"**{label.group(2)}**")
                emit("")
                emit(f"{opener.group(1)}{fence}{label.group(1)}")
            else:
                emit(line)
            continue
        container = CONTAINER.match(line)
        if container:
            if box:
                raise ManualError(f"{where}: a box inside a box")
            kind, title = container.group(1), container.group(2).strip()
            if kind == "code-group":
                box = "group"
            elif kind == "details":
                box = "quote"
                emit(f"**{title or 'Details'}**")
                emit("")
            elif kind in BOX_TITLES:
                box = "quote"
                emit(f"**{BOX_TITLES[kind]}: {title}**" if title else f"**{BOX_TITLES[kind]}**")
                emit("")
            else:
                raise ManualError(f"{where}: unknown box kind: {kind}")
            continue
        if line.strip() == ":::":
            if not box:
                raise ManualError(f"{where}: ::: closes no box")
            box = None
            continue
        if line.strip() == '<div class="key-demo">':
            demo = []
            while i < len(lines) and lines[i].strip() != "</div>":
                demo.append(lines[i])
                i += 1
            if i == len(lines):
                raise ManualError(f"{where}: unclosed key demo")
            i += 1
            for demo_line in key_demo(demo, where):
                emit(demo_line)
            continue
        if line.strip() == '<div align="center">':
            centered = True
            continue
        if centered and line.strip() == "</div>":
            centered = False
            continue
        if IMAGE.match(line):
            continue
        include = INCLUDE.match(line)
        if include:
            body = (src_dir / include.group(1)).read_text(encoding="utf-8").rstrip("\n")
            for part in [f"```{include.group(2)}", *body.split("\n"), "```"]:
                emit(part)
            continue
        if line.lstrip().startswith("|") and i < len(lines) and TABLE_SEPARATOR.match(lines[i]):
            rows = []
            at = i - 1
            i += 1
            while i < len(lines) and lines[i].lstrip().startswith("|"):
                rows.append(lines[i])
                i += 1
            parsed = []
            for offset, row in [(at, line)] + [(at + 2 + n, row) for n, row in enumerate(rows)]:
                row = inline(row)
                check(row, f"{name}:{offset + 1}")
                parsed.append(cells(row))
            blank_line_before()
            for block_line in table_blocks(parsed[0], parsed[1:]):
                emit(block_line)
            if i < len(lines) and lines[i].strip():
                emit("")
            continue
        if ROW_HEADING.match(line):
            raise ManualError(f"{where}: a level 4 heading, the level a help page gives a table row")
        line = inline(line)
        check(line, where)
        emit(line)
    if fence or box or centered:
        raise ManualError(f"{name}: a fence, box or block is still open at the end")
    return "\n".join(out) + ("\n" if text.endswith("\n") else "")


def sidebar_page(entry):
    """The page a sidebar entry links, as its path under the docs folder."""
    link = entry["link"]
    return "index.md" if link == "/" else f"{link.strip('/')}.md"


def contents_page(sidebar):
    """The contents page's lines and the pages it lists, in sidebar order.

    A top-level entry with no link is a group: a heading over its entries.
    """
    lines, pages = ["# Contents"], []

    def items(entries, depth):
        for entry in entries:
            page = sidebar_page(entry)
            pages.append(page)
            lines.append(f"{'  ' * depth}- [{entry['text']}]({page})")
            items(entry.get("items", []), depth + 1)

    in_list = False
    for entry in sidebar:
        if "link" in entry:
            if not in_list:
                lines.append("")
            items([entry], 0)
        else:
            lines += ["", f"## {entry['text']}", ""]
            items(entry["items"], 0)
        in_list = "link" in entry
    return lines, pages


def compile_manual(src_dir, dest_dir, sidebar_path):
    sidebar = json.loads(sidebar_path.read_text(encoding="utf-8"))
    contents, listed = contents_page(sidebar)
    sources = sorted(page.relative_to(src_dir) for page in src_dir.rglob("*.md"))
    names = [rel.as_posix() for rel in sources]
    if CONTENTS in names:
        raise ManualError(f"{CONTENTS}: the name of the contents page the compiler writes")
    for name in names:
        if name not in listed:
            raise ManualError(f"{name}: a page the sidebar ({sidebar_path.name}) does not list")
    for name in listed:
        if name not in names:
            raise ManualError(f"{sidebar_path.name}: lists {name}, which is no page of the manual")

    def write(rel, text):
        target = dest_dir / rel
        target.parent.mkdir(parents=True, exist_ok=True)
        with open(target, "w", encoding="utf-8", newline="\n") as out:
            out.write(text)

    dest_dir.mkdir(parents=True)
    for rel in sources:
        text = compile_page((src_dir / rel).read_text(encoding="utf-8"), src_dir, rel.as_posix())
        up = "../" * (len(rel.parts) - 1)
        write(rel, f"[Contents]({up}{CONTENTS})\n\n{text}")
    write(Path(CONTENTS), "\n".join(contents) + "\n")


def main(argv):
    if len(argv) != 4:
        sys.exit(__doc__)
    try:
        compile_manual(Path(argv[1]), Path(argv[2]), Path(argv[3]))
    except ManualError as err:
        sys.exit(f"compile-manual: {err}")


if __name__ == "__main__":
    main(sys.argv)
