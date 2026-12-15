#!/usr/bin/env python3
"""Median, p95 and max of each step of the save round of the checkbox test, over many runs."""
import collections, pathlib, statistics as st, sys
steps = collections.defaultdict(list); order = []
def add(k, v):
    if k not in steps: order.append(k)
    steps[k].append(v)
runs = 0
for f in sorted(pathlib.Path(sys.argv[1]).glob(sys.argv[2])):
    rows = []
    for l in f.read_text(errors="replace").splitlines():
        c = l.split("\t")
        if len(c) == 5: rows.append((int(c[0]), c[1], c[2], float(c[3]), c[4]))
    tot = [x for x in rows if x[2] == "test.save.total"]
    tog = [x for x in rows if x[2] == "test.toggle.total"]
    if not tot: print("no result in", f.name); continue
    runs += 1
    end, tid = tot[0][0], tot[0][1]
    total = float(tot[0][4]) * 1e3; begin = end - total * 1000
    add("toggle total", float(tog[0][4]) * 1e3)
    add("save total", total)
    for k in ("command", "wait_scan", "list_projects"):
        add("save: " + k, [x for x in rows if x[2] == "test.save." + k and x[1] == tid][0][3])
    for k in ("save.fsync", "save.rename"):
        v = [x[3] for x in rows if x[2] == k and begin <= x[0] <= end and x[0] - x[3]*1000 >= begin - 500]
        if v and "iso" in sys.argv[2]: add("  " + k, sum(v))
    window = [x for x in rows if x[2] == "round" and "checkbox.sqlite" in x[4] and begin <= x[0] <= end + 2000]
    # Every round that ended in the window and the last toggle round that may have been running.
    add("rounds in the save window", len(window))
    add("git calls in the save window", sum(1 for x in rows if x[2] == "git" and x[1] in {w[1] for w in window} and begin <= x[0] <= end))
    rd = [x for x in rows if x[2] == "round" and "checkbox.sqlite" in x[4] and x[0] <= end + 2000][-1]
    add("round (worker thread)", rd[3])
    mine = [x for x in rows if x[1] == rd[1] and rd[0] - rd[3]*1000 - 500 <= x[0] - x[3]*1000 and x[0] <= rd[0]]
    for k in ("round.run_scan", "scan.walk", "scan.write", "round.user_state", "round.lint", "round.triage", "round.watcher"):
        add("  " + k, sum(x[3] for x in mine if x[2] == k))
    g = [x for x in mine if x[2] == "git"]
    add("git calls", len(g)); add("git time", sum(x[3] for x in g)); add("git ms per call", sum(x[3] for x in g)/max(1,len(g)))
print(f"{sys.argv[3]}: {runs} runs, over 1 s: save {sum(v > 1000 for v in steps['save total'])}, toggle {sum(v > 1000 for v in steps['toggle total'])}")
by = collections.Counter(int(x) for x in steps["rounds in the save window"])
for n in sorted(by):
    v = [t for t, r in zip(steps["save total"], steps["rounds in the save window"]) if r == n]
    print(f"rounds={n}: {by[n]} runs, save total median {st.median(v):.0f} ms, max {max(v):.0f} ms, over 1 s {sum(t > 1000 for t in v)}")
print(f"| step | median | p95 | max |\n|---|---|---|---|")
for k in order:
    v = sorted(steps[k]); print(f"| {k} | {st.median(v):.1f} | {v[min(len(v)-1, int(len(v)*.95))]:.1f} | {v[-1]:.1f} |")
