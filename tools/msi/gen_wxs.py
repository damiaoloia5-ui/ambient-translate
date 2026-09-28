#!/usr/bin/env python3
"""Generate the AppFiles.wxs fragment for the Ambient Translate MSI
from the staged release directory (runtime-data/release/windows).

Emits: a nested Directory tree under INSTALLDIR (DirectoryRef), then a
ComponentGroup where every file is a Component with a stable uuid5
GUID (component identity survives rebuilds -> clean upgrades).
PDBs and .lib files are skipped.
"""
from __future__ import annotations

import sys
import uuid
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
STAGE = ROOT / "runtime-data/release/windows"
OUT = ROOT / "tools/msi/AppFiles.wxs"

NS = uuid.UUID("f7a1c2d3-4e5b-4a6c-8d7e-9f0a1b2c3d4e")
ID_SAFE = str.maketrans({".": "_", "-": "_", " ": "_", "/": "_", "\\": "_"})


def fid(rel: str) -> str:
    return "f_" + rel.translate(ID_SAFE).lower()[:70]


def main() -> int:
    if not STAGE.is_dir():
        print(f"staging missing: {STAGE}", file=sys.stderr)
        return 1

    files = [p for p in sorted(STAGE.rglob("*"))
             if p.is_file() and p.suffix.lower() not in (".pdb", ".lib")]
    dirs_set = {str(p.relative_to(STAGE).parent.as_posix()) for p in files}
    dirs_set.discard(".")
    # Add every missing ancestor so nested dirs are never orphans.
    for d in list(dirs_set):
        parts = d.split("/")
        for i in range(1, len(parts)):
            dirs_set.add("/".join(parts[:i]))
    dirs = sorted(dirs_set)
    dir_ids = {"": "INSTALLDIR", ".": "INSTALLDIR"}
    for i, rel in enumerate(d for d in dirs if d != "."):
        dir_ids[rel] = f"d{i}_{rel.translate(ID_SAFE).lower()[:40]}"

    out = ['<Wix xmlns="http://wixtoolset.org/schemas/v4/wxs">',
           "  <Fragment>",
           '    <DirectoryRef Id="INSTALLDIR">']

    def emit_dir(rel: str) -> str:
        name = rel.rsplit("/", 1)[-1]
        children = [d for d in dirs
                    if d != "." and d != rel and d.rsplit("/", 1)[0] == rel]
        inner = "".join(emit_dir(c) for c in children)
        if inner:
            return f'<Directory Id="{dir_ids[rel]}" Name="{name}">{inner}</Directory>'
        return f'<Directory Id="{dir_ids[rel]}" Name="{name}" />'

    for d in (x for x in dirs if x != "." and "/" not in x):
        out.append(f"      {emit_dir(d)}")
    out.append("    </DirectoryRef>")

    out.append('    <ComponentGroup Id="AppFiles" Directory="INSTALLDIR">')
    for p in files:
        rel = p.relative_to(STAGE).as_posix()
        parent = str(p.relative_to(STAGE).parent.as_posix())
        dir_ref = dir_ids.get(parent, "INSTALLDIR")
        g = str(uuid.uuid5(NS, rel)).upper()
        out.append(
            f'      <Component Id="{fid(rel)}" Guid="{g}" Directory="{dir_ref}">'
            f'<File Id="{fid(rel)}" Source="{STAGE / rel}" />'
            f"</Component>")
    out.append("    </ComponentGroup>")
    out.append("  </Fragment>")
    out.append("</Wix>")
    OUT.write_text("\n".join(out), encoding="utf-8")
    print(f"generated {OUT} with {len(files)} components, {len(dirs)} dirs")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
