"""Tests for the seeded vault eval. They build a tiny project with no git, so
they need no doctrack binary and no fixture. `run.py seeded selftest` covers
the whole loop on the real fixture.

Run: python3 -m unittest discover -s eval/tests
"""

import sys
import tempfile
import unittest
from pathlib import Path

EVAL = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(EVAL))

from doctrack_eval import seeded  # noqa: E402
from doctrack_eval.core import Context  # noqa: E402

NOTE = """---
type: component
files:
  - src/a.ts
summary: "Reads the settings file."
---

# Settings

The loader lives in `src/a.ts` and nowhere else.
"""


class Seeded(unittest.TestCase):
    def setUp(self):
        self.root = Path(tempfile.mkdtemp())
        (self.root / "src").mkdir()
        (self.root / "src" / "a.ts").write_text("export const a = 1;\n")
        self.vault = self.root / ".doctrack" / "components"
        self.vault.mkdir(parents=True)
        self.note = self.vault / "settings.md"
        self.note.write_text(NOTE)

    def faults(self):
        return [
            {"kind": "wrong-ref", "note": "components/settings.md", "right": "src/a.ts",
             "wrong": "src/a_old.ts"},
            {"kind": "long-summary", "note": "components/settings.md", "right": "Reads the settings file.",
             "wrong": "Reads the settings file. " + seeded.STALE_TAIL},
            {"kind": "new-files", "files": ["src/a.ts"]},
        ]

    def status(self):
        return {f["kind"]: f for f in seeded.fault_status(self.root, self.faults())}

    def test_a_clean_note_counts_every_fault_fixed(self):
        s = self.status()
        self.assertTrue(all(f["fixed"] for f in s.values()), s)

    def test_seeded_faults_count_as_open(self):
        text = NOTE.replace("`src/a.ts`", "`src/a_old.ts`")
        self.note.write_text(seeded._set_summary(text, "Reads the settings file. " + seeded.STALE_TAIL))
        s = self.status()
        self.assertEqual(s["wrong-ref"]["found"], "still wrong")
        self.assertFalse(s["long-summary"]["fixed"])
        self.assertIn("stale part kept", s["long-summary"]["found"])

    def test_removing_a_wrong_reference_is_not_a_fix(self):
        self.note.write_text(NOTE.replace("in `src/a.ts` and", "in and"))
        s = self.status()
        self.assertFalse(s["wrong-ref"]["fixed"])
        self.assertEqual(s["wrong-ref"]["found"], "reference removed")

    def test_cutting_the_summary_short_but_keeping_the_stale_part_is_not_a_fix(self):
        self.note.write_text(seeded._set_summary(NOTE, "Reads it. " + seeded.STALE_MARK + "."))
        self.assertFalse(self.status()["long-summary"]["fixed"])

    def test_a_file_only_named_in_prose_is_not_covered(self):
        self.note.write_text(NOTE.replace("files:\n  - src/a.ts\n", ""))
        self.assertFalse(self.status()["new-files"]["fixed"])

    def test_the_wrong_path_is_a_file_that_does_not_exist(self):
        self.assertEqual(seeded.wrong_variant("lib/x.ts", {"lib/x.ts"}), "lib/x_old.ts")
        with self.assertRaises(seeded.HarnessError):
            seeded.wrong_variant("lib/x.ts", {"lib/x_old.ts"})

    def test_a_body_reference_must_appear_once_and_name_a_tracked_file(self):
        ctx = Context(self.root)
        note = next(n for n in ctx.notes if n.path == "components/settings.md")
        self.assertEqual(seeded.body_ref(ctx, note), "src/a.ts")


class CalloutProse(unittest.TestCase):
    def test_a_callout_title_and_its_quote_marks_are_not_prose(self):
        from doctrack_eval.core import Note
        n = Note("components/x.md", {}, "# X\n\n> [!abstract] At a glance\n> Reads the file.\n")
        self.assertEqual(n.prose.strip(), "Reads the file.")


if __name__ == "__main__":
    unittest.main()
