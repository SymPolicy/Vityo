#!/usr/bin/env python3
from __future__ import annotations

import importlib.util
import json
import secrets
import sys
import tempfile
import unittest
from pathlib import Path


REPO_ROOT = Path(__file__).resolve().parents[1]
SCRIPTS_DIR = REPO_ROOT / "scripts"
if str(SCRIPTS_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DIR))
GATE_PATH = REPO_ROOT / "scripts" / "supply-chain-governance-gate.py"


def load_gate_module():
    spec = importlib.util.spec_from_file_location(
        "supply_chain_governance_gate",
        GATE_PATH,
    )
    if spec is None or spec.loader is None:
        raise RuntimeError(f"Unable to load {GATE_PATH}")
    module = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = module
    spec.loader.exec_module(module)
    return module


class SupplyChainGovernanceGateTest(unittest.TestCase):
    def setUp(self) -> None:
        self.gate = load_gate_module()

    def _write_file(self, root: Path, relative_path: str, text: str = "placeholder\n") -> None:
        path = root / relative_path
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")

    def _write_minimal_tree(self, root: Path) -> None:
        workflow = (
            "name: audit\n"
            "on:\n"
            "  pull_request:\n"
            "permissions:\n"
            "  contents: read\n"
            "jobs:\n"
            "  audit:\n"
            "    runs-on: ubuntu-latest\n"
            "    steps:\n"
            "      - uses: actions/checkout@0123456789abcdef0123456789abcdef01234567\n"
            "      - run: python3 scripts/supply-chain-governance-gate.py\n"
            "      - run: python3 scripts/dependency-policy-gate.py\n"
            "      - run: python3 scripts/github-actions-pin-gate.py --mode enforce\n"
            "      - run: python3 scripts/check_security_baseline.py\n"
            "      - run: python3 scripts/check_license_policy.py\n"
        )
        self._write_file(root, ".github/workflows/audit.yml", workflow)
        self._write_file(root, ".github/workflows/repo-hygiene.yml", workflow)
        self._write_file(
            root,
            ".github/dependabot.yml",
            "version: 2\n"
            "updates:\n"
            "  - package-ecosystem: \"github-actions\"\n"
            "    directory: \"/\"\n"
            "    schedule:\n"
            "      interval: \"weekly\"\n"
            "    open-pull-requests-limit: 5\n"
            "  - package-ecosystem: \"cargo\"\n"
            "    directories:\n"
            "      - \"/products/vityo_app\"\n"
            "      - \"/packages/vityo_runtime_config\"\n"
            "    schedule:\n"
            "      interval: \"weekly\"\n"
            "    open-pull-requests-limit: 5\n"
            "  - package-ecosystem: \"npm\"\n"
            "    directory: \"/prototype\"\n"
            "    schedule:\n"
            "      interval: \"weekly\"\n"
            "    open-pull-requests-limit: 5\n"
            "  - package-ecosystem: \"cargo\"\n"
            "    directory: \"/products/vityo_coding_agent\"\n"
            "    schedule:\n"
            "      interval: \"weekly\"\n"
            "    open-pull-requests-limit: 5\n",
        )
        self._write_file(
            root,
            ".gitignore",
            "/.env\n/.env.*\n*.pem\n*.key\n*.p12\n*.pfx\n",
        )
        self._write_file(
            root,
            "DEPENDENCY-USAGE.md",
            "# Dependency Usage Boundary\n\n"
            "## Runtime Dependencies\n"
            "| Dependency | Version | License | Source Boundary | Usage Boundary |\n"
            "## Dev Dependencies\n"
            "## Prototype Dependencies\n"
            "## Build / CI / Platform Toolchain Dependencies\n",
        )
        self._write_file(root, "LICENSE-POLICY.md")
        self._write_file(
            root,
            "docs/governance/SECURITY-AND-SUPPLY-CHAIN.md",
            "Dependabot\n"
            "scripts/supply-chain-governance-gate.py\n"
            "scripts/github-actions-pin-gate.py\n"
            "scripts/dependency-policy-gate.py\n"
            "scripts/check_security_baseline.py\n"
            "scripts/check_license_policy.py\n",
        )
        self._write_file(root, "docs/specs/THIRD-PARTY.md")
        self._write_file(root, "products/vityo_app/Cargo.toml")
        self._write_file(root, "products/vityo_app/Cargo.lock")
        self._write_file(root, "packages/vityo_runtime_config/Cargo.toml")
        self._write_file(root, "packages/vityo_runtime_config/Cargo.lock")
        self._write_file(root, "prototype/package.json", "{}")
        self._write_file(root, "prototype/package-lock.json", json.dumps({"lockfileVersion": 3}))
        self._write_file(root, "products/vityo_coding_agent/Cargo.toml")
        self._write_file(root, "products/vityo_coding_agent/Cargo.lock")
        for script in self.gate.REQUIRED_GATE_SCRIPTS:
            self._write_file(root, script.as_posix(), "#!/usr/bin/env python3\n")
        for source in self.gate.REQUIRED_POLICY_SOURCES:
            self._write_file(root, source.as_posix(), "placeholder\n")

    def test_minimal_governance_tree_passes(self) -> None:
        with tempfile.TemporaryDirectory(prefix="supply-chain-", dir=REPO_ROOT) as tmp_name:
            root = Path(tmp_name)
            self._write_minimal_tree(root)

            results = self.gate.collect_checks(root)

        failures = [result for result in results if not result.ok and result.severity == "error"]
        self.assertEqual(failures, [])

    def test_each_manifest_and_lock_is_required(self) -> None:
        for directory in ("products/vityo_app", "products/vityo_coding_agent", "packages/vityo_runtime_config", "prototype"):
            names = ("package.json", "package-lock.json") if directory == "prototype" else ("Cargo.toml", "Cargo.lock")
            for name in names:
                with self.subTest(directory=directory, name=name), tempfile.TemporaryDirectory() as tmp:
                    root = Path(tmp)
                    self._write_minimal_tree(root)
                    relative = f"{directory}/{name}"
                    (root / relative).unlink()
                    failures = {item.name for item in self.gate.check_policy_surfaces(root) if not item.ok}
                    self.assertEqual(failures, {f"policy evidence file: {relative}"})

    def test_present_pubspec_still_requires_its_lock(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            self._write_minimal_tree(root)
            self._write_file(root, "products/vityo_app/pubspec.yaml", "name: example\n")
            failures = {item.name for item in self.gate.check_policy_surfaces(root) if not item.ok}
            self.assertEqual(failures, {"policy evidence file: products/vityo_app/pubspec.lock"})

    def test_rust_notice_generator_sources_are_required(self) -> None:
        for source in self.gate.REQUIRED_POLICY_SOURCES:
            with self.subTest(source=source):
                with tempfile.TemporaryDirectory(prefix="supply-chain-notices-") as tmp_name:
                    root = Path(tmp_name)
                    self._write_minimal_tree(root)
                    (root / source).unlink()

                    results = self.gate.check_policy_surfaces(root)

                failed_names = {result.name for result in results if not result.ok}
                self.assertIn(f"policy source: {source}", failed_names)

    def test_workflow_security_rejects_write_permissions_and_pull_request_target(self) -> None:
        with tempfile.TemporaryDirectory(prefix="supply-chain-", dir=REPO_ROOT) as tmp_name:
            root = Path(tmp_name)
            self._write_minimal_tree(root)
            self._write_file(
                root,
                ".github/workflows/audit.yml",
                "name: audit\n"
                "on:\n"
                "  pull_request_target:\n"
                "permissions:\n"
                "  contents: write\n",
            )

            results = self.gate.collect_checks(root)

        joined = "\n".join(result.detail for result in results if not result.ok)
        self.assertIn("contents: write", joined)
        self.assertIn("pull_request_target is not allowed", joined)

    def test_dependabot_requires_governed_ecosystems(self) -> None:
        with tempfile.TemporaryDirectory(prefix="supply-chain-", dir=REPO_ROOT) as tmp_name:
            root = Path(tmp_name)
            self._write_minimal_tree(root)
            self._write_file(
                root,
                ".github/dependabot.yml",
                "version: 2\n"
                "updates:\n"
                "  - package-ecosystem: \"github-actions\"\n"
                "    directory: \"/\"\n"
                "    schedule:\n"
                "      interval: \"weekly\"\n",
            )

            results = self.gate.collect_checks(root)

        failed_names = {result.name for result in results if not result.ok}
        self.assertIn("dependabot update: cargo /products/vityo_app", failed_names)
        self.assertIn("dependabot update: npm /prototype", failed_names)
        self.assertIn("dependabot update: cargo /products/vityo_coding_agent", failed_names)
        self.assertIn("dependabot update: cargo /packages/vityo_runtime_config", failed_names)

    def test_grouped_cargo_updates_require_each_directory_and_share_schedule(self) -> None:
        with tempfile.TemporaryDirectory(prefix="supply-chain-", dir=REPO_ROOT) as tmp_name:
            root = Path(tmp_name)
            self._write_minimal_tree(root)
            path = root / ".github/dependabot.yml"
            config = path.read_text(encoding="utf-8")
            path.write_text(config.replace('"weekly"', '"invalid"'), encoding="utf-8")
            failed = {item.name for item in self.gate.check_dependabot(root) if not item.ok}
            for directory in ("/products/vityo_app", "/packages/vityo_runtime_config"):
                self.assertIn(f"dependabot schedule: cargo {directory}", failed)
            config = config.replace(
                '      - "/packages/vityo_runtime_config"',
                '    labels:\n      - "/packages/vityo_runtime_config"',
            )
            path.write_text(config, encoding="utf-8")
            failed = {item.name for item in self.gate.check_dependabot(root) if not item.ok}
            self.assertEqual(failed, {"dependabot update: cargo /packages/vityo_runtime_config"})

    def test_secret_scan_flags_high_signal_tokens(self) -> None:
        with tempfile.TemporaryDirectory(prefix="supply-chain-", dir=REPO_ROOT) as tmp_name:
            root = Path(tmp_name)
            self._write_minimal_tree(root)
            token = "ghp_" + secrets.token_hex(18)
            self._write_file(
                root,
                "scripts/leaky.sh",
                f"TOKEN={token}\n",
            )

            results = self.gate.collect_checks(root)

        self.assertTrue(
            any(not result.ok and "GitHub classic token" in result.detail for result in results),
            results,
        )
        self.assertFalse(any(token in result.detail for result in results))


if __name__ == "__main__":
    unittest.main()
