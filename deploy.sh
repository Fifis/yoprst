#!/usr/bin/env bash
# Build the release version of Ёпрст and upload it to OVH shared hosting over SFTP.
#
# Usage:
#   ./deploy.sh              build, assemble dist/, ask for confirmation, upload
#   ./deploy.sh --yes        the same without the confirmation question
#   ./deploy.sh --build-only build and assemble dist/ without uploading
#
# Credentials: as for the reflower, store the OVH login and password in ~/.netrc (chmod 600):
#   machine ftp.cluster027.hosting.ovh.net login LOGIN password PASSWORD
# lftp reads them when connecting to the bare hostname. Never write the password into this file.
#
# Settings may be overridden through environment variables:
#   OVH_HOST     SFTP host                       (default: ftp.cluster027.hosting.ovh.net)
#   OVH_DIR      remote directory, relative to the FTP home; served as https://kostyrka.lu/tools/yoprst/
#                                                (default: kostyrkalu/tools/yoprst)
#   OVH_DELETE   set to 1 to delete remote files that no longer exist locally (off by default)
#   WASM_OPT     path to a wasm-opt binary       (default: the copy Trunk caches, else the one on the PATH)
#
# Requirements: cargo, the wasm32-unknown-unknown target, wasm-bindgen-cli (same version as in Cargo.lock), lftp.
# Optional: wasm-opt (from Binaryen) version 131 or newer, for a smaller .wasm file. Older versions are skipped:
# version 108, shipped by the distribution, mislabels the externref table that wasm-bindgen 0.2.130 exports, and the
# page then fails at start-up («WebAssembly.Table.set(): Argument 1 is invalid for table»), although the build
# succeeds. The pinned copy that Trunk downloads for Schik (`wasm_opt = "version_131"`) is used when present.

set -euo pipefail

OVH_HOST="${OVH_HOST:-ftp.cluster027.hosting.ovh.net}"
OVH_DIR="${OVH_DIR:-kostyrkalu/tools/yoprst}"
OVH_DELETE="${OVH_DELETE:-0}"

CRATE_NAME="yoprst"
PROJECT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
WASM_FILE="$PROJECT_DIR/target/wasm32-unknown-unknown/release/$CRATE_NAME.wasm"
PKG_DIR="$PROJECT_DIR/web/pkg"
DIST_DIR="$PROJECT_DIR/dist"

cd "$PROJECT_DIR"

# --- 1. Native tests of the linguistic engine -------------------------------------------------------------------
echo "==> cargo test"
cargo test --quiet

# --- 2. Release build of the WebAssembly module -----------------------------------------------------------------
echo "==> cargo build --release (wasm32)"
cargo build --release --target wasm32-unknown-unknown

# The wasm-bindgen CLI refuses to process a module built with a different crate version, so check early.
cli_version="$(wasm-bindgen --version | awk '{print $2}')"
lock_version="$(awk '/^name = "wasm-bindgen"$/ { getline; gsub(/"/, "", $3); print $3; exit }' Cargo.lock)"
if [[ "$cli_version" != "$lock_version" ]]; then
  echo "Error: wasm-bindgen CLI $cli_version does not match crate $lock_version in Cargo.lock." >&2
  echo "Run: cargo install wasm-bindgen-cli --version $lock_version" >&2
  exit 1
fi

echo "==> wasm-bindgen"
wasm-bindgen --target web --no-typescript --remove-name-section --remove-producers-section --out-dir "$PKG_DIR" "$WASM_FILE"

# Choose wasm-opt: an explicit WASM_OPT, else Trunk's pinned copy, else the one on the PATH. Whichever is found must
# be at least version 131 (see the header); an older or unrecognised binary is skipped rather than risking a module
# that builds but cannot start in the browser.
WASM_OPT_MIN_VERSION=131
trunk_wasm_opt="${XDG_CACHE_HOME:-$HOME/.cache}/trunk/wasm-opt-version_131/bin/wasm-opt"
wasm_opt="${WASM_OPT:-}"
if [[ -z "$wasm_opt" && -x "$trunk_wasm_opt" ]]; then
  wasm_opt="$trunk_wasm_opt"
