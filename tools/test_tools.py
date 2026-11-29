"""Unit tests for BVN Native asset pipeline tools."""

import pathlib
import sys
import tempfile
import unittest

TOOLS_DIR = pathlib.Path(__file__).resolve().parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

import export_swf
import verify_assets


class ExportSwfTests(unittest.TestCase):
    def test_build_command_with_jar(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            jar = pathlib.Path(tmp) / "ffdec.jar"
            jar.write_bytes(b"PK\x03\x04")
            cmd = export_swf.build_command(
                str(jar),
                pathlib.Path("in.swf"),
                pathlib.Path("out"),
                "script,frame",
            )
            self.assertEqual(
                cmd,
                ["java", "-jar", str(jar), "-export", "script,frame", "out", "in.swf"],
            )

    def test_build_command_with_executable(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            exe = pathlib.Path(tmp) / "ffdec"
            exe.write_text("#!/bin/sh\n", encoding="utf-8")
            cmd = export_swf.build_command(
                str(exe),
                pathlib.Path("in.swf"),
                pathlib.Path("out"),
                "script",
            )
            self.assertEqual(
                cmd,
                [str(exe), "-export", "script", "out", "in.swf"],
            )

    def test_build_command_with_select_id(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            exe = pathlib.Path(tmp) / "ffdec"
            exe.write_text("#!/bin/sh\n", encoding="utf-8")
            cmd = export_swf.build_command(
                str(exe),
                pathlib.Path("in.swf"),
                pathlib.Path("out"),
                "sprite",
                select_id="993",
            )
            self.assertEqual(
                cmd,
                [str(exe), "-selectid", "993", "-export", "sprite", "out", "in.swf"],
            )


class VerifyAssetsTests(unittest.TestCase):
    def test_parse_xml_lenient_handles_comment_dashes(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            xml_file = pathlib.Path(tmp) / "map.xml"
            xml_file.write_text(
                "<map_config><!-- ---- --><map id='a'/></map_config>",
                encoding="utf-8",
            )
            root, warnings = verify_assets.parse_xml_lenient(xml_file)
            self.assertEqual(root.tag, "map_config")
            self.assertEqual(len(root.findall("map")), 1)
            self.assertEqual(len(warnings), 1)

    def test_verify_imported_workspace_if_present(self) -> None:
        imported = TOOLS_DIR.parent / "imported"
        if not imported.is_dir():
            self.skipTest("imported/ not present in workspace")
        report = verify_assets.verify_imported(
            imported,
            TOOLS_DIR.parent / "original" / "bvn-3.5.zip",
        )
        self.assertEqual(report["errors"], [])
        self.assertEqual(report["modules_count"], 12)


if __name__ == "__main__":
    unittest.main()
