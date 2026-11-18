#!/usr/bin/env bash
# Checks the dynamic libraries of the standalone quire-cli for Linux (PKG-01, TD-38): the binary
# may need only the base system (libc and friends), never WebKitGTK, GTK or anything else, and
# no glibc symbol newer than the given version. Reads the ELF header only (readelf), so it never
# runs the binary.
#
#   scripts/check-cli-libs.sh <binary> [max glibc version, e.g. 2.35]
set -euo pipefail
bin=${1:?usage: check-cli-libs.sh <binary> [max glibc]}
max_glibc=${2:-}
allowed=(libc.so.6 libm.so.6 libgcc_s.so.1 libpthread.so.0 libdl.so.2 librt.so.1 ld-linux-x86-64.so.2)

needed=$(readelf -d "$bin" | sed -n 's/.*(NEEDED).*\[\(.*\)\]/\1/p')
bad=0
for lib in $needed; do
  ok=0
  for a in "${allowed[@]}"; do [[ "$lib" == "$a" ]] && ok=1; done
  if [[ $ok == 1 ]]; then echo "ok      $lib"; else echo "REFUSED $lib"; bad=1; fi
done
newest=$(readelf -V "$bin" | grep -o 'GLIBC_[0-9.]*' | sed 's/GLIBC_//' | sort -uV | tail -1)
echo "newest glibc symbol: ${newest:-none}"
if [[ -n "$max_glibc" && -n "$newest" ]] && [[ "$(printf '%s\n%s\n' "$newest" "$max_glibc" | sort -V | tail -1)" != "$max_glibc" ]]; then
  echo "REFUSED glibc $newest is newer than $max_glibc"
  bad=1
fi
if [[ $bad == 1 ]]; then
  echo "check-cli-libs: $bin needs libraries outside the closed list" >&2
  exit 1
fi
echo "check-cli-libs: $bin needs only the base system"
