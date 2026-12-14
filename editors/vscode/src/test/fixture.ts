// The same small project as crates/dt-lsp/tests/protocol.rs, with known
// answers. Line numbers in the tests are 0-based.

import * as fs from "fs";
import * as os from "os";
import * as path from "path";

const LIB = `pub struct Index;
impl Index {
    pub fn new() -> Self {
        Index
    }
}
pub struct Cache;
impl Cache {
    pub fn new() -> Self {
        Cache
    }
}
pub fn helper() -> u32 {
    1
}

pub fn undocumented() {}
`;

const NOTE = `---
type: component
files:
  - src/lib.rs
summary: "Builds the index."
aliases:
  - "Index Builder"
---
# Store

Uses \`src/gone.rs\` and links [[other]].

## Key Symbols

- \`Index::new\` in \`src/lib.rs\` makes one.
- \`helper\` in \`src/lib.rs\` counts.
- \`new\` is on two types.
`;

const OTHER = `---
type: concept
summary: "Another note."
---
# Other

Mentions \`helper\` in passing.
`;

/** Writes the project and returns its folder. */
export function writeFixture(serverPath: string): string {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "doctrack-vscode-"));
  const files: Record<string, string> = {
    "src/lib.rs": LIB,
    ".doctrack/components/store.md": NOTE,
    ".doctrack/concepts/other.md": OTHER,
    ".doctrack/.gitignore": ".cache/\n",
    ".vscode/settings.json": JSON.stringify({ "doctrack.server.path": serverPath }, null, 2),
  };
  for (const [rel, body] of Object.entries(files)) {
    const p = path.join(root, rel);
    fs.mkdirSync(path.dirname(p), { recursive: true });
    fs.writeFileSync(p, body);
  }
  return fs.realpathSync(root);
}
