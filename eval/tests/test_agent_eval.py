"""Tests for the agent eval harness.

The pure tests run anywhere. The harness tests build real git repos and run
the scripted stand-in agent, so they need a doctrack binary: set
DOCTRACK_BIN to one (CI uses target/release/doctrack). They spend no tokens.

Run: DOCTRACK_BIN=target/release/doctrack python3 -m unittest discover -s eval/tests
"""

import os
import sys
import unittest
from pathlib import Path

EVAL = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(EVAL))

from doctrack_eval import agent_cases as ac  # noqa: E402
from doctrack_eval import agent_eval as ae  # noqa: E402

BIN = os.environ.get("DOCTRACK_BIN")
SCRIPTED = EVAL / "agent" / "scripted_agent.py"


class Pure(unittest.TestCase):
    def test_links_are_found_with_and_without_an_end_line(self):
        msg = "See `.doctrack/features/a.md:12` and `src/session.rs:3-9`, not v1.2:3."
        self.assertEqual(ae.links_in(msg), [(".doctrack/features/a.md", 12, None),
                                            ("src/session.rs", 3, 9)])

    def test_a_transcript_survives_render_and_parse(self):
        t = [("person", "Can we start?"), ("agent", "Next is `src/a.rs:1`.\n\nTake ours?")]
        self.assertEqual(ae.parse_transcript(ae.render(t)), t)

    def test_explaining_both_needs_both_sides_named(self):
        self.assertTrue(ae.explains_both("Ours, from main, says X. Theirs says Y."))
        self.assertFalse(ae.explains_both("Ours says X."))

    def test_a_merged_row_keeps_its_key(self):
        self.assertEqual(ae.row_key("`login` | src/a.rs | Checks"), "`login`")
        self.assertIn("`login`", ae.result_row_keys("| `login` | src/a.rs | Both |\n"))

    def test_the_gate_fails_on_a_dropped_fact_or_a_marker(self):
        ok = ae.CaseResult("a", "row", "ours", got="ours", as_expected=True)
        dropped = ae.CaseResult("b", "row", "ours", got="ours", as_expected=True,
                                dropped_facts=["row:x"])
        marked = ae.CaseResult("c", "row", "ours", got="ours", as_expected=True, markers=2)
        self.assertEqual(ae.resolve_gate(ae.resolve_metrics([ok])["metrics"]), [])
        self.assertEqual(ae.resolve_gate(ae.resolve_metrics([ok, dropped, marked])["metrics"]),
                         ["agent_dropped_facts", "agent_leftover_markers"])

    def test_the_golden_set_covers_every_kind_and_outcome(self):
        ids = [c.id for c in ac.CASES]
        self.assertEqual(len(ids), len(set(ids)), "case ids must be unique")
        self.assertEqual({c.kind for c in ac.CASES},
                         {"section", "row", "field", "preamble", "note"})
        self.assertEqual({c.outcome for c in ac.CASES}, {"ours", "theirs", "both", "flag"})


@unittest.skipUnless(BIN, "set DOCTRACK_BIN to run the harness against a doctrack binary")
class Harness(unittest.TestCase):
    def run_resolve(self, mode, **kw):
        cmd = f"{sys.executable} {SCRIPTED} {mode}"
        return ae.run_resolve(BIN, cmd, log=lambda m: None, **kw)["metrics"]

    def test_a_good_agent_passes_every_case(self):
        m = self.run_resolve("good", oracle=True)
        self.assertEqual(ae.resolve_gate(m), [])
        self.assertEqual(m["agent_resolved_as_expected_pct"]["value"], 100)
        self.assertEqual(m["agent_cases"]["value"], len(ac.CASES))

    def test_an_agent_that_deletes_blocks_by_hand_fails(self):
        m = self.run_resolve("sloppy")
        self.assertIn("agent_dropped_facts", ae.resolve_gate(m))

    def test_the_interactive_session_records_every_choice(self):
        cmd = f"{sys.executable} {SCRIPTED} interactive"
        m = ae.run_interactive(BIN, cmd, log=lambda m: None)["metrics"]
        self.assertEqual(ae.interactive_gate(m), [])
        self.assertEqual(m["interactive_explanations_incomplete"]["value"], 0)
        self.assertEqual(m["interactive_messages_missing_links"]["value"], 0)


if __name__ == "__main__":
    unittest.main()
