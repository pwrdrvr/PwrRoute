"""Exercise the Windows resource handoff through the app's Cargo build script."""

import itertools
import os
from pathlib import Path
import subprocess
import tempfile
import unittest


ROOT = Path(__file__).resolve().parents[2]
EMBED_RESOURCE_STUB = """
use std::path::Path;

pub const NONE: [&str; 0] = [];

pub struct Compilation;

pub fn compile_for(_: &Path, _: [&str; 1], _: [&str; 0]) -> Compilation {
    Compilation
}

impl Compilation {
    pub fn manifest_required(self) -> Result<(), ()> {
        Ok(())
    }
}
"""


class WindowsResourcesTest(unittest.TestCase):
    def test_cargo_owns_windows_resources_except_in_opted_in_dx_builds(self):
        with tempfile.TemporaryDirectory() as directory:
            scratch = Path(directory)
            stub = scratch / "embed_resource.rs"
            stub.write_text(EMBED_RESOURCE_STUB, encoding="utf-8")
            library = scratch / "libembed_resource.rlib"
            subprocess.run(
                ["rustc", "--crate-type=rlib", str(stub), "-o", str(library)],
                cwd=ROOT,
                check=True,
            )
            build_script = scratch / "build-script"
            subprocess.run(
                [
                    "rustc", "--edition=2024", "crates/pwrroute-app/build.rs",
                    "--extern", f"embed_resource={library}", "-o", str(build_script),
                ],
                cwd=ROOT,
                check=True,
            )

            for hot_reload, via_dx in itertools.product((False, True), repeat=2):
                with self.subTest(hot_reload=hot_reload, via_dx=via_dx):
                    out = scratch / f"{hot_reload}-{via_dx}"
                    out.mkdir()
                    env = dict(
                        os.environ,
                        CARGO_CFG_TARGET_OS="windows",
                        CARGO_MANIFEST_DIR=str(ROOT / "crates/pwrroute-app"),
                        CARGO_PKG_VERSION="1.2.3",
                        OUT_DIR=str(out),
                    )
                    for enabled, key in (
                        (hot_reload, "CARGO_FEATURE_HOT_RELOAD"),
                        (via_dx, "DIOXUS_PRODUCT_NAME"),
                    ):
                        if enabled:
                            env[key] = "1"
                        else:
                            env.pop(key, None)
                    subprocess.run(
                        [str(build_script)], env=env, cwd=ROOT, check=True, capture_output=True,
                    )
                    rc = out / "pwrroute.rc"
                    if hot_reload and via_dx:
                        self.assertFalse(rc.exists(), "dx already generates Windows resources")
                    else:
                        source = rc.read_text(encoding="utf-8")
                        self.assertIn('1 ICON "', source)
                        self.assertIn("PwrRoute.ico", source)
                        self.assertIn("1 VERSIONINFO", source)
