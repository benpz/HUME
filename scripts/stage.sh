#!/usr/bin/env bash
# Stage an archive-ready directory tree under dist/stage/<name>/.
# Usage: stage.sh <target-triple> <layout>
#   layout = "unix"    -> bin/hume + share/hume/runtime/<runtime contents>
#   layout = "windows" -> hume.exe + runtime/<runtime contents>
# Either way the runtime also gets manual/, the user manual compiled for :help.
set -euo pipefail

target="$1"
layout="$2"

root="$(git rev-parse --show-toplevel)"
version="$(cargo metadata --format-version 1 --no-deps \
    --manifest-path "$root/hume-editor/Cargo.toml" \
  | python3 -c 'import json,sys; d=json.load(sys.stdin); print(next(p["version"] for p in d["packages"] if p["name"] == "hume-editor"))')"
sha="$(git rev-parse --short HEAD)"
name="hume-${version}-${sha}-${target}"
stage="$root/dist/stage/$name"

exe="hume"
if [[ "$target" == *windows* ]]; then
    exe="hume.exe"
fi
bin_src="$root/target/$target/release/$exe"

mkdir -p "$root/dist/stage"
rm -rf "$stage"

if [[ "$layout" == "unix" ]]; then
    mkdir -p "$stage/bin" "$stage/share/hume/runtime"
    cp "$bin_src" "$stage/bin/hume"
    chmod 755 "$stage/bin/hume"
    cp -R "$root/runtime/." "$stage/share/hume/runtime/"
    runtime="$stage/share/hume/runtime"
else
    mkdir -p "$stage/runtime"
    cp "$bin_src" "$stage/$exe"
    cp -R "$root/runtime/." "$stage/runtime/"
    runtime="$stage/runtime"
fi

# A build from this checkout compiles its own runtime/manual; the archive gets a fresh one.
rm -rf "$runtime/manual"
python3 "$root/scripts/compile-manual.py" "$root/user-manual/docs" "$runtime/manual" \
  "$root/user-manual/.vitepress/sidebar.json"

cp "$root/README.md" "$root/LICENSE" "$stage/"
echo "Staged: $stage"
