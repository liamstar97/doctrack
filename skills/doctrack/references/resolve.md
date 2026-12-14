# Resolving Vault Merge Conflicts

Load this when `doctrack validate` or `doctrack refresh` reports an `OPEN CONFLICT` or `NEEDS A DECISION`, when a merge leaves conflict blocks in `.doctrack/`, or when the person asks to go through doctrack conflicts.

The merge driver never writes git markers into a note. When both sides changed the same part of a note, it keeps ours, adds a conflict block that shows both versions, and writes a ledger entry in `.doctrack/.conflicts/`. Every step below goes through the `doctrack resolve` commands, so the coverage check runs on each decision. Never edit a conflict block or a ledger file by hand.

## The rule

**The code decides.** Settle a conflict when the merged code shows which version is right. Flag it only when the code can't show it, such as two versions describing different intended behavior that the code doesn't implement yet. A flag covers one part of one note.

## Agent workflow

Run this on your own after a merge or when validate reports open conflicts. It needs no person.

1. Resolve code conflicts first, so the source tree is final.
2. Run `doctrack resolve --auto`. It settles blocks where one side's code references exist and the other's don't.
3. Run `doctrack --json resolve --list` and take each item in turn. Each item has `id`, `note`, `part_title`, `base`, `ours`, `theirs`, the `block` location, and `code` locations that each side points to.
4. Read both versions and the code at the locations given. Open other files the versions mention. Then decide:
   - **One side is right.** `doctrack resolve --apply ID --take ours` or `--take theirs`.
   - **Both are right.** Write the merged text to a file and run `doctrack resolve --apply ID --text FILE`. Keep every fact from both sides: bullets, rows, wikilinks, code references, headings.
   - **The code can't decide.** `doctrack resolve --flag ID --reason "..."`. Say in the reason what each version claims and what the code shows.
   - **You can't finish now.** `doctrack resolve --defer ID --note "..."`.
5. If an apply is refused, it prints the facts the result would lose. Either put them back, or name each one you mean to drop with `--drop FACT` and give `--reason`, such as "src/legacy_store.rs was deleted". Only drop a fact the code shows is wrong.
6. Run `doctrack validate --all --strict` and `doctrack refresh`.

Write merged text by the rules in [writing.md](writing.md). For a `row` part, the text is the single table row. For a `field:KEY` part, the text is YAML that sets the field, such as `summary: Signs people in.` For a section, it is the section body without the heading.

## Interactive mode

Use this when the person asks to go through the open conflicts, or when an item shows `needs_decision: true` and the person is in the conversation. Everything comes from `doctrack --json resolve --list`, so it works in any harness.

Take **one conflict per message**, oldest first. Each message has:

1. The note and the part, with the block's location as `path:line`, such as `.doctrack/features/auth.md:42`.
2. What ours claims and what theirs claims, in plain words, with the branch label of each.
3. What the code shows, with each location as `path:line`, and why that doesn't settle it.
4. Your suggestion and the reason for it.
5. The choices: take ours, take theirs, merge both, or defer.

Use `block.path`, `block.start_line` and each `code` entry's `path` and `start_line` for the links. Give only locations from the list output, so every link opens.

When the person answers, write the decision with `--apply` (ours, theirs, or merged text) or `--defer`, tell them it's done in one line, and move to the next conflict. If an apply is refused, show the facts it would lose and ask whether to keep them or drop them, and for what reason. Stop when the queue is empty, and say how many were settled and how many were deferred.

## Generated notes

A conflict in a note with `generated: true` has a ledger entry and no block. Run the tool that writes the note, then settle the entry with `doctrack resolve --apply ID --text FILE` using the regenerated body.

## Checking a resolution done another way

`doctrack resolve --check BASE OURS THEIRS RESULT [--drop FACT]...` runs the same coverage check on four files and exits 1 when the result loses a fact. Use `-` for BASE when there is none.
