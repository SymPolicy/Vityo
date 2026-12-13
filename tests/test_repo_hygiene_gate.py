#!/usr/bin/env python3
from __future__ import annotations

import importlib.util
import tempfile
import unittest
from pathlib import Path


REPO_ROOT = Path(__file__).resolve().parents[1]
GATE_PATH = REPO_ROOT / "scripts" / "repo-hygiene-gate.py"


def load_gate_module():
    spec = importlib.util.spec_from_file_location(
        "repo_hygiene_gate",
        GATE_PATH,
    )
    if spec is None or spec.loader is None:
        raise RuntimeError(f"Unable to load {GATE_PATH}")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


class ProductIdentityPolicyTest(unittest.TestCase):
    def test_agent_product_identity_uses_its_cargo_manifest(self) -> None:
        gate = load_gate_module()
        metadata = gate.REQUIRED_PROJECT_BRAND_METADATA
        manifest = Path("products/vityo_coding_agent/Cargo.toml")
        self.assertIn(manifest, metadata)
        self.assertIn('name = "vityo-coding-agent"', metadata[manifest])
        self.assertIn(
            'description = "Standalone, model-neutral Vityo Coding Agent runtime"',
            metadata[manifest],
        )


class NativeLayoutPolicyTest(unittest.TestCase):
    def setUp(self) -> None:
        self.gate = load_gate_module()
        tmp = tempfile.TemporaryDirectory(prefix="native-layout-")
        self.addCleanup(tmp.cleanup)
        self.root = self.gate.REPO_ROOT = Path(tmp.name)
        self.crates = self.gate.APP / "crates"
        self.core = self.crates / "vityo-core/src"
        self.workbench = self.crates / "vityo-workbench/src"
        self.agent = self.gate.AGENT / "src"
        self.write(self.gate.APP / "Cargo.toml", (REPO_ROOT / self.gate.APP / "Cargo.toml").read_text())
        for crate in self.gate.APP_CRATES:
            path = self.crates / crate
            self.write(path / "Cargo.toml", f'[package]\nname = "{crate}"\n')
            self.write(path / "src" / ("main.rs" if crate == "vityo-app" else "lib.rs"))
        self.write(self.gate.AGENT / "Cargo.toml", '[package]\nname = "vityo-coding-agent"\n')
        self.write(self.agent / "main.rs")
        for root, prefix, modules in (
            (self.core, "pub mod", ("language", "lexer", "toolchain", "workspace")),
            (self.workbench, "mod", ("agent_worker", "palette")),
            (self.agent, "pub mod", ("application", "hosts", "protocol", "providers", "tools")),
        ):
            self.write(root / "lib.rs", "".join(f"{prefix} {name};\n" for name in modules))
            for name in modules:
                self.write(root / f"{name}.rs")

    def write(self, path: Path, content: str = "") -> None:
        file = self.root / path
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_text(content, encoding="utf-8")

    def assert_layout_error(self, message: str) -> None:
        self.assertIn(message, "\n".join(self.gate.check_native_layout()))

    def test_native_layout_accepts_registered_products(self) -> None:
        self.assertEqual(self.gate.check_native_layout(), [])

    def test_workspace_requires_editor_member(self) -> None:
        self.write(self.gate.APP / "Cargo.toml", "[workspace]\nmembers = []")
        self.assert_layout_error("missing workspace member crates/vityo-editor")

    def test_workspace_rejects_renamed_backend(self) -> None:
        self.write(self.crates / "vityo-core/Cargo.toml", '[package]\nname = "other"')
        self.assert_layout_error("expected package vityo-core")

    def test_language_module_requires_public_export(self) -> None:
        self.write(self.core / "lib.rs", "mod language;")
        self.assert_layout_error("missing pub mod language;")

    def test_editor_requires_library_entrypoint(self) -> None:
        (self.root / self.crates / "vityo-editor/src/lib.rs").unlink()
        self.assert_layout_error("missing native entrypoint: products/vityo_app/crates/vityo-editor/src/lib.rs")

    def test_project_branding_accepts_native_entrypoints(self) -> None:
        self.gate.REPO_ROOT = REPO_ROOT
        self.assertEqual(self.gate.check_project_branding(), [])

    def test_project_branding_rejects_legacy_heading(self) -> None:
        self.write(self.gate.APP / "README.md", "# Other")
        self.assertIn("products/vityo_app/README.md must use project heading: # Vityo Desktop Client",
                      self.gate.check_project_branding())

    def test_desktop_metadata_requires_binary_name(self) -> None:
        self.assertIn('products/vityo_app/crates/vityo-app/Cargo.toml must use project metadata marker: name = "vityo"',
                      self.gate.check_project_branding())

    def test_agent_metadata_requires_product_description(self) -> None:
        self.assertTrue(any("description" in error and "vityo_coding_agent" in error
                            for error in self.gate.check_project_branding()))

    def test_agent_requires_binary(self) -> None:
        (self.root / self.agent / "main.rs").unlink()
        self.assert_layout_error("missing native entrypoint: products/vityo_coding_agent/src/main.rs")

    def test_agent_requires_protocol_module(self) -> None:
        (self.root / self.agent / "protocol.rs").unlink()
        self.assert_layout_error("missing module source for protocol")

    def test_workbench_requires_palette_registration(self) -> None:
        self.write(self.workbench / "lib.rs", "mod agent_worker;")
        self.assert_layout_error("missing mod palette;")

    def test_workbench_requires_agent_worker(self) -> None:
        (self.root / self.workbench / "agent_worker.rs").unlink()
        self.assert_layout_error("missing module source for agent_worker")

    def test_agent_accepts_nested_module(self) -> None:
        (self.root / self.agent / "hosts.rs").unlink()
        self.write(self.agent / "hosts/mod.rs")
        self.assertEqual(self.gate.check_native_layout(), [])

    def test_native_layout_requires_app_entrypoint(self) -> None:
        (self.root / self.crates / "vityo-app/src/main.rs").unlink()
        self.assert_layout_error("missing native entrypoint: products/vityo_app/crates/vityo-app/src/main.rs")

    def test_missing_workspace_manifest_fails_closed(self) -> None:
        (self.root / self.gate.APP / "Cargo.toml").unlink()
        self.assert_layout_error("products/vityo_app/Cargo.toml: unreadable Cargo manifest")

    def test_invalid_cargo_manifest_fails_closed(self) -> None:
        self.write(self.gate.AGENT / "Cargo.toml", "[package")
        self.assert_layout_error("products/vityo_coding_agent/Cargo.toml: unreadable Cargo manifest")

    def test_target_artifacts_are_forbidden(self) -> None:
        self.assertTrue(self.gate.has_forbidden_path_part("products/vityo_app/target/debug/vityo"))

    def test_agent_requires_library_entrypoint(self) -> None:
        (self.root / self.agent / "lib.rs").unlink()
        self.assert_layout_error("missing native entrypoint: products/vityo_coding_agent/src/lib.rs")

    def test_intentional_binary_roots_allow_assets_and_reject_unrelated_files(self) -> None:
        with tempfile.TemporaryDirectory(
            prefix="intentional-binary-",
            dir=REPO_ROOT,
        ) as tmp_name:
            tmp_root = Path(tmp_name)
            original_root = self.gate.REPO_ROOT
            self.gate.REPO_ROOT = tmp_root
            try:
                allowed_binary_paths = (
                    "products/vityo_app/assets/icons/vityo_512.png",
                    ".impeccable/mocks/noise.png",
                    ".impeccable/worlds/board.webp",
                    "docs/review/interactive-editor-input/live.jpg",
                    "products/vityo_app/assets/fonts/plex/Mono.ttf",
                )
                for relative_path in allowed_binary_paths:
                    path = tmp_root / relative_path
                    path.parent.mkdir(parents=True, exist_ok=True)
                    path.write_bytes(b"\x00asset-fixture")

                rejected = (
                    tmp_root
                    / "products/vityo_app/assets/images/unreviewed.png"
                )
                rejected.parent.mkdir(parents=True, exist_ok=True)
                rejected.write_bytes(b"\x00asset-fixture")

                self.assertTrue(
                    all(
                        self.gate.is_allowed_binary(path)
                        for path in allowed_binary_paths
                    )
                )
                errors = self.gate.check_worktree_files(
                    [
                        *allowed_binary_paths,
                        "products/vityo_app/assets/images/unreviewed.png",
                    ],
                    max_file_bytes=self.gate.DEFAULT_MAX_FILE_BYTES,
                )
            finally:
                self.gate.REPO_ROOT = original_root

        self.assertEqual(len(errors), 1)
        self.assertIn("unexpected binary file", errors[0])
        self.assertIn("products/vityo_app/assets/images/unreviewed.png", errors[0])


if __name__ == "__main__":
    unittest.main()
