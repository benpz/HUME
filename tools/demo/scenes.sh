# HUME demo scenes, sourced by tools/demo/record.sh, which defines type_keys,
# type_prompt, type_insert, press, pause, screen_shows, wait_screen and show.
# See tools/demo/README.md.
#
# The recording edits real files of this repo (hume-grid/src/geometry.rs and
# user-manual/docs/getting-started.md), and record.sh quits with :qa! once the
# scenes end, so nothing is saved.
#
# Story: jump across the workspace with the LSP symbol pickers, add a method
# with auto-pairs, auto-indent and a completion with its documentation box,
# wrap words in backticks with surround, rename with sift, hoist two fields
# that sift keeps and align the bindings they become, and step back through
# the session in the undo tree opened from the command palette. Then select a
# two-line string in the Scheme plugin, run its command on the manual page,
# move a table column, add a numbered item and reflow a paragraph, while the
# key-hint box shows what can follow `m`, `Ctrl-p` and `G`.
#
# Enter typed in Insert mode is type_insert $'\r', so the caption strip leaves
# it out with the rest of the typed text.

# ── Launch (off-camera) ───────────────────────────────────────────────────────
# rust-analyzer answers a workspace symbol query with the crates it has loaded
# so far, and the picker does not ask again, so each attempt reopens it until
# the answer lists the whole workspace: rect_matches is the count of the whole
# workspace's matches for Rect. The counter reads "0/0 …" while the answer is
# pending, and the count ends at the picker's border once it is in. Each
# attempt types the query only once the picker is open, since with no server
# `zS` opens none and the query's keys would edit the buffer.
rect_matches='symbols: Rect +20/20'
warm_deadline=$((SECONDS + 300))
until
  type_keys "zS"
  screen_shows 'workspace symbols:' 2 &&
    type_prompt "Rect" &&
    screen_shows 'symbols: Rect +[0-9]+/[0-9]+[^ 0-9]|timed out' 30 &&
    screen_shows "$rect_matches" 0
do
  if ((SECONDS >= warm_deadline)); then
    echo "scenes.sh: the workspace symbol picker did not show /$rect_matches/ within 300 s" >&2
    exit 1
  fi
  press Escape
  pause 2000
done
press Escape
pause 1200
show

# ── Scene 1 — workspace and document symbol pickers, inlay hints, hover ──────
# The workspace picker lists matches alphabetically, so Rect's definition in
# geometry.rs is the thirteenth row; twelve Downs reach it.
pause 800
type_keys "zS"
pause 400
type_prompt "Rect"
wait_screen "$rect_matches" 20
pause 600
press Down 12
pause 300
press Enter
pause 800
type_keys "zs"
pause 400
type_prompt "cent"
pause 800
press Enter
pause 1000
type_keys "/"
type_prompt "min"
press Enter
pause 300
type_keys "K"
pause 1500
press Escape
pause 400

# ── Scene 2 — a new method: auto-pairs, auto-indent and a completion ─────────
# Enter after the doc line continues the comment, and Ctrl+W takes the
# continued `/// ` back. Typing `(` inserts `()`, and the pause inside them
# shows the `(` matched while the cursor is in Insert mode; the `)` typed after
# it steps over the paired one. `.` is a trigger character for rust-analyzer, so the menu opens
# without a key; `ating_su` narrows it to saturating_sub, whose docs show in
# the box beside the menu. Accepting inserts the bare name, without parens. The
# first Escape closes the signature popup, the second leaves Insert mode.
type_keys ":"
type_prompt "102"
press Enter
type_keys "o"
type_insert $'\r'
type_insert "/// Removes rows from the bottom of self, saturating at a height of zero." 45
type_insert $'\r'
pause 400
press Ctrl+W
type_insert "pub fn without_bottom(self, rows: u16" 45
pause 1200
type_insert ") -> Rect {" 45
type_insert $'\r'
type_insert "Rect {" 45
type_insert $'\r'
type_insert "height: self.height.satur" 60
pause 600
type_insert "ating_su"
pause 600
press Ctrl+D
pause 1200
press Enter
type_insert "(rows),"
type_insert $'\r'
type_insert "..self"
pause 900
press Escape
pause 300
press Escape
pause 500

# ── Scene 3 — surround: backticks around three words at once ─────────────────
# `s` sifts the doc line down to one cursor per match; `m w` adds the pair the
# next key names.
type_keys ":"
type_prompt "104"
press Enter
type_keys "xs"
type_prompt '\b(rows|self|height)\b'
pause 500
press Enter
pause 700
type_keys 'mw`'
pause 1200

