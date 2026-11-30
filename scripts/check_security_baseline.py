#!/usr/bin/env python3
from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[1]

REQUIRED_SECURITY_FILES = (
    Path("products/vityo_app/crates/vityo-agent-host/src/acp.rs"),
    Path("products/vityo_app/crates/vityo-agent-host/src/lib.rs"),
    Path("products/vityo_app/crates/vityo-core/src/config.rs"),
    Path("products/vityo_app/crates/vityo-core/src/agent.rs"),
    Path("products/vityo_app/crates/vityo-core/src/toolchain.rs"),
    Path("products/vityo_app/crates/vityo-core/src/workspace.rs"),
    Path("products/vityo_app/crates/vityo-workspace/src/lib.rs"),
    Path("products/vityo_app/crates/vityo-runtime/src/lib.rs"),
    Path("packages/vityo_agent_protocol/schema/acp-v1.schema.json"),
)

CRITICAL_SOURCE_GLOBS = tuple(path.as_posix() for path in REQUIRED_SECURITY_FILES)

FORBIDDEN_PATTERNS = (
    (re.compile(r"Authorization\s*[:=]\s*[\"'](?:Bearer|Basic)\s+[A-Za-z0-9._~+/=-]{8,}[\"']", re.IGNORECASE), "authorization header contains a literal token"),
    (re.compile(r"\bsk-[A-Za-z0-9_-]{12,}\b"), "API key-like literal is not allowed"),
    (re.compile(r"Command::new\(\s*[\"'](?:sh|cmd)(?:\.exe)?[\"']\s*\)"), "security-critical process execution must not use a shell wrapper"),
)


def relative(path: Path) -> str:
    try:
        return path.relative_to(REPO_ROOT).as_posix()
    except ValueError:
        return path.as_posix()


def critical_files() -> list[Path]:
    files: set[Path] = set()
    for glob in CRITICAL_SOURCE_GLOBS:
        files.update(REPO_ROOT.glob(glob))
    return sorted(path for path in files if path.is_file())


def production_text(text: str) -> str:
    marker = text.find("#[cfg(test)]")
    return text if marker < 0 else text[:marker]


def check_required_files() -> list[str]:
    return [
        f"missing required security file: {path.as_posix()}"
        for path in REQUIRED_SECURITY_FILES
        if not (REPO_ROOT / path).is_file()
    ]


def check_forbidden_patterns() -> list[str]:
    errors: list[str] = []
    for path in critical_files():
        text = path.read_text(encoding="utf-8")
        scanned = production_text(text) if path.suffix == ".rs" else text
        for pattern, message in FORBIDDEN_PATTERNS:
            for match in pattern.finditer(scanned):
                line = scanned.count("\n", 0, match.start()) + 1
                errors.append(f"{relative(path)}:{line}: {message}")
    return errors


def check_security_baseline() -> list[str]:
    errors: list[str] = []
    errors.extend(check_required_files())
    errors.extend(check_forbidden_patterns())
    return errors


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Check Vityo security baseline gates.")
    parser.add_argument("--json", action="store_true", help="Emit JSON.")
    args = parser.parse_args(argv)
    errors = check_security_baseline()
    if args.json:
        print(json.dumps({"ok": not errors, "errors": errors}, indent=2, sort_keys=True))
    elif errors:
        print("[security-baseline] FAILED", file=sys.stderr)
        for error in errors:
            print(f"  - {error}", file=sys.stderr)
    else:
        print("[security-baseline] OK")
    return 0 if not errors else 1


if __name__ == "__main__":
    raise SystemExit(main())
