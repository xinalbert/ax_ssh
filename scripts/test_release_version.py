"""Regression tests for AxSSH's date-based release metadata helper."""

from __future__ import annotations

import importlib.util
import io
import plistlib
import subprocess
import sys
import tempfile
import unittest
from argparse import Namespace
from contextlib import redirect_stderr
from pathlib import Path


SCRIPT_PATH = Path(__file__).resolve().with_name("release_version.py")
SPEC = importlib.util.spec_from_file_location("release_version", SCRIPT_PATH)
assert SPEC and SPEC.loader
release_version = importlib.util.module_from_spec(SPEC)
sys.modules[SPEC.name] = release_version
SPEC.loader.exec_module(release_version)


class ReleaseVersionTests(unittest.TestCase):
    def test_iso_date_maps_to_supported_package_versions(self) -> None:
        version = release_version.release_version_from_date("2026-08-12")

        self.assertEqual(version.public_version, "2026-08-12")
        self.assertEqual(version.cargo_version, "2026.8.12")
        self.assertEqual(version.debian_version, "2026.8.12")
        self.assertEqual((version.rpm_version, version.rpm_release), ("2026.8.12", 1))
        self.assertEqual(version.macos_short_version, "2026.8.12")
        self.assertEqual(version.macos_bundle_version, "20260812")
        self.assertEqual(version.tag, "2026-08-12")

    def test_same_day_revision_uses_package_specific_versions(self) -> None:
        version = release_version.release_version_from_tag("2026-08-14-1")

        self.assertEqual(version.public_version, "2026-08-14-1")
        self.assertEqual(version.cargo_version, "2026.8.14+1")
        self.assertEqual(version.debian_version, "2026.8.14-1")
        self.assertEqual((version.rpm_version, version.rpm_release), ("2026.8.14", 2))
        self.assertEqual(version.macos_short_version, "2026.8.14")
        self.assertEqual(version.macos_bundle_version, "20260814.1")
        self.assertEqual(version.tag, "2026-08-14-1")

    def test_invalid_dates_and_tags_are_rejected(self) -> None:
        for raw_date in ["2026-2-12", "2026-02-30", "v2026-08-12"]:
            with self.assertRaises(ValueError):
                release_version.release_version_from_date(raw_date)
        for tag in ["v2026-08-12", "2026-08-12-0", "2026-08-12-01", "2026-08-12-one"]:
            with self.assertRaises(ValueError):
                release_version.release_version_from_tag(tag)

    def test_timezone_revision_rejects_invalid_and_conflicting_values(self) -> None:
        parser = release_version.build_parser()
        arguments = parser.parse_args(["env", "--timezone", "Asia/Shanghai", "--revision", "1"])
        self.assertEqual(arguments.revision, 1)

        for revision in ["-1", "01", "one"]:
            with redirect_stderr(io.StringIO()):
                with self.assertRaises(SystemExit):
                    parser.parse_args(["env", "--timezone", "Asia/Shanghai", "--revision", revision])

        with self.assertRaises(ValueError):
            release_version.version_from_args(
                Namespace(date="2026-08-12", tag=None, timezone=None, revision=1),
            )

    def test_sync_updates_only_selected_package_and_macos_version_keys(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            workspace_toml = root / "Cargo.toml"
            workspace_toml.write_text(
                '[workspace]\nmembers = ["crates/axssh-desktop"]\n',
                encoding="utf-8",
            )
            cargo_toml = root / "crates/axssh-desktop/Cargo.toml"
            cargo_toml.parent.mkdir(parents=True)
            cargo_lock = root / "Cargo.lock"
            plist = root / "packaging/macos/Info.plist"
            plist.parent.mkdir(parents=True)
            cargo_toml.write_text(
                '[package]\nname = "ax_ssh"\nversion = "0.1.0"\n\n[dependencies]\nfoo = "1"\n',
                encoding="utf-8",
            )
            cargo_lock.write_text(
                'version = 4\n\n[[package]]\nname = "ax_ssh"\nversion = "0.1.0"\n\n[[package]]\nname = "other"\nversion = "0.1.0"\n',
                encoding="utf-8",
            )
            with plist.open("wb") as file:
                plistlib.dump(
                    {
                        "CFBundleShortVersionString": "0.1.0",
                        "CFBundleVersion": "1",
                        "CFBundleName": "AxSSH",
                    },
                    file,
                    sort_keys=False,
                )

            for command in ("sync", "verify"):
                result = subprocess.run(
                    [sys.executable, str(SCRIPT_PATH), command, "--tag", "2026-08-12-1"],
                    cwd=root,
                    capture_output=True,
                    text=True,
                    check=False,
                )
                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertIn("RELEASE_CARGO_VERSION=2026.8.12+1", result.stdout)

            self.assertEqual(
                workspace_toml.read_text(encoding="utf-8"),
                '[workspace]\nmembers = ["crates/axssh-desktop"]\n',
            )
            self.assertIn('foo = "1"', cargo_toml.read_text(encoding="utf-8"))
            self.assertIn(
                'name = "other"\nversion = "0.1.0"', cargo_lock.read_text(encoding="utf-8")
            )
            with plist.open("rb") as file:
                contents = plistlib.load(file)
            self.assertEqual(contents["CFBundleName"], "AxSSH")
            self.assertEqual(contents["CFBundleShortVersionString"], "2026.8.12")
            self.assertEqual(contents["CFBundleVersion"], "20260812.1")


if __name__ == "__main__":
    unittest.main()
