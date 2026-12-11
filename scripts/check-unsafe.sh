#!/usr/bin/env bash
# TD-07 (v0.4 design): `unsafe` only in crates/quire-win-acl/src/, the Win32 calls that make
# the local state private on Windows (USR-04). Anything else needs a new TD. The compiler is the
# guarantee (the workspace lints `forbid` it in every other crate); this is a backstop.
#
#   scripts/check-unsafe.sh        (from anywhere inside the repository)
#
# Every tracked `*.rs` file (git ls-files) outside crates/quire-win-acl/src/ is searched for an
# `unsafe` block, function, impl, trait, extern block or attribute (`unsafe {`, `unsafe fn`,
# `unsafe impl`, `unsafe trait`, `unsafe extern`, `#[unsafe(...)]`, or `unsafe` ending a line),
# and for a lint level that lets it back in (`unsafe_code` inside `allow(`, `expect(` or
# `warn(`). Lines that are only a `//` comment are skipped; the word in a string or after code on
# the same line still counts, on purpose (a false alarm is cheaper than a miss). Every
# `Cargo.toml` that sets `unsafe_code` must set it to "deny" or "forbid", the workspace one to
# "forbid", and every package but crates/quire-win-acl must take the workspace lints.
#
# Exit codes: 0 nothing outside the exception, 1 offenders found (listed as file:line), 2 usage.
set -euo pipefail

if [ $# -gt 0 ]; then
  sed -n '2,17p' "$0" | sed 's/^# \{0,1\}//'
  case $1 in -h | --help) exit 0 ;; *) exit 2 ;; esac
fi

cd "$(git rev-parse --show-toplevel)"

allowed='crates/quire-win-acl/src/'
allowed_manifest='crates/quire-win-acl/Cargo.toml'
use_re='(^|[^[:alnum:]_])unsafe[[:space:]]*($|\{|\(|(fn|impl|trait|extern)([^[:alnum:]_]|$))'
lint_re='(allow|expect|warn)[[:space:]]*\(([^)]*[^[:alnum:]_])?unsafe_code([^[:alnum:]_]|$)'
comment_re='^[[:space:]]*//'

found=0
checked=0
while IFS= read -r -d '' file; do
  checked=$((checked + 1))
  [[ $file == "$allowed"* ]] && continue
  while IFS= read -r hit; do
    line=${hit#*:}
    [[ $line =~ $comment_re ]] && continue
    echo "$file:$hit"
    found=$((found + 1))
  done < <(grep -nE -e "$use_re" -e "$lint_re" -- "$file" || true)
done < <(git ls-files -z -- '*.rs')

while IFS= read -r -d '' manifest; do
  while IFS= read -r hit; do
    line=${hit#*:}
    [[ $line =~ ^[[:space:]]*# ]] && continue
    if ! [[ $line =~ unsafe_code[[:space:]]*=[[:space:]]*\"(deny|forbid)\" ]]; then
      echo "$manifest:$hit"
      found=$((found + 1))
    fi
  done < <(grep -nE 'unsafe_code' -- "$manifest" || true)
  if [ "$manifest" = Cargo.toml ]; then
    if ! grep -qE '^[[:space:]]*unsafe_code[[:space:]]*=[[:space:]]*"forbid"' Cargo.toml; then
      echo "Cargo.toml: the workspace lints must set unsafe_code = \"forbid\""
      found=$((found + 1))
    fi
  elif [ "$manifest" != "$allowed_manifest" ] && grep -q '^\[package\]' -- "$manifest"; then
    # `[lints]` followed (after blank or comment lines) by `workspace = true`.
    if ! awk '/^\[/ { in_lints = ($0 == "[lints]") } in_lints && /^[[:space:]]*workspace[[:space:]]*=[[:space:]]*true/ { ok = 1 } END { exit !ok }' "$manifest"; then
      echo "$manifest: does not take the workspace lints ([lints] workspace = true)"
      found=$((found + 1))
    fi
  fi
done < <(git ls-files -z -- 'Cargo.toml' '*/Cargo.toml')

if [ "$found" -gt 0 ]; then
  echo "check-unsafe: $found use(s) of unsafe outside $allowed (TD-07 of the v0.4 design;" \
    "a new exception needs a new TD)" >&2
  exit 1
fi
echo "check-unsafe: $checked Rust files, unsafe only in $allowed"
