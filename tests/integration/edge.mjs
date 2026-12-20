// Run after pnpm build. Isolated browser profile, local assets and fake Tauri IPC only.
import { mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { pathToFileURL } from "node:url";
import { spawnSync } from "node:child_process";
import assert from "node:assert/strict";

export function testWindow(harness, query, width, height) {
  const dir = mkdtempSync(join(tmpdir(), "linguadesk-test-"));
  const edge = join(
    process.env["ProgramFiles(x86)"],
    "Microsoft/Edge/Application/msedge.exe",
  );
  const html = readFileSync("dist/index.html", "utf8");
  const asset = (ext) =>
    readFileSync(
      "dist" + html.match(new RegExp('(/assets/[^"]+\\.' + ext + ')"'))[1],
    );
  const path = join(dir, "test.html");

  writeFileSync(
    path,
    `<!doctype html><meta charset="utf-8"><style>${asset("css")}</style>
<div id="root"></div><script>(${harness})();</script>
<script type="module" src="data:text/javascript;base64,${asset("js").toString("base64")}"></script>`,
  );
  const result = spawnSync(
    edge,
    [
      "--headless",
      "--no-first-run",
      "--disable-background-networking",
      "--disable-extensions",
      "--disable-gpu",
      "--user-data-dir=" + join(dir, "profile"),
      `--window-size=${width},${height}`,
      "--virtual-time-budget=8500",
      "--dump-dom",
      pathToFileURL(path).href + "?window=" + query,
    ],
    {
      encoding: "utf8",
      timeout: 30000,
      maxBuffer: 4 * 1024 * 1024,
      windowsHide: true,
    },
  );
  if (result.error) throw result.error;
  assert.equal(
    result.stdout.match(/<body[^>]*data-verdict="([^"]*)"/)?.[1],
    "pass",
  );
}
