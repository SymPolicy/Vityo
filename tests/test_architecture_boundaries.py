#!/usr/bin/env python3
from __future__ import annotations

import importlib.util
import io
import sys
import tempfile
import unittest
from contextlib import redirect_stderr
from unittest.mock import patch
from pathlib import Path


REPO_ROOT = Path(__file__).resolve().parents[1]
ARCHITECTURE_GATE_PATH = REPO_ROOT / "scripts" / "check_architecture_boundaries.py"


def load_module(name: str, path: Path):
    spec = importlib.util.spec_from_file_location(name, path)
    if spec is None or spec.loader is None:
        raise RuntimeError(f"Unable to load {path}")
    module = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = module
    spec.loader.exec_module(module)
    return module


def write(path: Path, text: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8")


class ArchitectureBoundaryGateTest(unittest.TestCase):
    def setUp(self) -> None:
        self.gate = load_module("check_architecture_boundaries", ARCHITECTURE_GATE_PATH)

    def test_current_tree_satisfies_architecture_boundaries(self) -> None:
        self.assertEqual(self.gate.check_architecture_boundaries(), [])

    def check_manifest(self, name: str, dependencies: str) -> list[str]:
        with tempfile.TemporaryDirectory(prefix="arch-boundary-") as tmp_name:
            root = Path(tmp_name)
            crates = root / "products/vityo_app/crates"
            for asset in ("index.html", "editor.html"):
                write(root / "prototype" / asset, "<html></html>")
            write(crates / name / "Cargo.toml", f'[package]\nname = "{name}"\n{dependencies}\n')
            with patch.object(self.gate, "REPO_ROOT", root), patch.object(self.gate, "APP_CRATES", crates):
                return self.gate.check_architecture_boundaries()

    def test_backend_rejects_presentation_crates(self) -> None:
        for name in ("vityo-core", "vityo-runtime", "vityo-workspace", "vityo-agent-host", "vityo-kernel"):
            with self.subTest(name=name):
                errors = self.check_manifest(name, '[dependencies]\nvityo-editor = { path = "../vityo-editor" }')
                self.assertIn(f"pure backend crate {name} depends on presentation/workbench crates: vityo-editor", "\n".join(errors))

    def test_backend_rejects_target_specific_gpui_alias(self) -> None:
        for section in ("dependencies", "build-dependencies", "dev-dependencies"):
            with self.subTest(section=section):
                errors = self.check_manifest(
                    "vityo-core",
                    f"""[target.'cfg(unix)'.{section}]
render = {{ package = "gpui-pre", version = "0.3" }}""",
                )
                self.assertIn("presentation/workbench crates: gpui-pre", "\n".join(errors))

    def test_editor_accepts_core_and_theme(self) -> None:
        self.assertEqual(self.check_manifest(
            "vityo-editor", '[dependencies]\nvityo-core = "0.2"\nvityo-theme = "0.2"'
        ), [])

    def test_backend_accepts_workspace_dependency(self) -> None:
        self.assertEqual(self.check_manifest(
            "vityo-core", '[dependencies]\nvityo-workspace = { path = "../vityo-workspace" }'
        ), [])

    def test_shared_surfaces_reject_reverse_dependencies(self) -> None:
        for name, dependency in (("vityo-theme", "vityo-core"), ("vityo-ui", "vityo-app"),
                                 ("vityo-theme", "vityo-workbench"), ("vityo-ui", "vityo-workbench")):
            with self.subTest(name=name, dependency=dependency):
                errors = self.check_manifest(name, f'[dependencies]\n{dependency} = "0.2"')
                self.assertIn(f"{name} has forbidden dependencies: {dependency}", "\n".join(errors))

    def test_text_report_failure_returns_nonzero(self) -> None:
        stderr = io.StringIO()
        with redirect_stderr(stderr):
            code = self.gate.print_text_report(["Cargo.toml:1: violation"])

        self.assertEqual(code, 1)
        self.assertIn("[architecture-boundaries] FAILED", stderr.getvalue())


if __name__ == "__main__":
    unittest.main()
