#!/usr/bin/env python3
from __future__ import annotations

import importlib.util
import io
import sys
import tempfile
import unittest
from contextlib import redirect_stderr
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[1]
ARCHITECTURE_GATE_PATH = REPO_ROOT / "scripts" / "check_architecture_boundaries.py"


def load_module():
    spec = importlib.util.spec_from_file_location("check_architecture_boundaries", ARCHITECTURE_GATE_PATH)
    if spec is None or spec.loader is None:
        raise RuntimeError(f"Unable to load {ARCHITECTURE_GATE_PATH}")
    module = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = module
    spec.loader.exec_module(module)
    return module


def write_manifest(path: Path, crate_name: str, dependency_block: str = "") -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(
        f'[package]\nname = "{crate_name}"\nversion = "0.1.0"\nedition = "2024"\n\n{dependency_block}',
        encoding="utf-8",
    )


class ArchitectureBoundaryGateTest(unittest.TestCase):
    def setUp(self) -> None:
        self.gate = load_module()

    def test_current_tree_satisfies_architecture_boundaries(self) -> None:
        self.assertEqual(self.gate.check_architecture_boundaries(), [])

    def test_pure_backend_rejects_presentation_dependency(self) -> None:
        with tempfile.TemporaryDirectory(prefix="rust-arch-boundary-") as tmp_name:
            tmp_root = Path(tmp_name)
            crates = tmp_root / "products" / "vityo_app" / "crates"
            write_manifest(
                crates / "vityo-core" / "Cargo.toml",
                "vityo-core",
                '[dependencies]\ngpui = "0.1.0"\n',
            )
            original_root, original_crates = self.gate.REPO_ROOT, self.gate.APP_CRATES
            try:
                self.gate.REPO_ROOT = tmp_root
                self.gate.APP_CRATES = crates
                errors = self.gate.check_architecture_boundaries()
            finally:
                self.gate.REPO_ROOT = original_root
                self.gate.APP_CRATES = original_crates

        self.assertTrue(any("pure backend crate vityo-core" in error for error in errors), errors)

    def test_ui_rejects_workbench_dependency(self) -> None:
        with tempfile.TemporaryDirectory(prefix="rust-arch-boundary-") as tmp_name:
            tmp_root = Path(tmp_name)
            crates = tmp_root / "products" / "vityo_app" / "crates"
            write_manifest(
                crates / "vityo-ui" / "Cargo.toml",
                "vityo-ui",
                '[dependencies]\nvityo-workbench = { path = "../vityo-workbench" }\n',
            )
            original_root, original_crates = self.gate.REPO_ROOT, self.gate.APP_CRATES
            try:
                self.gate.REPO_ROOT = tmp_root
                self.gate.APP_CRATES = crates
                errors = self.gate.check_architecture_boundaries()
            finally:
                self.gate.REPO_ROOT = original_root
                self.gate.APP_CRATES = original_crates

        self.assertTrue(any("vityo-ui has forbidden dependencies" in error for error in errors), errors)

    def test_text_report_failure_returns_nonzero(self) -> None:
        stderr = io.StringIO()
        with redirect_stderr(stderr):
            code = self.gate.print_text_report(["sample crate violation"])
        self.assertEqual(code, 1)
        self.assertIn("[architecture-boundaries] FAILED", stderr.getvalue())


if __name__ == "__main__":
    unittest.main()
