#!/usr/bin/env bash
# §7.2 A-4, TEC-07 (d): the app's operations make zero network attempts (AGENTS.md: no
# telemetry, no network except opening an external link the user asked for). Linux only.
#
#   scripts/check-no-network.sh              the default suite (below), from the repo root
#   scripts/check-no-network.sh -- CMD...    one command, observed the same way
#
# Each operation runs in a network namespace of its own, with only a loopback interface that is
# down (`unshare --net`, user namespace mapped to the current user, so no extra privilege),
# under `strace -f` on connect, sendto, sendmsg and sendmmsg. Any attempt to reach an
# AF_INET/AF_INET6 address (loopback included, so a DNS query to a local stub counts) or the
# systemd-resolved socket fails the check, even if the attempt itself failed: the point is
# zero attempts, not "it worked offline". The operation must also exit 0.
# The nscd socket is not counted: glibc asks it for user and group names too (Node does at
# startup), so it is not a sign of network. Without nscd, a host lookup still shows up as an
# AF_INET attempt; with nscd running, a host lookup through it would not be seen, but the
# namespace still has no route out.
#
# Default suite (nothing here may touch the network; builds run first and offline):
#   1. cargo test --workspace --frozen: scan, index, triage, lint, state, watcher, history,
#      HTML export view and the desktop commands, on fixtures from scripts/make-fixtures.sh;
#   2. quire-cli lint on a fixture workspace (text and json);
#   3. quire-cli status on it (text and json, the list and one spec), and a quire-cli mcp
#      session over stdin with both tools and an error, up to the end of the input (SKI-56);
#   4. vitest in apps/desktop: the front end, the HTML export included.
# Dependencies (cargo fetch, pnpm install) are a separate, earlier step that may use the network.
#
# Not seen: syscalls issued through io_uring. The namespace still blocks them (no route out).
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d "${TMPDIR:-/tmp}/quire-no-network.XXXXXX")
trap 'rm -rf "$work"' EXIT

for tool in strace unshare; do
  command -v "$tool" > /dev/null || { echo "check-no-network: $tool is not installed" >&2; exit 2; }
done
netns=(unshare --net --map-current-user --)
if ! "${netns[@]}" true 2> "$work/unshare.err"; then
  echo "check-no-network: cannot create a network namespace: $(cat "$work/unshare.err")" >&2
  echo "  (Ubuntu 24.04 restricts unprivileged user namespaces; in CI run" >&2
  echo "   sudo sysctl -w kernel.apparmor_restrict_unprivileged_userns=0 first)" >&2
  exit 2
fi
# The namespace really has no way out: one interface, the loopback, and it is down.
ifaces=$("${netns[@]}" sh -c "tail -n +3 /proc/net/dev | cut -d: -f1 | tr -d ' '" | tr '\n' ' ')
[ "$ifaces" = "lo " ] || { echo "check-no-network: namespace has interfaces: $ifaces" >&2; exit 2; }

failed=0
# observe NAME CMD...: runs CMD in the namespace under strace and checks the log.
observe() {
  local name=$1; shift
  local log="$work/strace-${name// /-}.log"
  echo "== $name: $*"
  local code=0
  strace -f -qq --seccomp-bpf -e trace=connect,sendto,sendmsg,sendmmsg -e signal=none \
    -o "$log" -- "${netns[@]}" "$@" || code=$?
  local hits
  hits=$(grep -E 'sa_family=AF_INET6?[,}]|/run/systemd/resolve/' "$log" || true)
  local calls
  calls=$(grep -cE '(connect|sendto|sendmsg|sendmmsg)\(' "$log" || true)
  if [ -n "$hits" ]; then
    echo "FAIL $name: $(wc -l <<< "$hits") network attempt(s):"
    sed -E 's/^/    /' <<< "$hits" | sort -u | head -20
    failed=1
  else
    echo "ok   $name: zero network attempts ($calls local socket calls observed)"
  fi
  if [ "$code" -ne 0 ]; then
    echo "FAIL $name: exited $code"
    failed=1
  fi
}

if [ "${1:-}" = "--" ]; then
  shift
  [ $# -gt 0 ] || { echo "usage: check-no-network.sh [-- CMD...]" >&2; exit 2; }
  observe command "$@"
else
  [ $# -eq 0 ] || { echo "usage: check-no-network.sh [-- CMD...]" >&2; exit 2; }
  cd "$root"
  # Preparation, outside the namespace and unobserved, offline (--frozen).
  cargo build --frozen -p quire-cli
  cli="${CARGO_TARGET_DIR:-$root/target}/debug/quire-cli"
  cargo test --workspace --frozen --no-run
  scripts/make-fixtures.sh "$work/fixtures" > /dev/null
  export QUIRE_CONFIG="$work/no-config.toml"

  observe "cargo test" cargo test --workspace --frozen --no-fail-fast
  observe "quire lint" sh -c 'cd "$1" && for f in text json; do
      "$2" lint --format "$f" > /dev/null; [ $? -le 1 ] || exit 1; done' \
    sh "$work/fixtures/lab/acme_lab" "$cli"
  observe "quire status" sh -c 'cd "$1" && for f in text json; do
      "$2" status --format "$f" > /dev/null || exit 1
      "$2" status --spec SPEC-11 --format "$f" > /dev/null || exit 1; done' \
    sh "$work/fixtures/lab/acme_lab" "$cli"
  # The server must answer both tools (and the unknown spec with an error) and exit 0 at EOF.
  cat > "$work/mcp-session.jsonl" << 'SESSION'
{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"check","version":"0"}}}
{"jsonrpc":"2.0","method":"notifications/initialized"}
{"jsonrpc":"2.0","id":2,"method":"tools/list"}
{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"quire_status","arguments":{"spec":"SPEC-11"}}}
{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"quire_lint","arguments":{}}}
{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"quire_status","arguments":{"spec":"NOPE-1"}}}
SESSION
  observe "quire mcp" sh -c '"$2" mcp "$1" < "$3" > "$4" &&
      [ "$(wc -l < "$4")" -eq 5 ] && [ "$(grep -c "\"isError\":true" "$4")" -eq 1 ]' \
    sh "$work/fixtures/lab/acme_lab" "$cli" "$work/mcp-session.jsonl" "$work/mcp-answers.jsonl"
  observe "vitest" sh -c 'cd apps/desktop && exec ./node_modules/.bin/vitest run'
fi

if [ "$failed" -ne 0 ]; then
  echo "check-no-network: network attempts or failures above" >&2
  exit 1
fi
echo "check-no-network: zero network attempts"
