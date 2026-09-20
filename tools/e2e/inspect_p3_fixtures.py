#!/usr/bin/env python3
"""Inspect P3 fixtures: print each fixture's body text and inline scripts."""
import re
from pathlib import Path

PAGES = Path(r"D:\AIProjects\ambient-translate\tests\fixtures\web\pages")
for f in sorted(PAGES.glob("*.html")):
    html = f.read_text(encoding="utf-8")
    body = re.search(r"<body>(.*)</body>", html, re.S)
    scripts = re.findall(r"<script>(.*?)</script>", html, re.S)
    print(f"=== {f.stem} ===")
    if body:
        text = re.sub(r"<style>.*?</style>", "", body.group(1), flags=re.S)
        print(text.strip()[:600])
    for s in scripts:
        print(f"[script] {s.strip()[:400]}")
    print()
