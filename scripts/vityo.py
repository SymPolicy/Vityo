#!/usr/bin/env python3
"""Stage-oriented local and CI delivery path for the Rust GPUI Vityo desktop client."""

from __future__ import annotations

import argparse
import os
import platform
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
APP_MANIFEST = Path("products/vityo_app/Cargo.toml")
AGENT_MANIFEST = Path("products/vityo_coding_agent/Cargo.toml")
ACP_SCHEMA = Path("packages/vityo_agent_protocol/schema/acp-v1.schema.json")


def run(command: list[str], cwd: Path = ROOT) -> int:
    print(f"[vityo] {' '.join(command)}", flush=True)
    return subprocess.run(command, cwd=cwd, check=False).returncode


def python_script(script: str, *args: str) -> list[str]:
    return [sys.executable, str(ROOT / "scripts" / script), *args]


def cargo(*args: str) -> list[str]:
    return ["cargo", *args]


def require_file(path: Path) -> int:
    if (ROOT / path).is_file():
        return 0
    print(f"[vityo] missing required file: {path}", file=sys.stderr)
    return 1


def privacy() -> int:
    commands = [
        python_script("vityo_privacy.py", "--report", "build/evidence/privacy.json"),
        python_script("secret-scan.py"),
        python_script("check_security_baseline.py"),
    ]
    for command in commands:
        if (ROOT / "scripts" / command[1]).is_file() or command[1].startswith(str(ROOT)):
            code = run(command)
            if code:
                return code
    return 0


def architecture() -> int:
    for command in (
        python_script("check_product_line_boundaries.py"),
        python_script("check_architecture_boundaries.py"),
        python_script("check_security_baseline.py"),
    ):
        code = run(command)
        if code:
            return code
    return require_file(ACP_SCHEMA)


def test() -> int:
    for command in (
        cargo("test", "--manifest-path", str(ROOT / APP_MANIFEST), "--workspace"),
        cargo("test", "--manifest-path", str(ROOT / AGENT_MANIFEST)),
    ):
        code = run(command)
        if code:
            return code
    return 0


def coverage() -> int:
    llvm_cov = shutil.which("cargo-llvm-cov")
    if llvm_cov is None:
        print("[vityo] coverage requires cargo-llvm-cov; install the pinned coverage toolchain first", file=sys.stderr)
        return 2
    return run(cargo("llvm-cov", "--manifest-path", str(ROOT / APP_MANIFEST), "--workspace"))


def build(platform_name: str) -> int:
    for command in (
        cargo("build", "--release", "--manifest-path", str(ROOT / APP_MANIFEST), "--bin", "vityo"),
        cargo("build", "--release", "--manifest-path", str(ROOT / AGENT_MANIFEST), "--bin", "vityo-coding-agent"),
    ):
        code = run(command)
        if code:
            return code
    if platform_name == "macos":
        return run(["bash", str(ROOT / "packaging/macos/build-app-bundle.sh")])
    return 0


def install(platform_name: str) -> int:
    if platform_name != "macos":
        print("[vityo] install packaging for Linux and Windows is declared but not yet implemented by the Rust cutover", file=sys.stderr)
        return 2
    bundle = ROOT / "products/vityo_app/target/release/Vityo.app"
    if not bundle.is_dir():
        print("[vityo] Vityo.app does not exist; run the build stage first", file=sys.stderr)
        return 2
    destination = Path.home() / "Applications" / "Vityo.app"
    destination.parent.mkdir(parents=True, exist_ok=True)
    if destination.exists():
        shutil.rmtree(destination)
    shutil.copytree(bundle, destination, symlinks=True)
    print(f"[vityo] installed {destination}")
    return 0


def launch(platform_name: str) -> int:
    if platform_name != "macos":
        print("[vityo] launch automation is currently implemented only for the macOS bundle", file=sys.stderr)
        return 2
    bundle = Path.home() / "Applications" / "Vityo.app"
    if not bundle.is_dir():
        bundle = ROOT / "products/vityo_app/target/release/Vityo.app"
    if not bundle.is_dir():
        print("[vityo] no built Vityo.app is available", file=sys.stderr)
        return 2
    return subprocess.run(["open", str(bundle)], check=False).returncode


def deliver(platform_name: str) -> int:
    for stage in (privacy, architecture, test):
        code = stage()
        if code:
            return code
    return build(platform_name)


def host_platform() -> str:
    system = platform.system().lower()
    if system == "darwin":
        return "macos"
    if system.startswith("linux"):
        return "linux"
    if system in {"windows", "msys", "cygwin"} or os.name == "nt":
        return "windows"
    return system


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("stage", choices=("privacy", "architecture", "test", "coverage", "build", "install", "launch", "deliver"))
    parser.add_argument("--platform", choices=("linux", "windows", "macos"), default=host_platform())
    parser.add_argument("--mode", default="local", choices=("local", "ci"), help="accepted for CI compatibility; Rust stage behavior is deterministic in both modes")
    parser.add_argument("--scope", default=None, help=argparse.SUPPRESS)
    parser.add_argument("--base", default=None, help=argparse.SUPPRESS)
    parser.add_argument("--revision-range", default=None, help=argparse.SUPPRESS)
    args = parser.parse_args()
    if args.stage == "privacy":
        return privacy()
    if args.stage == "architecture":
        return architecture()
    if args.stage == "test":
        return test()
    if args.stage == "coverage":
        return coverage()
    if args.stage == "build":
        return build(args.platform)
    if args.stage == "install":
        return install(args.platform)
    if args.stage == "launch":
        return launch(args.platform)
    return deliver(args.platform)


if __name__ == "__main__":
    raise SystemExit(main())
