# doctrack for VS Code

Jump between code and its [doctrack](https://github.com/Imminent-Latency/doctrack) notes. The extension starts `doctrack-lsp` in any workspace with a `.doctrack/` folder. It works in VS Code, Cursor, Antigravity and Windsurf.

## What you get

- A code lens at the top of a documented file and above each documented symbol shows the note count. Click it to open the note, or pick one when there are several.
- Hover on a symbol's declaration name to see its notes, with links to open each one here or in Obsidian.
- Go to definition and find references from code to notes, and from a code ref in a note to the code.
- Code refs in notes are clickable links.
- Workspace symbol search (Ctrl+T or Cmd+T) finds notes by title, alias or file name.
- Diagnostics in notes match `doctrack validate`.
- A status bar item counts the notes for the open file. Click it to open them.
- **doctrack: Open in Obsidian** opens the current note, or the notes for the current file, in Obsidian. Obsidian must have opened the `.doctrack` folder as a vault once.

## Setup

Install `doctrack-lsp` with the doctrack installer:

```sh
npx github:Imminent-Latency/doctrack
```

The extension looks for `doctrack-lsp` on `PATH`, then in `~/.local/bin`. Set `doctrack.server.path` to use another binary. Run **doctrack: Restart language server** after you upgrade it.

## Development

```sh
npm ci
npm run compile
# Needs a built doctrack-lsp: cargo build -p dt-lsp from the repository root.
npm test
```

`npm test` downloads a test copy of VS Code, opens a small fixture project and checks hover, go to definition, the code lens, the note count and the Obsidian command. On Linux without a display, run it under `xvfb-run -a`.
