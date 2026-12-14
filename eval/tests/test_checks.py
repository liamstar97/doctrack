"""Unit tests for the evaluator's checks, run against eval/tests/fixture.

Each value below is counted by hand from the fixture. When you add a check,
add a case to the fixture that trips it and a line here.

Run: python3 -m unittest discover -s eval/tests
"""

import shutil
import sys
import unittest
from pathlib import Path

EVAL = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(EVAL))

from doctrack_eval import fixtures  # noqa: E402
from doctrack_eval.cli import compare, nav_metrics, regressions, score  # noqa: E402

EXPECTED = {
    "notes": 8,
    "notes_missing_summary": 1,
    "summaries_cut_off": 1,
    "summaries_drop_sentence_end": 2,
    "decision_summaries_describe_context": 1,
    "file_refs_missing": 2,
    "file_refs_gitignored": 1,
    "file_refs_ambiguous": 1,
    "imported_copies_drifted": 1,
    "broken_wikilinks": 1,
    "registry_components_missing": 1,
    "relationship_links_repeated": 1,
    "code_files_uncovered": 3,
    "code_files_covered_pct": 40.0,
    "code_names_missing": 1,
    "prose_dashes": 1,
    "prose_arrows": 2,
    "long_sentences": 1,
    "summaries_over_40_words": 1,
    "bullets_over_60_words": 1,
    "lists_over_15_items": 1,
    "notes_with_at_a_glance": 1,
    "table_links_unescaped_pipe": 1,
}


class ChecksTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        # A git copy, so .gitignore rules apply the way they do in a real run.
        cls.work = fixtures.materialize("unit", source=EVAL / "tests" / "fixture")
        cls.metrics = score(cls.work)

    @classmethod
    def tearDownClass(cls):
        shutil.rmtree(cls.work, ignore_errors=True)

    def test_expected_values(self):
        for cid, want in EXPECTED.items():
            with self.subTest(check=cid):
                got = self.metrics[cid]["value"]
                self.assertEqual(got, want, self.metrics[cid].get("examples"))

    def test_every_check_has_a_case(self):
        missing = set(self.metrics) - set(EXPECTED) - {"file_refs_suffix_only", "prose_words"}
        self.assertFalse(missing, f"add fixture cases and EXPECTED entries for {sorted(missing)}")


class CompareTest(unittest.TestCase):
    def report(self, **values):
        meta = {"lower": ("lower", 0), "higher": ("higher", 0.05)}
        return {"metrics": {k: {"value": v, "direction": meta[d][0], "tolerance": meta[d][1], "group": "t",
                                "description": ""} for k, (d, v) in values.items()}}

    def test_regression_directions(self):
        base = self.report(a=("lower", 5), b=("higher", 50.0), c=("lower", 3))
        new = self.report(a=("lower", 6), b=("higher", 49.97), c=("lower", 1))
        rows = {r["id"]: r for r in compare(base, new)}
        self.assertEqual(rows["a"]["verdict"], "WORSE")
        self.assertEqual(rows["b"]["verdict"], "within tolerance")
        self.assertEqual(rows["c"]["verdict"], "better")
        self.assertEqual([r["id"] for r in regressions(compare(base, new))], ["a"])

    def test_validator_kinds_default_to_zero(self):
        base = {"metrics": {"validator.stale_file_ref": {"value": 3, "direction": "info", "group": "validator",
                                                         "description": ""}}}
        rows = compare(base, {"metrics": {}})
        self.assertEqual(rows[0]["new"], 0)
        self.assertEqual(rows[0]["verdict"], "changed")


class NavMetricsTest(unittest.TestCase):
    def fake(self, stdout: str) -> str:
        import os
        import tempfile
        d = Path(tempfile.mkdtemp(prefix="dt-fake-"))
        self.addCleanup(shutil.rmtree, d, True)
        (d / "out.json").write_text(stdout)
        exe = d / "doctrack"
        exe.write_text(f"#!/bin/sh\ncat '{d / 'out.json'}'\n")
        os.chmod(exe, 0o755)
        return str(exe)

    def test_shares_are_scored_and_counts_are_info(self):
        out = ('{"kind":"vault","summary":{"key_symbols":8,"key_symbols_unique":6,'
               '"components":4,"components_with_refs":4,"resolved":10,"missing":1}}')
        metrics, step = nav_metrics(self.fake(out), Path("."))
        self.assertEqual(step["exit_code"], 0)
        self.assertEqual(metrics["nav.key_symbols_unique_pct"]["value"], 75.0)
        self.assertEqual(metrics["nav.key_symbols_unique_pct"]["direction"], "higher")
        self.assertEqual(metrics["nav.components_with_refs_pct"]["value"], 100.0)
        self.assertEqual(metrics["nav.missing"]["direction"], "info")

    def test_a_drop_fails_the_run(self):
        def rep(v):
            return {"metrics": {"nav.key_symbols_unique_pct": {
                "value": v, "direction": "higher", "tolerance": 0, "group": "navigation",
                "description": ""}}}
        self.assertEqual([r["id"] for r in regressions(compare(rep(90.0), rep(89.5)))],
                         ["nav.key_symbols_unique_pct"])

    def test_an_older_doctrack_without_nav_reports_nothing(self):
        metrics, step = nav_metrics(self.fake("unknown command"), Path("."))
        self.assertEqual(metrics, {})


if __name__ == "__main__":
    unittest.main()
