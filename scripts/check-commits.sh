#!/usr/bin/env bash
# TEC-05: every commit in a range follows Conventional Commits and carries no Co-Authored-By
# trailer (AGENTS.md).
#
#   scripts/check-commits.sh [RANGE]      (default: origin/main..HEAD)
#
# A commit with one parent needs a subject `type(scope)!: subject`, with the scope and the `!`
# optional and type one of feat, fix, docs, style, refactor, perf, test, build, ci, chore,
# revert. A merge commit may also be named `merge: ...` or keep git's default `Merge ...`.
# No commit, merge or not, may have a `Co-Authored-By:` line.
#
# Exit codes: 0 all commits pass, 1 at least one offender (listed), 2 bad range or usage.
set -euo pipefail

if [ $# -gt 1 ] || [ "${1:-}" = "-h" ] || [ "${1:-}" = "--help" ]; then
  sed -n '2,12p' "$0" | sed 's/^# \{0,1\}//'
  [ $# -gt 1 ] && exit 2
  exit 0
fi

range=${1:-origin/main..HEAD}

if ! git rev-list --count "$range" -- > /dev/null 2>&1; then
  echo "check-commits: cannot read the range '$range' (is the history fetched? fetch-depth: 0)" >&2
  exit 2
fi

types='feat|fix|docs|style|refactor|perf|test|build|ci|chore|revert'
conventional="^($types)(\\([^()]+\\))?!?: [^[:space:]]"
merge_name='^(merge: [^[:space:]]|Merge )'
coauthor='(^|'$'\n'')[[:space:]]*[Cc][Oo]-[Aa][Uu][Tt][Hh][Oo][Rr][Ee][Dd]-[Bb][Yy]:'

total=0
bad=0
# One record per commit: short hash, parents, subject and full message, split by US and RS.
while IFS=$'\x1f' read -r -d $'\x1e' sha parents subject body; do
  sha=${sha#$'\n'}
  total=$((total + 1))
  reasons=()
  read -ra parent_list <<< "$parents"
  if [ ${#parent_list[@]} -gt 1 ]; then
    if ! [[ $subject =~ $conventional || $subject =~ $merge_name ]]; then
      reasons+=("merge subject is neither Conventional Commits, 'merge: ...' nor 'Merge ...'")
    fi
  elif ! [[ $subject =~ $conventional ]]; then
    reasons+=("subject is not 'type(scope)!: subject' with type in $types")
  fi
  if [[ $body =~ $coauthor ]]; then
    reasons+=("has a Co-Authored-By trailer")
  fi
  if [ ${#reasons[@]} -gt 0 ]; then
    bad=$((bad + 1))
    echo "$sha $subject"
    printf '    %s\n' "${reasons[@]}"
  fi
done < <(git log --reverse --format='%h%x1f%P%x1f%s%x1f%B%x1e' "$range" --)

if [ "$bad" -gt 0 ]; then
  echo "check-commits: $bad of $total commits in $range do not follow TEC-05" >&2
  exit 1
fi
echo "check-commits: $total commits in $range follow TEC-05"
