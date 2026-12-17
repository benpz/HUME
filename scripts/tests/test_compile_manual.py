"""Tests for scripts/compile-manual.py."""

import importlib.util
import tempfile
import unittest
from pathlib import Path

SCRIPTS = Path(__file__).resolve().parent.parent
DOCS = SCRIPTS.parent / "user-manual" / "docs"
_spec = importlib.util.spec_from_file_location("compile_manual", SCRIPTS / "compile-manual.py")
manual = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(manual)


def compile_text(text, src_dir=DOCS):
    return manual.compile_page(text, src_dir, "page.md")


class Signatures(unittest.TestCase):
    def test_a_signature_before_text_ends_with_a_colon(self):
        self.assertEqual(
            compile_text("| `f` | `(f x)`{.sig} Do it |\n"),
            "| `f` | `(f x)`: Do it |\n",
        )

    def test_signatures_in_a_row_share_one_colon(self):
        self.assertEqual(
            compile_text("| `a`<br>`b` | `(a x)`{.sig} `(b x)`{.sig} Both |\n"),
            "| `a`; `b` | `(a x)` `(b x)`: Both |\n",
        )

    def test_a_signature_closing_its_cell_gets_no_colon(self):
        self.assertEqual(compile_text("| `f` | `(f)`{.sig} |\n"), "| `f` | `(f)` |\n")


class LineBreaks(unittest.TestCase):
    def test_a_break_in_a_table_cell_becomes_a_semicolon(self):
        self.assertEqual(
            compile_text("| `[editor]`<br>`x = 1` | a<br>b |\n"),
            "| `[editor]`; `x = 1` | a; b |\n",
        )


class Containers(unittest.TestCase):
    def test_a_box_with_a_title_becomes_a_quote_headed_by_kind_and_title(self):
        self.assertEqual(
            compile_text("::: warning Plugins are trusted\nFirst.\n\nSecond.\n:::\n"),
            "> **Warning: Plugins are trusted**\n>\n> First.\n>\n> Second.\n",
        )

    def test_a_box_without_a_title_is_headed_by_its_kind(self):
        self.assertEqual(compile_text("::: info\nBody.\n:::\n"), "> **Info**\n>\n> Body.\n")

    def test_a_details_box_is_headed_by_its_title_alone(self):
        self.assertEqual(
            compile_text("::: details What `x` resets\nBody.\n:::\n"),
            "> **What `x` resets**\n>\n> Body.\n",
        )

    def test_a_code_group_keeps_its_fences_and_names_each_one(self):
        self.assertEqual(
            compile_text("::: code-group\n```sh [bash]\necho a\n```\n```fish [fish]\necho b\n```\n:::\n"),
            "**bash**\n\n```sh\necho a\n```\n**fish**\n\n```fish\necho b\n```\n",
        )

    def test_a_fence_inside_a_box_is_quoted_with_it(self):
        self.assertEqual(
            compile_text("::: tip\n```scheme\n(a)\n```\n:::\n"),
            "> **Tip**\n>\n> ```scheme\n> (a)\n> ```\n",
        )


class KeyDemos(unittest.TestCase):
    def test_a_demo_becomes_captions_over_text_blocks_with_the_selection_marked(self):
        demo = (
            '<div class="key-demo">\n'
            "<strong>Cursor here, press <code>m</code> <code>s</code></strong><br>\n"
            'call<span class="head">(</span>one<span class="head">)</span><br>\n'
            "<br>\n"
            "<strong>Press <code>w</code></strong><br>\n"
            'a&nbsp;&nbsp;Lorem<span class="sel">&nbsp;ipsu<span class="head">m</span></span> dolor<br>\n'
            "b&nbsp;&nbsp;Lorem\n"
            "</div>\n"
        )
        self.assertEqual(
            compile_text(demo),
            "**Cursor here, press `m` `s`**\n\n```text\ncall«(»one«)»\n```\n\n"
            "**Press `w`**\n\n```text\na  Lorem« ipsum» dolor\nb  Lorem\n```\n",
        )


class Images(unittest.TestCase):
    def test_images_and_their_centering_block_are_dropped(self):
        self.assertEqual(
            compile_text('<div align="center">\n  <img src="/a.svg" alt="A" />\n</div>\n\nText\n<img src="/b.png" alt="B" />\n'),
            "\nText\n",
        )


class Includes(unittest.TestCase):
    def test_a_file_import_becomes_a_fence_holding_the_file(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "docs").mkdir()
            (root / "snippet.scm").write_text("(a)\n(b)\n")
            self.assertEqual(
                compile_text("<<< @/../snippet.scm{scheme}\n", root / "docs"),
                "```scheme\n(a)\n(b)\n```\n",
            )


class Untouched(unittest.TestCase):
    def test_a_fence_keeps_markup_as_written(self):
        text = "```markdown\n::: info\n<br>\n`x`{.sig}\n```\n"
        self.assertEqual(compile_text(text), text)

    def test_markup_inside_a_code_span_is_text(self):
        text = "Use `<br>` or `<!-- x -->` here.\n"
        self.assertEqual(compile_text(text), text)


class Leftovers(unittest.TestCase):
    def test_html_the_compiler_does_not_know_stops_it_with_the_line(self):
        with self.assertRaisesRegex(manual.ManualError, r"page\.md:2: .*<kbd>"):
            compile_text("Fine.\nPress <kbd>x</kbd>.\n")

    def test_an_attribute_the_compiler_does_not_know_stops_it(self):
        with self.assertRaisesRegex(manual.ManualError, r"page\.md:1: .*\{\.wide\}"):
            compile_text("`x`{.wide}\n")


class WholeManual(unittest.TestCase):
    def test_every_page_of_the_manual_compiles_to_the_same_path(self):
        with tempfile.TemporaryDirectory() as tmp:
            dest = Path(tmp) / "manual"
            manual.compile_manual(DOCS, dest)
            source = sorted(p.relative_to(DOCS) for p in DOCS.rglob("*.md"))
            built = sorted(p.relative_to(dest) for p in dest.rglob("*") if p.is_file())
            self.assertEqual(built, source)

    def test_an_existing_destination_is_refused(self):
        with tempfile.TemporaryDirectory() as tmp:
            with self.assertRaises(FileExistsError):
                manual.compile_manual(DOCS, Path(tmp))


if __name__ == "__main__":
    unittest.main()
