#!/usr/bin/env python3
"""Dependency direction check (docs/03 architecture rules).

core crates must not depend on platform apps / engines / adapters /
renderers; bindings depend only on core crates. Violations fail the
gate with exit 1.
"""
from __future__ import annotations

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]

FORBIDDEN_FOR_CORE = re.compile(r"(apps/|extensions/|engines/|adapters/|renderers/|runtime/)")


def parse_deps(cargo_toml: Path) -> list[str]:
    text = cargo_toml.read_text(encoding="utf-8")
    deps: list[str] = []
    in_section = False
    for line in text.splitlines():
        stripped = line.strip()
        if stripped.startswith("[dependencies]"):
            in_section = True
            continue
        if stripped.startswith("["):
            in_section = in_section and False
            continue
        if in_section and "=" in stripped:
            name = stripped.split("=", 1)[0].strip()
            if name:
                deps.append(name)
    return deps


def main() -> int:
    workspace = [
        ("core/translation-core", True),
        ("core/bindings/wasm", False),
        ("core/bindings/cabi", False),
        ("core/bindings/uniffi", False),
    ]
    violations: list[str] = []
    for rel, is_core in workspace:
        manifest = ROOT / rel / "Cargo.toml"
        if not manifest.exists():
            continue
        for dep in parse_deps(manifest):
            if is_core and FORBIDDEN_FOR_CORE.search(dep + "/"):
                violations.append(f"{rel} depends on forbidden crate {dep}")
            if not is_core and dep not in (
                "translation-core",
                "serde",
                "serde_json",
                "uniffi",
                "thiserror",
            ):
                violations.append(f"{rel} has unexpected dependency {dep}")
    if violations:
        for v in violations:
            print(f"VIOLATION: {v}", file=sys.stderr)
        return 1
    print("dependency direction: OK (core clean, bindings minimal)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
