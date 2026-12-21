import assert from "node:assert/strict";
import { Buffer } from "node:buffer";
import { mkdtemp, mkdir, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import path from "node:path";
import { describe, it } from "node:test";

import { checkScreens, expectedFiles } from "./check-guide-screens.mjs";

const PNG = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0]);

async function folder(files) {
  const root = await mkdtemp(path.join(tmpdir(), "guide-screens-"));
  for (const [name, content] of Object.entries(files)) {
    await mkdir(path.dirname(path.join(root, name)), { recursive: true });
    await writeFile(path.join(root, name), content);
  }
  return root;
}

describe("guide screens", () => {
  it("lists one file per step", () => {
    assert.deepEqual(expectedFiles({ release: 2, tokens: 1 }), ["release-1.png", "release-2.png", "tokens-1.png"]);
    assert.throws(() => expectedFiles({ Release: 1 }), /Invalid guide name/);
    assert.throws(() => expectedFiles({ release: 0 }), /Invalid step count/);
  });

  it("accepts every step in both languages", async () => {
    const root = await folder({ "en/release-1.png": PNG, "fr/release-1.png": PNG });
    assert.deepEqual(await checkScreens(root, { release: 1 }), []);
  });

  it("reports missing, unlisted and broken pictures", async () => {
    const root = await folder({
      "en/release-1.png": PNG,
      "en/old-1.png": PNG,
      "fr/release-1.png": Buffer.from("not an image"),
    });
    assert.deepEqual(await checkScreens(root, { release: 2 }), [
      "en/release-2.png: missing",
      "en/old-1.png: not listed in guides.json",
      "fr/release-1.png: not a PNG",
      "fr/release-2.png: missing",
    ]);
  });

  it("reports a language with no screens", async () => {
    const root = await folder({ "en/release-1.png": PNG });
    assert.deepEqual(await checkScreens(root, { release: 1 }), ["fr: no screens"]);
  });
});
