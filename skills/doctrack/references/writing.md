# Writing Rules for Vault Notes

Load this file when you write or update a `.doctrack/` note, or run the optional "Rewrite notes for style" pass in SKILL.md. Apply the rules to the note's prose and cite them by number when you explain an edit ("rule 23: cut filler").

The rules cover prose only. Keep frontmatter, headings from [templates.md](templates.md), `[[wikilinks]]`, Mermaid blocks, file paths and code exactly as the templates and `doctrack validate` require.

## Rules that matter most in notes

- **Rule 11.** One name per thing, repeated. A component, symbol or concept keeps the same name in every note, which keeps `[[wikilinks]]`, `doctrack search` and backlinks consistent.
- **Rule 23.** Cut filler. A note is read by agents with limited context, so every sentence should carry a fact.
- **Rule 27.** Name the mechanism. Say which function, file, flag or number does the work, not how the design feels.
- **Rule 28.** One idea per sentence. Split a sentence the reader has to reread.

## Callouts

Obsidian renders `> [!type] Title` blocks as callouts. Two kinds give a note its shape, as in [templates.md](templates.md) "Note Shape for People":

- `> [!abstract] At a glance` opens the note: one to three sentences on what it covers and when to read it.
- `> [!info]- Details: topic` is collapsed until clicked. Put long detail here, such as per-file walkthroughs, edge cases or full option lists, so the note stays short when it opens.

Use the alert kinds sparingly, one or two per note, for text a reader must not miss:

- `[!warning]` for a rule that breaks things when ignored ("Do not call `flush()` from the render loop").
- `[!caution]` for a superseded decision or a deprecated path, with what replaced it.
- `[!note]` for a non-obvious constraint, such as a platform limit.

Don't wrap ordinary explanation in an alert callout, and don't stack callouts.

## Bullets and lists

- One idea per bullet, under 60 words. A bullet that needs two sentences of explanation is a paragraph or a table row.
- When several bullets repeat the same facts (name, file, role), make them a table.
- Keep a list to 15 items or fewer. Split a longer one under headings or turn it into a table.

## Rules

Rule numbers are stable ids. A removed rule leaves a gap.

3. No trailing "-ing" phrases that add no fact ("highlighting...", "ensuring...").
5. No vague attributions ("experts believe"). Name the source or delete.
7. No AI vocabulary: additionally, crucial, delve, enhance, foster, landscape, pivotal, showcase, testament, underscore, vibrant.
8. Say "is" or "has", not "serves as", "stands as", "boasts", "features".
9. No "not just X, but Y". State the point.
10. Don't force ideas into threes.
11. One name per thing. Repeat it.
12. No "from X to Y" unless X and Y sit on a real scale.
13. No em dashes, en dashes, or hyphens used as dashes, and no parentheses in place of them. Use a period or a comma. Parentheses around a flag, a path or a code span are fine, as in "install the skill (`doctrack install-skill --force`)".
14. A colon goes before a list or an example, never mid-sentence as a connector.
15. Don't bold every proper noun or acronym.
16. No bold label and colon that restates its line ("**Performance:** Performance improved..."). A bold lead-in that ends in a period and adds new detail is fine.
17. Sentence case headings, except headings that a template in [templates.md](templates.md) fixes.
18. No decorative emojis.
19. Straight quotes.
20. No chatbot phrases ("I hope this helps!", "Let me know if...").
22. No praise or agreement openers. Respond directly.
23. Cut filler. "In order to" becomes "to". Delete "it is important to note that".
24. One hedge at most: "may".
25. No generic conclusions. State specific plans or facts.
26. No abstract metaphor nouns: substrate, wedge, vector, nexus, primitive, harness, surface, scaffolding, paradigm, ratchet, north star, flywheel. Use the concrete word. "Harness" is fine when it literally means a coding harness such as Claude Code, Codex or Antigravity.
27. Say what it does, not how it feels. Name the mechanism or the number. Cut a sentence that could appear unchanged in another project's docs.
28. One idea per sentence. Split a sentence the reader has to reread.
29. Active voice. Name the actor unless it is unknown or doesn't matter.
30. Cut adverbs or use a stronger verb. Give the number.
31. Use the plain word: "use", not "utilize" or "leverage".
32. No metaphor, aphorism, personified code, or figurative verb where a literal phrase exists.
33. Write whole sentences with their articles and verbs. Spell out arrows and abbreviations.

## Source and license

The rules above are adapted from the `unslop` skill in [cursor/plugins](https://github.com/cursor/plugins) (`pstack/skills/unslop/SKILL.md`), copied on 2026-12-13. Changes: rule 13 allows parentheses around flags, paths and code; rule 17 defers to note templates; rule 26 allows "harness" for coding harnesses; the note-specific sections above are new.

```text
MIT License

Copyright (c) 2026 Lauren Tan

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```
