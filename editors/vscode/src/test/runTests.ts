// Downloads a test copy of VS Code, opens the fixture project in it with
// only this extension loaded, and runs the suite in ./suite.

import * as fs from "fs";
import * as path from "path";
import { runTests } from "@vscode/test-electron";
import { writeFixture } from "./fixture";

async function main(): Promise<void> {
  const extensionDevelopmentPath = path.resolve(__dirname, "../..");
  const extensionTestsPath = path.resolve(__dirname, "./suite/index");
  const server = path.resolve(
    process.env.DOCTRACK_LSP ?? path.join(extensionDevelopmentPath, "../../target/debug/doctrack-lsp"),
  );
  if (!fs.existsSync(server)) {
    throw new Error(`doctrack-lsp not found at ${server}. Run cargo build first or set DOCTRACK_LSP.`);
  }
  const project = writeFixture(server);
  try {
    await runTests({
      version: process.env.VSCODE_TEST_VERSION ?? "stable",
      extensionDevelopmentPath,
      extensionTestsPath,
      launchArgs: [project, "--disable-extensions", "--disable-workspace-trust"],
      extensionTestsEnv: { DOCTRACK_FIXTURE: project },
    });
  } finally {
    fs.rmSync(project, { recursive: true, force: true });
  }
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
