#!/usr/bin/env python3
"""Check the built plugin against volumes worked out here, without using SolidCraft for them.

1. Writes bin-maker/tests/*.json and runs `plugin test` on them.
2. Changes parameters in the bins that made and measures again (they must stay parametric).
3. Suppresses the lip folder, and stacks a bin on a copy of itself.
Run ./build.sh first."""
import glob, json, os, shutil, subprocess, sys
from concurrent.futures import ThreadPoolExecutor
from math import pi

os.chdir(os.path.dirname(os.path.abspath(__file__)))
CLI, TESTS, OUT = os.path.expanduser("~/.local/bin/solidcraft-cli"), "bin-maker/tests", "check-out"
D = dict(length=2, width=1, height=3, stackable=True, solid=False, wall=1.2, floor=1.25, columns=1, rows=1, magnets=False)


def area(a, b, r):
    return a * b - (4 - pi) * r * r


def slope(a, b, r, h, s=1):
    """Volume of a rounded rectangle that grows by s mm per side and mm of height (exact)."""
    f = lambda t: area(a + 2 * s * t, b + 2 * s * t, r + s * t)
    return h / 6 * (f(0) + 4 * f(h / 2) + f(h))


def expected(**k):
    p = {**D, **k}
    l, w, t, wall = p["length"], p["width"], 7 * p["height"], p["wall"]
    x, y = 42 * l - .5, 42 * w - .5
    v = area(x, y, 3.75) * (t - 4.75)
    v += l * w * (slope(35.6, 35.6, .8, .8) + area(37.2, 37.2, 1.6) * 1.8 + slope(37.2, 37.2, 1.6, 2.15))
    v -= l * w * 4 * pi * 3.25 ** 2 * 2.4 if p["magnets"] else 0
    if not p["solid"]:
        thin = p["stackable"] and wall < 2.55
        rim = t - (3.8 - wall if thin else 0)
        cx, cy = ((s - 2 * wall - (n - 1) * wall) / n for s, n in ((x, p["columns"]), (y, p["rows"])))
        v -= p["columns"] * p["rows"] * area(cx, cy, 3.75 - wall) * (rim - 4.75 - p["floor"])
        if thin:
            v -= slope(x - 2 * wall, y - 2 * wall, 3.75 - wall, 2.6 - wall, -1) + area(x - 5.2, y - 5.2, 1.15) * 1.2
    if p["stackable"]:
        v += area(x, y, 3.75) * 4 - slope(x - 5.2, y - 5.2, 1.15, .7) - area(x - 3.8, y - 3.8, 1.85) * 1.8
        v -= slope(x - 3.8, y - 3.8, 1.85, 1.5)
    return v, [x, y, t + (4 if p["stackable"] else 0)]


CASES = {
    "default": {},
    "1x1x2-lowest": dict(length=1, height=2),
    "not-stackable": dict(stackable=False),
    "4x3x6-dividers-magnets": dict(length=4, width=3, height=6, columns=3, rows=2, magnets=True),
    "3x2x5-dividers-not-stackable": dict(length=3, width=2, height=5, columns=4, rows=2, wall=1.6, floor=2.25, stackable=False),
    "2x2x4-wall-2.6": dict(width=2, height=4, wall=2.6, columns=2),
    "2x2x4-wall-3": dict(width=2, height=4, wall=3, rows=2),
    "2x2x3-solid": dict(width=2, solid=True, magnets=True),
    "2x1x3-solid-not-stackable": dict(solid=True, stackable=False),
    "10x6x6-large": dict(length=10, width=6, height=6, columns=5, rows=3),
}
ERRORS = {
    "error-too-many-columns": (dict(length=1, columns=9), "compartments fit"),
    "error-floor-too-thick": (dict(height=2, floor=9), "no room inside"),
}
# case, parameters changed afterwards, the same bin as plugin inputs
SWEEP = [
    ("default", dict(Length=1), dict(length=1)),
    ("default", dict(Length=6, Width=4, Height=8), dict(length=6, width=4, height=8)),
    ("default", dict(Wall="2.4 mm", Floor="3 mm"), dict(wall=2.4, floor=3)),
    ("default", dict(Wall="0.8 mm", Columns=2, Rows=2), dict(wall=.8, columns=2, rows=2)),
    ("1x1x2-lowest", dict(Length=3, Width=2, Height=4), dict(length=3, width=2, height=4)),
    ("not-stackable", dict(Length=5, Width=2, Columns=4), dict(length=5, width=2, columns=4, stackable=False)),
    ("4x3x6-dividers-magnets", dict(Length=1, Width=1, Columns=1, Rows=1), dict(length=1, height=6, magnets=True)),
    ("4x3x6-dividers-magnets", dict(Length=5, Columns=6), dict(length=5, width=3, height=6, columns=6, rows=2, magnets=True)),
    ("2x2x4-wall-2.6", dict(Length=4, Wall="3 mm"), dict(length=4, width=2, height=4, wall=3, columns=2)),
    ("2x2x3-solid", dict(Length=1, Height=5), dict(length=1, width=2, height=5, solid=True, magnets=True)),
]


def cli(*args, stdin=None):
    r = subprocess.run([CLI, *args], capture_output=True, text=True, input=stdin, timeout=120)
    if r.returncode:
        raise RuntimeError((r.stderr or r.stdout).strip()[-600:])
    return r.stdout


