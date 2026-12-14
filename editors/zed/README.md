# doctrack for Zed

Starts `doctrack-lsp` next to your usual language server, so you can jump between code and its [doctrack](https://github.com/Imminent-Latency/doctrack) notes in Zed.

## What you get

- Hover on a symbol to see the notes that name it, with links to each note.
- Go to definition and find references from code to notes, and from a code ref in a note to the code.
- Code refs in notes are clickable links.
- Project symbol search finds notes by title, alias or file name.
- Diagnostics in notes match `doctrack validate`.

Zed does not support `window/showDocument`, so the code lens command and the Open in Obsidian command can't open anything. Use hover links and find references instead.

## Setup

Install `doctrack-lsp` with the doctrack installer:

```sh
npx github:Imminent-Latency/doctrack
```

The extension looks for `doctrack-lsp` on the project's `PATH`, then in `~/.local/bin`. To use another binary, add this to your Zed settings:

```json
{
  "lsp": {
    "doctrack-lsp": {
      "binary": { "path": "/path/to/doctrack-lsp" }
    }
  }
}
```

If a language has its own `language_servers` list in your settings, add `"doctrack-lsp"` to it, or keep `"..."` in the list so Zed starts every available server.

## Development

Install the Rust target once with `rustup target add wasm32-wasip1`. Then in Zed, run **zed: install dev extension** and pick this folder. `cargo test` runs the unit tests on the host.

## Release checklist

Zed has no test runner for extensions, so check these by hand before each release. Use the doctrack repository itself as the project, with a fresh `doctrack-lsp` from `cargo build --release`.

1. Install this folder as a dev extension. Open `crates/dt-lsp/src/nav.rs`. **zed: open language server logs** lists `doctrack-lsp` as running.
2. Hover on `fn naming`. The hover lists Editor Navigation with its line.
3. Click the note link in that hover. Zed opens `editor-navigation.md`. Write down whether it lands on the right line, because Zed may ignore the `#L` fragment in a file link.
4. Run go to definition on `naming` in code. Zed offers the note.
5. Run find references on `naming`. The list includes `.doctrack/components/dt-lsp/editor-navigation.md`.
6. Open `.doctrack/components/dt-lsp/editor-navigation.md`. Cmd-click (Ctrl-click) a code ref under Key Symbols. Zed opens the code file at the symbol.
7. Hover on a code ref in that note. The hover says where it resolves.
8. Change a code ref to a file that does not exist and save. A diagnostic appears on that ref. Undo the change.
9. Run project symbol search for `Editor Navigation`. The note is in the results.
10. Check whether Zed shows code lenses. If it does, note what a click does, since Zed has no `window/showDocument`.
