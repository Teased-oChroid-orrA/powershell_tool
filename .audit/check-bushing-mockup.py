#!/usr/bin/env python3
"""Fails when an inventory id of docs/bushing-workbench-redesign.md has no data-f="ID" in the mockup."""
import re, sys, pathlib
root = pathlib.Path(__file__).resolve().parent.parent
doc = (root / "docs/bushing-workbench-redesign.md").read_text()
html = (root / ".audit/bushing-workbench-modern-mockup-c.html").read_text()
ids = set(re.findall(r"^\| ([A-H]\d+) \|", doc, re.M))
have = set(re.findall(r'data-f="([A-H]\d+)"', html)) | set(re.findall(r"\['([A-H]\d+)','", html)) | set(re.findall(r"[:=]'([A-H]\d+)'", html))
missing = sorted(ids - have, key=lambda s: (s[0], int(s[1:])))
print(f"{len(ids)} inventory ids, {len(have & ids)} in the mockup")
if missing:
    print("MISSING:", ", ".join(missing)); sys.exit(1)