def verdict(name, body, want, size, x=0):
    b = body["bbox"]
    box = [x + .25, .25, 0, x + .25 + size[0], .25 + size[1], size[2]]
    ok = body["closed"] and abs(body["volume_mm3"] / want - 1) < 1e-6 and all(abs(p - q) < 1e-3 for p, q in zip(b["min"] + b["max"], box))
    return ok, f"{name}: {body['volume_mm3']:.2f} mm3, expected {want:.2f}"


def design(case):
    return next(f for f in (f"{OUT}/{case}.sc", f"{OUT}/{case}.json") if os.path.exists(f))


def script(case, *commands):
    text = json.dumps({"commands": [{"command": c, "params": p} for c, p in commands]})
    return json.loads(cli("run", "-", "--in", design(case), "--results", stdin=text))


def sweep(job):
    case, change, same = job
    m = script(case, ("parameters.change", {"changes": {f"Bin1_{k}": str(v) for k, v in change.items()}}), ("inspect.measure", {}))[-1]
    return verdict(f"{case} changed to {change}", m["bodies"][0], *expected(**same)) if len(m["bodies"]) == 1 else (False, f"{case} {change}: {len(m['bodies'])} bodies")


def suppressed(case):
    r = script(case, ("timeline.suppress", {"features": LIP[case], "suppressed": True}), ("inspect.measure", {}))
    return verdict(f"{case} with its lip suppressed", r[-1]["bodies"][0], *expected(**{**CASES[case], "stackable": False}))


def stacked(case):
    """A copy on top must not cut into the bin, and must be caught by the lip when it slides 0.6 mm."""
    z = 7 * CASES[case].get("height", 3)
    r = script(case, ("solid.move", {"bodies": ["Bin1"], "translate": [0, 0, z], "copy": True, "body_name": "Upper"}), ("inspect.interference", {}),
               ("solid.move", {"bodies": ["Upper"], "translate": [.6, 0, 0]}), ("inspect.interference", {}))
    clear, caught = r[1], r[3]
    ok = clear["checked"] == 2 and not clear["unchecked"] and clear["count"] == 0 and caught["count"] == 1
    return ok, f"{case} stacked: {clear['count']} overlaps in place, {caught['count']} when moved 0.6 mm"


def plugin_test(shard):
    """Every fifth case, in a copy of the package, so the shards run at the same time."""
    package = f"{OUT}/shard{shard}/bin-maker"
    shutil.copytree("bin-maker", package)
    for i, f in enumerate(sorted(glob.glob(f"{package}/tests/*.json"))):
        if i % 5 != shard:
            os.remove(f)
    return subprocess.run([CLI, "plugin", "test", package, "--require-cases", "--out", OUT], capture_output=True, text=True, timeout=300)


def main():
    for f in glob.glob(f"{TESTS}/*.json"):
        os.remove(f)
    for name, k in CASES.items():
        v, size = expected(**k)
        case = {"entry": "bin", "params": {**D, **k}, "expect": {
            "reply": {"result": {"body": "Bin1", "size_mm": size}},
            "model": {"body_count": 1, "total": {"volume_mm3": v}}}}
        json.dump(case, open(f"{TESTS}/{name}.json", "w"), indent=1)
    for name, (k, message) in ERRORS.items():
        json.dump({"entry": "bin", "params": {**D, **k}, "expect": {"error": "invalid_input", "message": message}}, open(f"{TESTS}/{name}.json", "w"), indent=1)
    if os.path.exists(f"{TESTS}/one-bin.sc"):
        one, two = expected()[0], expected(length=1, stackable=False)[0]
        json.dump({"entry": "bin", "design": "one-bin.sc", "params": {**D, "length": 1, "stackable": False}, "expect": {
            "reply": {"result": {"body": "Bin2"}}, "model": {"body_count": 2, "total": {"volume_mm3": one + two}}}}, open(f"{TESTS}/second-bin.json", "w"), indent=1)

    shutil.rmtree(OUT, ignore_errors=True)
    os.makedirs(OUT)
    with ThreadPoolExecutor(5) as pool:
        runs = list(pool.map(plugin_test, range(5)))
    print("".join(r.stdout + r.stderr for r in runs))
    failed = any(r.returncode for r in runs)

    jobs = [(sweep, j) for j in SWEEP] + [(suppressed, c) for c in LIP] + [(stacked, c) for c in ("default", "4x3x6-dividers-magnets", "2x2x3-solid")]
    def attempt(job):
        try:
            return job[0](job[1])
        except Exception as e:
            return False, f"{job[0].__name__} {job[1]}: {e}"
    with ThreadPoolExecutor(6) as pool:
        for ok, line in pool.map(attempt, jobs):
            print("pass " if ok else "FAIL ", line)
            failed |= not ok
    sys.exit(failed)


HIGH = [f"Bin1 lip {n}" for n in ("block", "lower slope", "straight", "upper slope")]
LOW = [f"Bin1 lip {n}" for n in ("slope below", "opening")]
LIP = {"default": HIGH + LOW, "2x2x4-wall-3": HIGH, "2x2x3-solid": HIGH}

if __name__ == "__main__":
    main()
