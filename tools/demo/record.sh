#!/usr/bin/env bash
# Records tools/demo/demo.gif: runs HUME in its own WezTerm window, plays
# scenes.sh into it, films that window with film.swift and converts the film
# with ffmpeg, with a strip below it that shows the keys the scenes press.
# Run from anywhere; see README.md for the dependencies.
set -euo pipefail

WEZTERM_APP=/Applications/WezTerm.app
WEZTERM_CLI=$WEZTERM_APP/Contents/MacOS/wezterm
# Pause after each typed character or pressed key, unless a call names its own.
TYPING_MS=90
GIF_FPS=25
GIF_WIDTH=1200

for tool in cargo ffmpeg ffprobe jq swiftc; do
  command -v "$tool" >/dev/null || { echo "record.sh: $tool not found on PATH" >&2; exit 1; }
done
[ -x "$WEZTERM_CLI" ] || { echo "record.sh: $WEZTERM_CLI not found" >&2; exit 1; }

cd "$(dirname "$0")/../.."

# The recording edits these two files and never saves, but uncommitted changes
# in them would show as git-diff signs from the first frame.
if ! git diff --quiet HEAD -- hume-grid/src/geometry.rs user-manual/docs/getting-started.md; then
  echo "record.sh: commit or stash your changes to hume-grid/src/geometry.rs and user-manual/docs/getting-started.md first" >&2
  exit 1
fi

cargo build --release

work=$(mktemp -d)
gui=
recorder=
# film finishes its file only when it stops on SIGINT, and exits only once
# its stdin, the key log, is closed.
cleanup() {
  exec 4>&-
  if [ -n "$recorder" ]; then kill -INT "$recorder" 2>/dev/null || true; wait "$recorder" || true; fi
  if [ -n "$gui" ]; then kill "$gui" 2>/dev/null || true; fi
  rm -rf "$work"
}
trap cleanup EXIT

swiftc -O tools/demo/film.swift -o "$work/film"
swiftc -O tools/demo/captions.swift -o "$work/captions"

pause() {
  sleep "$(printf '%d.%03d' $(($1 / 1000)) $(($1 % 1000)))"
}

send() {
  "$WEZTERM_CLI" cli send-text --pane-id "$pane" --no-paste -- "$1"
}

# log_key KIND TEXT: adds a key to the log captions.swift reads, while filming.
log_key() {
  if [ -n "$recorder" ]; then printf '%s\t%s\n' "$1" "$2" >&4; fi
}

# send_chars FIRST REST TEXT MS: types TEXT one character at a time, MS apart,
# logging the first character as a key of kind FIRST and the others as REST.
send_chars() {
  local i kind=$1
  for ((i = 0; i < ${#3}; i++)); do
    send "${3:i:1}"
    log_key "$kind" "${3:i:1}"
    kind=$2
    pause "$4"
  done
}

# type_keys KEYS [MS]: types keys that run commands, each shown on its own.
type_keys() {
  send_chars start start "$1" "${2:-$TYPING_MS}"
}

# type_prompt TEXT [MS]: types TEXT into a prompt or a picker, shown as one word.
type_prompt() {
  send_chars start cont "$1" "${2:-$TYPING_MS}"
}

# type_insert TEXT [MS]: types TEXT into the buffer in Insert mode, which the
# caption strip leaves out.
type_insert() {
  send_chars text text "$1" "${2:-$TYPING_MS}"
}

# press KEY [COUNT]
press() {
  local seq label n
  case $1 in
    Enter) seq=$'\r' label=⏎ ;;
    Escape) seq=$'\e' label=Esc ;;
    Backspace) seq=$'\x7f' label=⌫ ;;
    Down) seq=$'\e[B' label=↓ ;;
    Left) seq=$'\e[D' label=← ;;
    Ctrl+D) seq=$'\x04' label=Ctrl-d ;;
    Ctrl+O) seq=$'\x0f' label=Ctrl-o ;;
    Ctrl+P) seq=$'\x10' label=Ctrl-p ;;
    Ctrl+S) seq=$'\x13' label=Ctrl-s ;;
    Ctrl+U) seq=$'\x15' label=Ctrl-u ;;
    Ctrl+W) seq=$'\x17' label=Ctrl-w ;;
    Ctrl+X) seq=$'\x18' label=Ctrl-x ;;
    *) echo "record.sh: no byte sequence for key $1" >&2; exit 1 ;;
  esac
  if ((${2:-1} > 1)); then label+=×$2; fi
  for ((n = 0; n < ${2:-1}; n++)); do
    send "$seq"
    if ((n == 0)); then log_key start "$label"; fi
    pause "$TYPING_MS"
  done
}

