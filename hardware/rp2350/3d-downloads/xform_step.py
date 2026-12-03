#!/usr/bin/env python3
"""Rigidly transform a STEP file: new = M @ old + t (M is a 2x2 about Z, z unchanged).

Usage: xform_step.py IN OUT m00 m01 m10 m11 tx ty
"""
import re
import sys

src, dst = sys.argv[1], sys.argv[2]
m00, m01, m10, m11, tx, ty = (float(a) for a in sys.argv[3:9])
text = open(src, errors="ignore").read()

num = r"[-+0-9.eE]+"
pat = re.compile(r"(CARTESIAN_POINT|DIRECTION)\s*\(\s*'([^']*)'\s*,\s*\(\s*(" + num + r")\s*,\s*(" + num + r")\s*,\s*(" + num + r")\s*\)\s*\)")


def sub(m):
    kind, name = m.group(1), m.group(2)
    x, y, z = (float(m.group(i)) for i in (3, 4, 5))
    nx = m00 * x + m01 * y
    ny = m10 * x + m11 * y
    if kind == "CARTESIAN_POINT":
        nx += tx
        ny += ty
    return f"{kind}('{name}',({nx:.9f},{ny:.9f},{z:.9f}))"


out, n = pat.subn(sub, text)
open(dst, "w").write(out)
print("rewrote", n, "points/directions")
