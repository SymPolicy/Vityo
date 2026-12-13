#!/usr/bin/env python3
from __future__ import annotations

import importlib.util
import io
import subprocess
import sys
import tempfile
import unittest
from contextlib import ExitStack, redirect_stderr, redirect_stdout
from pathlib import Path
from unittest import mock


REPO_ROOT = Path(__file__).resolve().parents[1]
GATE_PATH = REPO_ROOT / "scripts" / "repo-hygiene-gate.py"


def load_gate_module():
    spec = importlib.util.spec_from_file_location("repo_hygiene_gate_coverage", GATE_PATH)
    if spec is None or spec.loader is None:
        raise RuntimeError(f"Unable to load {GATE_PATH}")
    module = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = module
    spec.loader.exec_module(module)
    return module


class RepoHygieneCoverageTest(unittest.TestCase):
    def setUp(self) -> None:
        self.gate = load_gate_module()

    def test_delivery_documentation_requires_the_canonical_python_entrypoint(self) -> None:
        required = {
            marker
            for markers in self.gate.REQUIRED_DOC_REFERENCES.values()
            for marker in markers
        }

        self.assertIn("python3 scripts/vityo.py deliver", required)
        self.assertEqual(self.gate.check_doc_references(), [])

    def test_run_git_invokes_git_in_repository_root(self) -> None:
        completed = subprocess.CompletedProcess([], 0, stdout="ok\n", stderr="")
        with mock.patch.object(self.gate.subprocess, "run", return_value=completed) as run:
            self.assertIs(self.gate.run_git("status", "--short"), completed)

        run.assert_called_once_with(
            ["git", "status", "--short"],
            cwd=self.gate.REPO_ROOT,
            text=True,
            capture_output=True,
        )

    def test_git_file_helpers_parse_success_and_raise_on_failure(self) -> None:
        with mock.patch.object(self.gate, "run_git") as run_git:
            run_git.return_value = subprocess.CompletedProcess([], 0, stdout="a.py\0b.txt\0", stderr="")
            self.assertEqual(self.gate.tracked_files(), ["a.py", "b.txt"])

            run_git.return_value = subprocess.CompletedProcess([], 1, stdout="", stderr="bad ls")
            with self.assertRaisesRegex(RuntimeError, "bad ls"):
                self.gate.tracked_files()

            run_git.return_value = subprocess.CompletedProcess([], 0, stdout="a.py\nb.txt\n", stderr="")
            self.assertEqual(self.gate.staged_files(), ["a.py", "b.txt"])

            run_git.return_value = subprocess.CompletedProcess([], 1, stdout="", stderr="bad diff")
            with self.assertRaisesRegex(RuntimeError, "bad diff"):
                self.gate.staged_files()

            run_git.return_value = subprocess.CompletedProcess([], 0, stdout="origin/main\n", stderr="")
            self.assertEqual(self.gate.default_push_range(), "@{upstream}..HEAD")

            run_git.return_value = subprocess.CompletedProcess([], 1, stdout="", stderr="no upstream")
            self.assertEqual(self.gate.default_push_range(), "HEAD")

    def test_path_binary_and_worktree_checks_cover_all_policy_branches(self) -> None:
        with tempfile.TemporaryDirectory(prefix="repo-hygiene-", dir=REPO_ROOT) as tmp_name:
            root = Path(tmp_name)
            original_root = self.gate.REPO_ROOT
            self.gate.REPO_ROOT = root
            try:
                (root / "ok").mkdir()
                (root / "ok/empty.txt").write_bytes(b"")
                (root / "ok/nul.txt").write_bytes(b"a\0b")
                (root / "ok/invalid.txt").write_bytes(b"\xff")
                (root / "ok/control.txt").write_bytes(b"hello\x01")
                (root / "ok/large.txt").write_text("12345678", encoding="utf-8")
                (root / "build").mkdir()
                (root / "build/generated.txt").write_text("generated\n", encoding="utf-8")
                (root / "docs/audit/defects").mkdir(parents=True)
                (root / "docs/audit/defects/open.md").write_text("defect\n", encoding="utf-8")
                (root / "docs/assets").mkdir(parents=True)
                (root / "docs/assets/logo.png").write_bytes(b"\x89PNG\0")
                (root / "bin.zip").write_text("zip\n", encoding="utf-8")

                self.assertTrue(self.gate.has_forbidden_path_part("build/generated.txt"))
                self.assertTrue(self.gate.has_forbidden_file_suffix("bin.zip"))
                self.assertTrue(self.gate.is_allowed_binary("docs/assets/logo.png"))
                self.assertTrue(
                    self.gate.is_allowed_binary(
                        "products/vityo_app/assets/fonts/plex/Mono.ttf"
                    )
                )
                self.assertFalse(
                    self.gate.is_allowed_binary(
                        "products/vityo_app/assets/images/logo.png"
                    )
                )
                self.assertFalse(self.gate.is_binary_file("ok/empty.txt"))
                self.assertTrue(self.gate.is_binary_file("ok/nul.txt"))
                self.assertTrue(self.gate.is_binary_file("ok/invalid.txt"))
                self.assertTrue(self.gate.is_binary_file("ok/control.txt"))

                errors = self.gate.check_worktree_files(
                    [
                        "missing.txt",
                        "docs/audit/defects/open.md",
                        "build/generated.txt",
                        "bin.zip",
                        "ok/large.txt",
                        "ok/nul.txt",
                        "docs/assets/logo.png",
                    ],
                    max_file_bytes=7,
                )
            finally:
                self.gate.REPO_ROOT = original_root

        joined = "\n".join(errors)
        self.assertIn("active audit defect records must stay untracked", joined)
        self.assertIn("contains forbidden generated/dependency path part", joined)
        self.assertIn("uses forbidden generated/binary suffix", joined)
        self.assertIn("file size 8 bytes exceeds soft limit 7 bytes", joined)
        self.assertIn("unexpected binary file", joined)
        self.assertNotIn("docs/assets/logo.png", joined)

    def test_gitignore_doc_and_project_branding_missing_paths_are_reported(self) -> None:
        with tempfile.TemporaryDirectory(prefix="repo-hygiene-", dir=REPO_ROOT) as tmp_name:
            root = Path(tmp_name)
            original_root = self.gate.REPO_ROOT
            original_doc_refs = self.gate.REQUIRED_DOC_REFERENCES
            original_headings = self.gate.REQUIRED_PROJECT_BRAND_HEADINGS
            original_metadata = self.gate.REQUIRED_PROJECT_BRAND_METADATA
            self.gate.REPO_ROOT = root
            self.gate.REQUIRED_DOC_REFERENCES = {Path("docs/README.md"): ("scripts/docs-index.py",)}
            self.gate.REQUIRED_PROJECT_BRAND_HEADINGS = {Path("README.md"): "# Vityo"}
            self.gate.REQUIRED_PROJECT_BRAND_METADATA = {Path("Cargo.toml"): ("name = vityo-app", "description = Vityo")}
            try:
                self.assertEqual(self.gate.check_gitignore(), [".gitignore is missing"])
                (root / ".gitignore").write_text("node_modules/\n", encoding="utf-8")
                self.assertTrue(self.gate.check_gitignore())
                self.assertEqual(
                    self.gate.check_doc_references(),
                    ["required documentation file is missing: docs/README.md"],
                )
                (root / "docs").mkdir()
                (root / "docs/README.md").write_text("no tool docs\n", encoding="utf-8")
                self.assertEqual(
                    self.gate.check_doc_references(),
                    ["docs/README.md must document scripts/docs-index.py"],
                )
                self.assertEqual(
                    self.gate.check_project_branding(),
                    [
                        "required project branding file is missing: README.md",
                        "required project metadata file is missing: Cargo.toml",
                    ],
                )
                (root / "README.md").write_text("# Wrong\n", encoding="utf-8")
                (root / "Cargo.toml").write_text("name = other\n", encoding="utf-8")
                branding_errors = self.gate.check_project_branding()
            finally:
                self.gate.REPO_ROOT = original_root
                self.gate.REQUIRED_DOC_REFERENCES = original_doc_refs
                self.gate.REQUIRED_PROJECT_BRAND_HEADINGS = original_headings
                self.gate.REQUIRED_PROJECT_BRAND_METADATA = original_metadata

        joined = "\n".join(branding_errors)
        self.assertIn("README.md must use project heading: # Vityo", joined)
        self.assertIn("Cargo.toml must use project metadata marker: name = vityo-app", joined)
        self.assertIn("Cargo.toml must use project metadata marker: description = Vityo", joined)

    def test_native_layout_reports_incomplete_checkout(self) -> None:
        with tempfile.TemporaryDirectory() as tmp, mock.patch.object(self.gate, "REPO_ROOT", Path(tmp)):
            errors = self.gate.check_native_layout()
        for path in ("vityo_app/Cargo.toml", "vityo_coding_agent/Cargo.toml", "vityo-editor/Cargo.toml"):
            self.assertTrue(any(path in error for error in errors))

    def test_push_history_report_and_main_modes(self) -> None:
        rev_list = subprocess.CompletedProcess([], 0, stdout="oid1 path\n", stderr="")
        batch = subprocess.CompletedProcess(
            [],
            0,
            stdout=(
                "tree oid0 0 ignored\n"
                "blob oid1 not-a-size docs/audit/defects/open.md\n"
                "blob oid2 25 build/generated.txt\n"
                "blob oid3 30 artifact.zip\n"
                "blob oid4 50 src/large.txt\n"
                "malformed\n"
            ),
            stderr="",
        )
        with mock.patch.object(self.gate.subprocess, "run", side_effect=[rev_list, batch]):
            errors = self.gate.check_push_history("HEAD~1..HEAD", max_file_bytes=40)
        joined = "\n".join(errors)
        self.assertIn("active audit defect records must stay untracked", joined)
        self.assertIn("forbidden generated/dependency path part", joined)
        self.assertIn("forbidden generated/binary suffix", joined)
        self.assertIn("blob size 50 bytes", joined)

        with mock.patch.object(self.gate.subprocess, "run", return_value=subprocess.CompletedProcess([], 0, stdout="", stderr="")):
            self.assertEqual(self.gate.check_push_history("HEAD", max_file_bytes=40), [])

        stdout = io.StringIO()
        with redirect_stdout(stdout):
            self.assertEqual(self.gate.print_report("tracked", []), 0)
        self.assertIn("[repo-hygiene] tracked: OK", stdout.getvalue())

        stderr = io.StringIO()
        with redirect_stderr(stderr):
            self.assertEqual(self.gate.print_report("tracked", ["b", "a", "a"]), 1)
        self.assertIn("  - a", stderr.getvalue())
        self.assertIn("  - b", stderr.getvalue())

        tracked_check_names = (
            "check_gitignore",
            "check_doc_references",
            "check_project_branding",
            "check_native_layout",
            "check_native_boundaries",
        )
        with mock.patch.object(sys, "argv", ["repo-hygiene-gate.py", "--mode", "tracked"]):
            with ExitStack() as stack:
                for name in tracked_check_names:
                    stack.enter_context(mock.patch.object(self.gate, name, return_value=[]))
                stack.enter_context(mock.patch.object(self.gate, "tracked_files", return_value=[]))
                stdout = io.StringIO()
                with redirect_stdout(stdout):
                    code = self.gate.main()

        self.assertEqual(code, 0)
        self.assertIn("nothing to check", stdout.getvalue())

    def test_native_boundaries_propagate_both_gate_errors(self) -> None:
        results = [subprocess.CompletedProcess([], 1, stdout="", stderr="backend imports UI"),
                   subprocess.CompletedProcess([], 1, stdout="agent imports UI", stderr="")]
        with mock.patch.object(self.gate.subprocess, "run", side_effect=results):
            self.assertEqual(self.gate.check_native_boundaries(), [
                "check_architecture_boundaries.py: backend imports UI",
                "check_product_line_boundaries.py: agent imports UI",
            ])

    def test_native_boundaries_run_both_checks_on_success(self) -> None:
        with mock.patch.object(self.gate.subprocess, "run", return_value=subprocess.CompletedProcess([], 0)) as run:
            self.assertEqual(self.gate.check_native_boundaries(), [])
        self.assertEqual([Path(call.args[0][-1]).name for call in run.call_args_list],
                         ["check_architecture_boundaries.py", "check_product_line_boundaries.py"])

    def test_main_push_and_empty_policy_error_paths(self) -> None:
        check_names = (
            "check_gitignore",
            "check_doc_references",
            "check_project_branding",
            "check_native_layout",
            "check_native_boundaries",
        )

        with mock.patch.object(sys, "argv", ["repo-hygiene-gate.py", "--mode", "push"]):
            with ExitStack() as stack:
                for name in check_names:
                    stack.enter_context(mock.patch.object(self.gate, name, return_value=[]))
                stack.enter_context(mock.patch.object(self.gate, "default_push_range", return_value="main..HEAD"))
                push = stack.enter_context(mock.patch.object(self.gate, "check_push_history", return_value=["bad history"]))
                report = stack.enter_context(mock.patch.object(self.gate, "print_report", return_value=1))
                self.assertEqual(self.gate.main(), 1)
        push.assert_called_once_with("main..HEAD", self.gate.DEFAULT_MAX_FILE_BYTES)
        report.assert_called_once_with("push range main..HEAD", ["bad history"])

        with mock.patch.object(sys, "argv", ["repo-hygiene-gate.py", "--mode", "tracked"]):
            with ExitStack() as stack:
                stack.enter_context(mock.patch.object(self.gate, check_names[0], return_value=["policy error"]))
                for name in check_names[1:]:
                    stack.enter_context(mock.patch.object(self.gate, name, return_value=[]))
                stack.enter_context(mock.patch.object(self.gate, "tracked_files", return_value=[]))
                report = stack.enter_context(mock.patch.object(self.gate, "print_report", return_value=1))
                self.assertEqual(self.gate.main(), 1)
        report.assert_called_once_with("tracked policy", ["policy error"])


if __name__ == "__main__":
    unittest.main()