# ── Scene 4 — document symbols, then rename with sift ────────────────────────
# The pause after `m` shows the key-hint box. `m i p` selects the doc comment
# and the function together, so the doc's mention of the parameter is renamed
# with the six others. Ctrl+O returns to the previous jump.
type_keys "zs"
pause 400
type_prompt "contains"
pause 700
press Enter
pause 800
type_keys "m"
pause 1200
type_keys "ip"
pause 400
type_keys "s"
type_prompt '\bpos\b'
pause 500
press Enter
pause 800
type_keys "c"
type_insert "cell"
press Escape
pause 800
type_keys "u"
pause 400
press Ctrl+O 2
pause 800

# ── Scene 5 — keep two fields, turn them into bindings, align them ───────────
# `m i {`, `_` and `S` select the four field lines of centered's Rect literal. The
# sift prompt previews `k!/saturating`, the lines without a match; deleting the
# `!` flips the preview to the lines with one. They paste above `Rect {` one
# level too deep, and `<` dedents the pasted selection. `S` splits it into one
# cursor per line, `I` inserts at each line's start, and `x` re-selects each
# cursor's line for the next sift. The struct literal then takes shorthand
# fields, and `&` lines up the `=` of the function's four bindings.
type_keys ":"
type_prompt "97"
press Enter
type_keys "mi{_"
pause 400
type_keys "S"
pause 400
type_keys "s"
type_prompt "k!/saturating"
pause 1200
press Left 11
press Backspace
pause 1200
press Enter
pause 400
type_keys "xd"
pause 300
type_keys ":"
type_prompt "96"
press Enter
type_keys "P"
pause 700
type_keys "<"
pause 400
type_keys "S"
pause 400
type_keys "I"
type_insert "let "
press Escape
pause 300
type_keys "xs"
type_prompt ":"
press Enter
type_keys "c"
type_insert " ="
press Escape
pause 300
type_keys "xs"
type_prompt ","
press Enter
type_keys "c"
type_insert ";"
press Escape
pause 600
type_keys ":"
type_prompt "98"
press Enter
type_keys "o"
type_insert "x,"
type_insert $'\r'
type_insert "y,"
press Escape
pause 700
type_keys ":"
type_prompt "94"
press Enter
type_keys "x"
press Ctrl+X 3
pause 400
type_keys "s"
type_prompt "="
press Enter
pause 600
type_keys "&"
pause 1500

# ── Scene 6 — the command palette opens the undo tree ────────────────────────
# Enter moves the buffer to the highlighted revision and draws what that
# revision changed inline. The last jump returns to the newest revision.
type_keys "H"
pause 400
type_prompt "undotree"
pause 600
press Enter
pause 1000
press Down 5
press Enter
pause 1300
press Ctrl+U
press Enter
pause 500
press Escape
pause 500

# ── Scene 7 — a two-line string in the Scheme plugin ─────────────────────────
# The grammar knows the docstring's extent, so `m i "` selects it from either
# of its lines.
type_keys "zf"
pause 400
type_prompt "demo.scm"
pause 400
press Enter
pause 700
type_keys ":"
type_prompt "31"
press Enter
pause 400
type_keys 'mi"'
pause 1500

# ── Scene 8 — the plugin builds the manual's table of contents ───────────────
# Ctrl+S in the file picker opens the manual page in a split below. :demo-toc
# inserts a list of links to the page's sections, ten lines with its blank
# line, so the lines below move down by ten. Ctrl-p z zooms the manual's pane.
type_keys "zf"
pause 400
type_prompt "gettin"
pause 800
press Ctrl+S
pause 1000
type_keys ":"
type_prompt "demo-toc"
press Enter
pause 1500
press Ctrl+P
pause 1200
type_keys "z"
pause 600

# ── Scene 9 — a table column, a numbered item and a reflow ───────────────────
# In the Modes table, `m |` selects the "What it does" column, and `G T h`,
# after a pause on the hint box `G` opens, moves it left of "How to enter". A new item after the first of the
# numbered list renumbers the items below it. `:reflow 60` rewraps the
# paragraph `m i p` selects, one line further down for the new item.
type_keys "/"
type_prompt "Grow"
press Enter
pause 500
type_keys "m|"
pause 800
type_keys "G"
pause 1200
type_keys "Th"
pause 1000
type_keys ":"
type_prompt "27"
press Enter
type_keys "o"
type_insert "Find a command: press H and type part of its name." 45
pause 500
press Escape
pause 800
type_keys ":"
type_prompt "41"
press Enter
type_keys "mip"
pause 400
type_keys ":"
type_prompt "reflow 60"
press Enter
pause 2500