# screen_shows REGEX SECONDS: whether the visible screen matches REGEX within
# SECONDS. It checks at least once.
screen_shows() {
  local deadline=$((SECONDS + $2))
  until [[ $("$WEZTERM_CLI" cli get-text --pane-id "$pane") =~ $1 ]]; do
    ((SECONDS < deadline)) || return 1
    sleep 0.25
  done
}

# wait_screen REGEX SECONDS: waits until the visible screen matches REGEX.
wait_screen() {
  screen_shows "$1" "$2" || { echo "record.sh: the screen did not match /$1/ within $2 s" >&2; exit 1; }
}

# Starts filming and returns once the first frame is in. Everything the scenes
# do before it stays off-camera. The key log reaches film through a fifo on
# fd 4, which film stamps with the film's clock.
show() {
  mkfifo "$work/keys"
  "$work/film" "$gui" "$work/raw.mov" "$work/keys.tsv" <"$work/keys" >"$work/film.out" &
  recorder=$!
  exec 4>"$work/keys"
  local deadline=$((SECONDS + 10))
  until [ -s "$work/film.out" ]; do
    if ! kill -0 "$recorder" 2>/dev/null; then
      recorder=
      echo "record.sh: film exited before filming" >&2
      exit 1
    fi
    ((SECONDS < deadline)) || { echo "record.sh: film did not start within 10 s" >&2; exit 1; }
    sleep 0.05
  done
}

gui_sockets() {
  compgen -G "$HOME/.local/share/wezterm/gui-sock-*" || true
}

# Launched through open, macOS activates the new window. Started as a child
# of this script, it would open unfocused behind the terminal running it. The
# new instance's process id is the one in the socket it adds.
sockets_before=$(gui_sockets)
open -n -a "$WEZTERM_APP" --args --config-file "$PWD/tools/demo/wezterm.lua" \
  start --always-new-process --cwd "$PWD" \
  -- "$PWD/target/release/hume" --config tools/demo/init.scm hume-grid/src/lib.rs
deadline=$((SECONDS + 10))
until [ -n "$gui" ]; do
  for socket in $(gui_sockets); do
    grep -qxF "$socket" <<<"$sockets_before" || gui=${socket##*/gui-sock-}
  done
  if [ -z "$gui" ]; then
    ((SECONDS < deadline)) || { echo "record.sh: WezTerm opened no socket" >&2; exit 1; }
    sleep 0.1
  fi
done
export WEZTERM_UNIX_SOCKET="$HOME/.local/share/wezterm/gui-sock-$gui"

deadline=$((SECONDS + 10))
until pane=$("$WEZTERM_CLI" cli list --format json | jq -er '.[0].pane_id'); do
  ((SECONDS < deadline)) || { echo "record.sh: WezTerm opened no pane" >&2; exit 1; }
  sleep 0.1
done

source tools/demo/scenes.sh

[ -n "$recorder" ] || { echo "record.sh: scenes.sh never called show" >&2; exit 1; }
exec 4>&-
kill -INT "$recorder"
wait "$recorder"
recorder=

type_keys ":qa!"
press Enter
deadline=$((SECONDS + 10))
while kill -0 "$gui" 2>/dev/null; do
  ((SECONDS < deadline)) || { echo "record.sh: HUME did not quit after :qa!" >&2; exit 1; }
  sleep 0.25
done
gui=

film_width=$(ffprobe -v error -select_streams v:0 -show_entries stream=width -of csv=p=0 "$work/raw.mov")
mkdir "$work/strip"
"$work/captions" "$work/keys.tsv" "$film_width" "$work/strip"

# vstack holds the strip's last frame, a blank, until the film ends.
ffmpeg -v error -i "$work/raw.mov" -f concat -safe 0 -i "$work/strip/captions.ffconcat" \
  -filter_complex "[1]fps=$GIF_FPS,format=rgb24[strip];[0][strip]vstack,fps=$GIF_FPS,scale=$GIF_WIDTH:-2:flags=lanczos,split[a][b];[a]palettegen[p];[b][p]paletteuse" \
  -loop 0 "$work/demo.gif"

mv "$work/demo.gif" tools/demo/demo.gif
