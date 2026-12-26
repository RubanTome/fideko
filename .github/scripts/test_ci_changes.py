import os
import subprocess
import textwrap
import unittest
from pathlib import Path

from ci_changes import classify


class ChangeDetectionTests(unittest.TestCase):
    def assert_jobs(self, paths, *expected):
        for path in paths:
            with self.subTest(path=path):
                self.assertEqual({name for name, on in classify([path]).items() if on}, set(expected))

    def test_frontend(self):
        self.assert_jobs(["apps/frontend/src/app.tsx", "packages/ui/src/button.tsx", "pnpm-lock.yaml"], "frontend")

    def test_rust(self):
        self.assert_jobs(["crates/core/src/lib.rs", "apps/server/src/main.rs", "Cargo.lock"], "rust")

    def test_shared(self):
        self.assert_jobs([".github/workflows/pr-check.yml", "config/timeouts.json", "Dockerfile",
                          "apps/server/src/api.rs", "apps/tauri/tauri.conf.json"], "frontend", "rust")

    def test_nothing_to_check(self):
        self.assert_jobs(["docs/design.md", "crates/http/README.md", "deploy/portainer/fideko.yml",
                          ".github/workflows/release.yml"])

    def test_mixed_changes_add_up(self):
        paths = ["README.md", "apps/frontend/src/app.tsx", "crates/core/src/lib.rs"]
        self.assertEqual(classify(paths), {"frontend": True, "rust": True})


class BuildStatusTests(unittest.TestCase):
    PASSING = dict(CHANGES_RESULT="success", FRONTEND_REQUIRED="true", FRONTEND_RESULT="success",
                   FRONTEND_TESTS_RESULT="success", RUST_REQUIRED="true", RUST_RESULT="success")

    def run_gate(self, **overrides):
        workflow = (Path(__file__).parents[1] / "workflows/pr-check.yml").read_text()
        script = textwrap.dedent(workflow.split("      - name: Check build status\n")[1].split("        run: |\n")[1])
        env = {**os.environ, **self.PASSING, **overrides}
        return subprocess.run(["bash", "-e", "-c", script], env=env, capture_output=True).returncode

    def test_all_passing(self):
        self.assertEqual(self.run_gate(), 0)

    def test_unneeded_jobs_may_skip(self):
        self.assertEqual(self.run_gate(FRONTEND_REQUIRED="false", FRONTEND_RESULT="skipped",
                                       FRONTEND_TESTS_RESULT="skipped", RUST_REQUIRED="false",
                                       RUST_RESULT="skipped"), 0)

    def test_needed_jobs_must_succeed(self):
        for job in ["CHANGES", "FRONTEND", "FRONTEND_TESTS", "RUST"]:
            for result in ["failure", "cancelled", "skipped"]:
                with self.subTest(job=job, result=result):
                    self.assertNotEqual(self.run_gate(**{job + "_RESULT": result}), 0)


if __name__ == "__main__":
    unittest.main()