elif [[ -z "$wasm_opt" ]]; then
  wasm_opt="$(command -v wasm-opt || true)"
fi

if [[ -z "$wasm_opt" ]]; then
  echo "    (wasm-opt not found; skipping size optimisation)"
else
  # `wasm-opt --version` prints, for example, "wasm-opt version 131 (version_131)"; the third field is the number.
  wasm_opt_version="$("$wasm_opt" --version 2>/dev/null | awk '{print $3}')"
  if [[ ! "$wasm_opt_version" =~ ^[0-9]+$ ]] || (( wasm_opt_version < WASM_OPT_MIN_VERSION )); then
    echo "    ($wasm_opt is version '${wasm_opt_version:-unknown}', older than $WASM_OPT_MIN_VERSION; skipping size optimisation)"
  else
    # wasm-opt reads the enabled WebAssembly features from the module itself; if it still fails, keep the original.
    echo "==> wasm-opt -Oz (version $wasm_opt_version: $wasm_opt)"
    if "$wasm_opt" -Oz -o "$PKG_DIR/optimised.wasm" "$PKG_DIR/${CRATE_NAME}_bg.wasm"; then
      mv "$PKG_DIR/optimised.wasm" "$PKG_DIR/${CRATE_NAME}_bg.wasm"
    else
      rm -f "$PKG_DIR/optimised.wasm"
      echo "    (wasm-opt failed; using the unoptimised module)"
    fi
  fi
fi

# --- 3. Assemble exactly the files the server needs -------------------------------------------------------------
echo "==> assembling $DIST_DIR"
rm -rf "$DIST_DIR"
mkdir -p "$DIST_DIR/pkg"
cp web/index.html web/style.css web/app.js web/.htaccess "$DIST_DIR/"
cp "$PKG_DIR/$CRATE_NAME.js" "$PKG_DIR/${CRATE_NAME}_bg.wasm" "$DIST_DIR/pkg/"
echo "    $(du -sh "$DIST_DIR" | cut -f1) in $(find "$DIST_DIR" -type f | wc -l) files"

if [[ "${1:-}" == "--build-only" ]]; then
  echo "Build complete; nothing uploaded. Preview locally with: python3 -m http.server -d dist 8080"
  exit 0
fi

# --- 4. Upload over SFTP ----------------------------------------------------------------------------------------
mirror_options="--reverse --verbose --no-perms"
if [[ "$OVH_DELETE" == "1" ]]; then
  mirror_options="$mirror_options --delete"
fi

echo
echo "About to upload dist/ to sftp://$OVH_HOST/$OVH_DIR (login from ~/.netrc)"
[[ "$OVH_DELETE" == "1" ]] && echo "WARNING: remote files absent from dist/ will be DELETED."
if [[ "${1:-}" != "--yes" ]]; then
  read -rp "Proceed? [y/N] " answer
  if [[ "$answer" != "y" && "$answer" != "Y" ]]; then
    echo "Upload cancelled."
    exit 0
  fi
fi

# A bare hostname with `open` (not sftp://USER@HOST) makes lftp take the login and password from ~/.netrc.
# Files are written under temporary names and renamed, so visitors never load a half-uploaded module.
# The host key must already be known (connect once with `sftp LOGIN@HOST` to accept it), otherwise lftp hangs.
lftp --norc -c "
  set cmd:fail-exit yes
  set xfer:use-temp-file yes
  set net:max-retries 2
  set cmd:default-protocol sftp
  open -p 22 $OVH_HOST
  mkdir -p -f $OVH_DIR
  mirror $mirror_options $DIST_DIR/ $OVH_DIR/
"

echo "Done. Check https://kostyrka.lu/tools/yoprst/"

