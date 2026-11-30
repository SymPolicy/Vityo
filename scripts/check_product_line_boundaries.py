#!/usr/bin/env python3
"""Validate permanent Vityo product dependency boundaries for the Rust GPUI architecture."""

from __future__ import annotations

import re
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
APP = ROOT / "products" / "vityo_app"
AGENT = ROOT / "products" / "vityo_coding_agent"
ACP_SCHEMA = ROOT / "packages" / "vityo_agent_protocol" / "schema" / "acp-v1.schema.json"

FORBIDDEN_APP_DEPENDENCIES = {"vityo-coding-agent", "vityo_coding_agent"}
FORBIDDEN_AGENT_DEPENDENCIES = {
    "gpui",
    "gpui-pre",
    "gpui_platform",
    "gpui-pre-platform",
    "vityo-app",
    "vityo-workbench",
    "vityo-ui",
    "vityo-theme",
    "vityo-editor",
    "vityo-flow",
    "vityo-core",
}
DEPENDENCY_SECTIONS = ("dependencies", "dev-dependencies", "build-dependencies")


def fail(errors: list[str], message: str) -> None:
    errors.append(message)
    print(f"ERROR: {message}", file=sys.stderr)


def load_manifest(path: Path) -> dict:
    return tomllib.loads(path.read_text(encoding="utf-8"))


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


def main() -> int:
    errors: list[str] = []
    app_manifest_path = APP / "Cargo.toml"
    agent_manifest_path = AGENT / "Cargo.toml"
    if not app_manifest_path.is_file():
        fail(errors, "missing products/vityo_app/Cargo.toml")
    if not agent_manifest_path.is_file():
        fail(errors, "missing products/vityo_coding_agent/Cargo.toml")
    if not ACP_SCHEMA.is_file():
        fail(errors, "missing normative ACP schema packages/vityo_agent_protocol/schema/acp-v1.schema.json")

    if app_manifest_path.is_file():
        manifests = sorted(APP.rglob("Cargo.toml"))
        for manifest_path in manifests:
            names = dependency_names(load_manifest(manifest_path))
            forbidden = sorted(names & FORBIDDEN_APP_DEPENDENCIES)
            if forbidden:
                fail(errors, f"{manifest_path.relative_to(ROOT)} has forbidden coding-agent dependency: {', '.join(forbidden)}")
        rust_reference = re.compile(r"\b(?:use|extern\s+crate)\s+vityo_coding_agent\b|\bvityo_coding_agent::")
        for source in sorted(APP.rglob("*.rs")):
            text = source.read_text(encoding="utf-8")
            for match in rust_reference.finditer(text):
                line = text.count("\n", 0, match.start()) + 1
                fail(errors, f"{source.relative_to(ROOT)}:{line} references vityo_coding_agent as a Rust crate")

    if agent_manifest_path.is_file():
        agent_names = dependency_names(load_manifest(agent_manifest_path))
        forbidden = sorted(agent_names & FORBIDDEN_AGENT_DEPENDENCIES)
        if forbidden:
            fail(errors, f"products/vityo_coding_agent/Cargo.toml has forbidden UI/core dependencies: {', '.join(forbidden)}")
        if "agent-client-protocol" not in agent_names:
            fail(errors, "products/vityo_coding_agent/Cargo.toml does not consume agent-client-protocol")

    if errors:
        return 1
    print("OK: Vityo product-line dependency boundaries are valid.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
