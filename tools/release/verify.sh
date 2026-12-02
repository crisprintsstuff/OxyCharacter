#!/usr/bin/env bash
# Check a just-built release directory. Used by .github/workflows/release.yml.
#
#   tools/release/verify.sh <linux|macos|windows> <out-dir>
set -euo pipefail

PLATFORM="${1:?platform}"
OUT="${2:?output directory}"

fail() {
  echo "verify: $*" >&2
  exit 1
}

# Globs from the workflow are relative to the repo. Later steps cd away,
# and a relative AppImage path then does not exist (the shell reports
# "No such file or directory", exit 127).
abs_path() {
  local f="$1"
  echo "$(cd "$(dirname "$f")" && pwd)/$(basename "$f")"
}

require_listing() {
  local listing="$1"
  shift
  local needle
  for needle in "$@"; do
    if ! grep -q "$needle" <<<"$listing"; then
      echo "$listing" >&2
      fail "archive is missing $needle"
    fi
  done
}

info_from() {
  local bin="$1"
  local work
  work="$(mktemp -d)"
  # A directory that is neither the install folder nor a source checkout.
  local out
  out="$(cd "$work" && "$bin" info makehuman.oxyb)"
  echo "$out"
  grep -q "vertices" <<<"$out"
  rm -rf "$work"
}

verify_windows_subsystems() {
  python - "$(cygpath -w "$1")" <<'PYTHON'
import sys
from pathlib import Path

# PE subsystem 2 is Windows GUI and 3 is Windows Console.
for name, expected in (("oxycharacter.exe", 2), ("oxy.exe", 3)):
    path = Path(sys.argv[1]) / name
    with path.open("rb") as executable:
        if executable.read(2) != b"MZ":
            sys.exit(f"{path}: missing DOS header")
        executable.seek(0x3c)
        pe_offset = int.from_bytes(executable.read(4), "little")
        executable.seek(pe_offset)
        if executable.read(4) != b"PE\0\0":
            sys.exit(f"{path}: missing PE signature")

        optional_header = pe_offset + 24
        executable.seek(optional_header)
        if int.from_bytes(executable.read(2), "little") not in (0x10b, 0x20b):
            sys.exit(f"{path}: missing PE optional header")
        executable.seek(optional_header + 68)
        subsystem = int.from_bytes(executable.read(2), "little")
        if subsystem != expected:
            sys.exit(f"{path}: PE subsystem {subsystem}, expected {expected}")
        print(f"{path}: PE subsystem {subsystem}")
PYTHON
}

