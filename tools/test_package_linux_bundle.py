"""Regression tests for portable engine staging."""

import json
import tempfile
import unittest
from pathlib import Path

from package_linux_bundle import FIXTURE_NAME, build_linux_bundle


class LinuxBundleTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        binary = self.root / "target/release/bvn-native"
        binary.parent.mkdir(parents=True)
        binary.write_bytes(b"engine")
        self.fixture = self.root / "tests" / "fixtures" / FIXTURE_NAME
        self.fixture.parent.mkdir(parents=True)
        self.fixture.write_text("{}")
        self.out = self.root / "bundle"
        self.audio_manifest = self.root / "generated/audio/manifest.json"
        self.audio_manifest.parent.mkdir(parents=True)
        (self.root / "imported").mkdir()
        self.audio_file = self.root / "exported/character/sounds/1.mp3"
        self.audio_file.parent.mkdir(parents=True)
        self.audio_file.write_bytes(b"audio")

    def test_default_stages_engine_only(self):
        manifest = build_linux_bundle(self.root, self.out)
        self.assertFalse(manifest["includes_user_local_assets"])
        self.assertTrue((self.out / "bvn-native").stat().st_mode & 0o100)
        self.assertEqual(
            {path.name for path in self.out.iterdir()},
            {"bvn-native", "manifest.json", "README.txt", "VERSION", FIXTURE_NAME},
        )

    def test_missing_fixture_does_not_create_an_incomplete_bundle(self):
        self.fixture.unlink()
        with self.assertRaisesRegex(FileNotFoundError, "Missing replay fixture"):
            build_linux_bundle(self.root, self.out)
        self.assertFalse(self.out.exists())

    def test_existing_directory_and_symlink_are_preserved(self):
        destination = self.root / "existing"
        destination.mkdir()
        sentinel = destination / "keep.txt"
        sentinel.write_text("keep")
        self.out.symlink_to(destination, target_is_directory=True)
        for path in (destination, self.out):
            with self.subTest(path=path), self.assertRaises(FileExistsError):
                build_linux_bundle(self.root, path)
        self.assertTrue(self.out.is_symlink())
        self.assertEqual(sentinel.read_text(), "keep")

    def test_explicit_local_assets_copy_only_referenced_exported_audio(self):
        relative_audio = self.audio_file.relative_to(self.root)
        self.audio_manifest.write_text(json.dumps({"sfx": [{"path": str(relative_audio)}]}))
        self.audio_file.with_name("script.as").write_text("script")
        manifest = build_linux_bundle(self.root, self.out, include_assets=True)
        self.assertTrue(manifest["includes_user_local_assets"])
        self.assertEqual((self.out / relative_audio).read_bytes(), b"audio")
        self.assertFalse((self.out / relative_audio.with_name("script.as")).exists())

    def test_invalid_export_path_cleans_up_only_the_new_bundle(self):
        self.audio_manifest.write_text('{"path": "exported/../../outside.mp3"}')
        with self.assertRaisesRegex(ValueError, "Invalid exported audio path"):
            build_linux_bundle(self.root, self.out, include_assets=True)
        self.assertFalse(self.out.exists())
        self.assertTrue(self.audio_file.is_file())

    def test_output_inside_assets_is_rejected_before_copying(self):
        with self.assertRaisesRegex(ValueError, "workspace asset directories"):
            build_linux_bundle(self.root, self.root / "generated/bundle", include_assets=True)
        self.assertFalse((self.root / "generated/bundle").exists())
