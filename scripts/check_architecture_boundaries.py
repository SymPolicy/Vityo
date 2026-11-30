#!/usr/bin/env python3
"""Validate Rust GPUI crate layering and permanent prototype assets."""

from __future__ import annotations

import argparse
import json
import sys
import tomllib
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[1]
APP_CRATES = REPO_ROOT / "products" / "vityo_app" / "crates"

PURE_BACKEND = {"vityo-kernel", "vityo-workspace", "vityo-agent-host", "vityo-runtime", "vityo-core"}
PURE_FORBIDDEN = {
    "gpui",
    "gpui-pre",
    "gpui_platform",
    "gpui-pre-platform",
    "vityo-theme",
    "vityo-ui",
    "vityo-editor",
    "vityo-flow",
    "vityo-workbench",
    "vityo-app",
}
DEPENDENCY_SECTIONS = ("dependencies", "dev-dependencies", "build-dependencies")


def dependency_names(manifest: dict) -> set[str]:
    names: set[str] = set()
    for section in DEPENDENCY_SECTIONS:
        value = manifest.get(section, {})
        if isinstance(value, dict):
            names.update(value)
            for dependency in value.values():
                if isinstance(dependency, dict) and isinstance(dependency.get("package"), str):
                    names.add(dependency["package"])
    target = manifest.get("target", {})
    if isinstance(target, dict):
        for target_manifest in target.values():
            if isinstance(target_manifest, dict):
                for section in DEPENDENCY_SECTIONS:
                    value = target_manifest.get(section, {})
                    if isinstance(value, dict):
                        names.update(value)
                        for dependency in value.values():
                            if isinstance(dependency, dict) and isinstance(dependency.get("package"), str):
                                names.add(dependency["package"])
    return names


def check_architecture_boundaries() -> list[str]:
    errors: list[str] = []
    if not APP_CRATES.is_dir():
        return ["missing products/vityo_app/crates"]
    manifests = sorted(APP_CRATES.glob("*/Cargo.toml"))
    if not manifests:
        errors.append("no crate manifests found under products/vityo_app/crates")
    for manifest_path in manifests:
        manifest = tomllib.loads(manifest_path.read_text(encoding="utf-8"))
        package = manifest.get("package", {})
        crate_name = package.get("name", manifest_path.parent.name)
        names = dependency_names(manifest)
        relative = manifest_path.relative_to(REPO_ROOT).as_posix()
        if crate_name in PURE_BACKEND:
            forbidden = sorted(names & PURE_FORBIDDEN)
            if forbidden:
                errors.append(f"{relative}: pure backend crate {crate_name} depends on presentation/workbench crates: {', '.join(forbidden)}")
        if crate_name == "vityo-theme":
            forbidden = sorted(names & {"vityo-core", "vityo-workbench"})
            if forbidden:
                errors.append(f"{relative}: vityo-theme has forbidden dependencies: {', '.join(forbidden)}")
        if crate_name == "vityo-ui":
            forbidden = sorted(names & {"vityo-workbench", "vityo-app"})
            if forbidden:
                errors.append(f"{relative}: vityo-ui has forbidden dependencies: {', '.join(forbidden)}")
    for prototype in (REPO_ROOT / "prototype" / "index.html", REPO_ROOT / "prototype" / "editor.html"):
        if not prototype.is_file():
            errors.append(f"missing permanent prototype asset: {prototype.relative_to(REPO_ROOT).as_posix()}")
    return errors


def print_text_report(errors: list[str]) -> int:
    if not errors:
        print("[architecture-boundaries] OK")
        return 0
    print("[architecture-boundaries] FAILED", file=sys.stderr)
    for error in sorted(errors):
        print(f"  - {error}", file=sys.stderr)
    return 1


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Check Vityo Rust GPUI architecture boundaries.")
    parser.add_argument("--json", action="store_true", help="Emit JSON instead of text.")
    args = parser.parse_args(argv)
    errors = check_architecture_boundaries()
    if args.json:
        print(json.dumps({"ok": not errors, "errors": sorted(errors)}, indent=2, sort_keys=True))
        return 0 if not errors else 1
    return print_text_report(errors)


if __name__ == "__main__":
    raise SystemExit(main())