case "$PLATFORM" in
  linux)
    tarball="$(abs_path "$(echo "$OUT"/OxyCharacter-*-linux-x86_64.tar.gz)")"
    appimage="$(abs_path "$(echo "$OUT"/OxyCharacter-*-linux-x86_64.AppImage)")"
    [[ -f "$tarball" && -f "$appimage" ]] || fail "expected a tar.gz and an AppImage in $OUT"
    listing="$(tar -tzf "$tarball")"
    require_listing "$listing" '/oxycharacter$' '/oxy$' '/makehuman.oxyb$' '/portable$' \
      '/LICENSE-MIT$' '/LICENSE-APACHE$' '/LICENSES.md$' '/INSTALL.txt$' '/BUNDLE-REVISION.txt$' \
      '/python/oxycharacter/__init__.py$' '/plugins/athletic_build.py$'
    extracted="$(mktemp -d)"
    tar -xzf "$tarball" -C "$extracted"
    root="$(echo "$extracted"/OxyCharacter-*)"
    # The runner's own glibc is whatever ubuntu-* ships; running `oxy info`
    # there proves nothing about older systems. Check the symbol versions.
    max_glibc="${OXY_MAX_GLIBC:-2.39}"
    for b in oxy oxycharacter; do
      need="$(objdump -T "$root/$b" | grep -o 'GLIBC_[0-9][0-9.]*' | sed 's/GLIBC_//' | sort -uV | tail -n 1)"
      [[ -n "$need" ]] || fail "could not read the glibc version $b needs"
      echo "$b needs glibc $need (limit $max_glibc)"
      [[ "$(printf '%s\n%s\n' "$need" "$max_glibc" | sort -V | tail -n 1)" == "$max_glibc" ]] \
        || fail "$b needs glibc $need, newer than the supported $max_glibc"
    done
    info_from "$root/oxy"
    chmod +x "$appimage"
    export APPIMAGE_EXTRACT_AND_RUN=1
    app_out="$(mktemp -d)"
    (
      cd "$app_out"
      "$appimage" oxy info makehuman.oxyb
    ) | tee /tmp/oxy-appimage-info.txt
    grep -q "vertices" /tmp/oxy-appimage-info.txt
    if command -v xvfb-run >/dev/null 2>&1 || command -v Xvfb >/dev/null 2>&1; then
      export VK_ICD_FILENAMES="${VK_ICD_FILENAMES:-/usr/share/vulkan/icd.d/lvp_icd.json}"
      smoke_editor() {
        local bin="$1" shot="$2"
        export OXY_USER_DIR
        OXY_USER_DIR="$(mktemp -d)"
        rm -f "$shot"
        if command -v xvfb-run >/dev/null 2>&1; then
          xvfb-run -a -s "-screen 0 1280x720x24" \
            "$bin" --frames 20 --screenshot "$shot"
        else
          local display=":98" xvfb_pid
          Xvfb "$display" -screen 0 1280x720x24 >/tmp/oxy-xvfb.log 2>&1 &
          xvfb_pid=$!
          DISPLAY="$display" "$bin" --frames 20 --screenshot "$shot"
          kill "$xvfb_pid" >/dev/null 2>&1 || true
        fi
        [[ -s "$shot" ]] || fail "editor smoke screenshot was not written ($shot)"
        echo "editor smoke screenshot: $shot"
      }
      smoke_editor "$root/oxycharacter" "${OXY_SMOKE_SHOT:-/tmp/oxy-release-smoke.png}"
      smoke_editor "$appimage" /tmp/oxy-appimage-smoke.png
    fi
    ;;
  macos)
    dmg="$(abs_path "$(echo "$OUT"/OxyCharacter-*-macos-universal.dmg)")"
    [[ -f "$dmg" ]] || fail "expected a dmg in $OUT"
    mnt="$(mktemp -d)"
    hdiutil attach -nobrowse -readonly -mountpoint "$mnt" "$dmg"
    trap 'hdiutil detach "$mnt" >/dev/null 2>&1 || hdiutil detach -force "$mnt" >/dev/null 2>&1 || true' EXIT
    app="$mnt/OxyCharacter.app"
    [[ -x "$app/Contents/MacOS/oxycharacter" ]] || fail "editor missing from the app bundle"
    [[ -x "$app/Contents/MacOS/oxy" ]] || fail "CLI missing from the app bundle"
    [[ -f "$app/Contents/Resources/makehuman.oxyb" ]] || fail "bundle missing from Resources"
    [[ -f "$app/Contents/Resources/LICENSE-MIT" ]] || fail "LICENCE-MIT missing"
    [[ -f "$app/Contents/Resources/LICENSE-APACHE" ]] || fail "LICENSE-APACHE missing"
    [[ -f "$app/Contents/Resources/LICENSES.md" ]] || fail "LICENSES.md missing"
    [[ -f "$app/Contents/Resources/INSTALL.txt" ]] || fail "INSTALL.txt missing"
    [[ -f "$app/Contents/Resources/python/oxycharacter/__init__.py" ]] || fail "plugin SDK missing"
    [[ ! -e "$app/Contents/MacOS/portable" ]] || fail "the .app must not be a portable layout"
    for bin in oxycharacter oxy; do
      info="$(lipo -info "$app/Contents/MacOS/$bin")"
      echo "$info"
      grep -q "x86_64" <<<"$info"
      grep -q "arm64" <<<"$info"
    done
    info_from "$app/Contents/MacOS/oxy"
    ;;
  windows)
    zip="$(abs_path "$(echo "$OUT"/OxyCharacter-*-windows-x86_64.zip)")"
    setup="$(abs_path "$(echo "$OUT"/OxyCharacter-*-windows-x86_64-setup.exe)")"
    [[ -f "$zip" && -f "$setup" ]] || fail "expected a zip and a setup exe in $OUT"
    zip_win="$(cygpath -w "$zip")"
    listing="$(python -c '
