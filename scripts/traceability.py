#!/usr/bin/env python3
"""Traceability matrix check (TASK-443).

Every F-/M-/G- requirement reference in specs.md must map to at least one
occurrence in a test file.  If specs.md does not exist (as is the case in
this greenfield repo where it has not yet been authored), the check is a
no-op-with-warning rather than a build failure.

Usage:
    python3 scripts/traceability.py [--specs <path>] [--test-roots <dir...>]

Exit codes:
    0  — all requirements covered, or specs.md absent (warning printed)
    1  — one or more requirements have no test coverage
"""

import argparse
import glob
import os
import re
import sys

# Regex for F-, M-, G- requirement identifiers.
REF_PATTERN = re.compile(r"\b([FMG]-\d+)\b")

# File patterns to search for requirement references in tests.
TEST_GLOBS = [
    "src-tauri/crates/*/tests/**/*.rs",
    "src-tauri/crates/*/src/**/*.rs",
    "src-tauri/crates/*/src/lib.rs",
    "tests/**/*.rs",
]


def extract_refs(path: str) -> set:
    """Extract all F-/M-/G- refs from a file."""
    try:
        with open(path, encoding="utf-8", errors="replace") as f:
            return set(REF_PATTERN.findall(f.read()))
    except OSError:
        return set()


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--specs", default="specs.md", help="Path to specs.md")
    args = ap.parse_args()

    specs_path = args.specs

    if not os.path.exists(specs_path):
        print(
            f"[WARN] {specs_path} not found — traceability check is a no-op.",
            flush=True,
        )
        print(
            "[WARN] This is expected for a greenfield repo.  Once a specs.md is",
            flush=True,
        )
        print(
            "[WARN] authored with F-/M-/G- identifiers, this gate will enforce coverage.",
            flush=True,
        )
        sys.exit(0)

    # ── Extract requirement refs from specs.md ────────────────────────────────
    spec_refs = extract_refs(specs_path)
    if not spec_refs:
        print(f"[INFO] {specs_path} exists but contains no F-/M-/G- refs — nothing to check.")
        sys.exit(0)

    print(f"[INFO] {len(spec_refs)} requirement ref(s) in {specs_path}:", flush=True)
    for ref in sorted(spec_refs)[:20]:
        print(f"       {ref}")
    if len(spec_refs) > 20:
        print(f"       … and {len(spec_refs) - 20} more")

    # ── Collect all refs mentioned in test/source files ───────────────────────
    test_refs: set = set()
    for pattern in TEST_GLOBS:
        for path in glob.glob(pattern, recursive=True):
            test_refs |= extract_refs(path)

    print(f"[INFO] {len(test_refs)} unique ref(s) found in test/source files.", flush=True)

    # ── Gap analysis ──────────────────────────────────────────────────────────
    missing = spec_refs - test_refs
    if missing:
        print(
            f"\n[ERROR] {len(missing)} requirement(s) in {specs_path} have no test coverage:",
            flush=True,
        )
        for ref in sorted(missing):
            print(f"        {ref}")
        print("\n[ERROR] Add a test that references each missing ID, then re-run.", flush=True)
        sys.exit(1)

    print(f"\n[OK] All {len(spec_refs)} requirement(s) are covered by tests. ✓", flush=True)
    sys.exit(0)


if __name__ == "__main__":
    main()