import sys
from zipfile import ZipFile
with ZipFile(sys.argv[1]) as archive:
    bad = archive.testzip()
    if bad is not None:
        sys.exit(f"Corrupt ZIP entry: {bad}")
    print("\n".join(archive.namelist()))
' "$zip_win")"
    require_listing "$listing" '/oxycharacter.exe$' '/oxy.exe$' '/makehuman.oxyb$' '/portable$' \
      '/LICENSE-MIT$' '/LICENSE-APACHE$' '/LICENSES.md$' '/INSTALL.txt$' \
      '/python/oxycharacter/__init__.py$' '/plugins/athletic_build.py$'
    size="$(wc -c < "$setup")"
    if [[ "$size" -lt 10000000 ]]; then
      fail "installer is only $size bytes"
    fi
    extracted="$(mktemp -d)"
    python -m zipfile -e "$zip_win" "$(cygpath -w "$extracted")"
    root="$(echo "$extracted"/OxyCharacter-*)"
    verify_windows_subsystems "$root"
    info_from "$root/oxy.exe"

    # Silent per-user install with the optional desktop shortcut enabled.
    dest="$(mktemp -d)"
    dest_win="$(cygpath -w "$dest")"
    log_win="$(cygpath -w /tmp/oxy-setup.log)"
    MSYS_NO_PATHCONV=1 MSYS2_ARG_CONV_EXCL='*' \
      "$setup" /VERYSILENT /SUPPRESSMSGBOXES /NORESTART "/DIR=$dest_win" "/LOG=$log_win" /TASKS=desktopicon
    desktop_win="$(powershell.exe -NoProfile -Command '[Environment]::GetFolderPath("DesktopDirectory")' | tr -d '\r')"
    desktop="$(cygpath -u "$desktop_win")"
    [[ -f "$desktop/OxyCharacter.lnk" ]] || fail "installer did not create its desktop shortcut"
    [[ -f "$dest/oxycharacter.exe" && -f "$dest/oxy.exe" && -f "$dest/makehuman.oxyb" ]] \
      || fail "installer did not lay down the editor, CLI and bundle"
    [[ ! -f "$dest/portable" ]] || fail "the installed copy must not carry the portable marker"
    verify_windows_subsystems "$dest"
    info_from "$dest/oxy.exe"
    start_menu="$(cygpath "$APPDATA")/Microsoft/Windows/Start Menu/Programs/OxyCharacter"
    [[ -f "$start_menu/OxyCharacter.lnk" ]] || fail "Start Menu shortcut was not created ($start_menu)"
    [[ -f "$start_menu/Uninstall OxyCharacter.lnk" ]] || fail "uninstall shortcut was not created"
    uninstaller="$(echo "$dest"/unins*.exe)"
    [[ -f "$uninstaller" ]] || fail "uninstaller was not written"
    MSYS_NO_PATHCONV=1 MSYS2_ARG_CONV_EXCL='*' \
      "$uninstaller" /VERYSILENT /NORESTART
    [[ ! -f "$dest/oxycharacter.exe" ]] || fail "uninstaller left the editor in place"
    ;;
  *)
    fail "unknown platform $PLATFORM"
    ;;
esac

echo "verify: $PLATFORM packages ok"
