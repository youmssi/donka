#!/usr/bin/env node
// The how-to guides' screens (DNK-115) are taken by the live journeys (apps/web/e2e/guides.ts) in
// English and French. This checks that every step listed in apps/web/e2e/guides.json has its
// picture in both languages, that each file is a PNG, and that no picture is left without a step,
// then writes index.json beside them for the documentation site.
import { Buffer } from "node:buffer";
import console from "node:console";
import { readdir, readFile, writeFile } from "node:fs/promises";
import path from "node:path";
import process from "node:process";
import { fileURLToPath } from "node:url";

export const LOCALES = ["en", "fr"];
const PNG = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);

export function expectedFiles(manifest) {
  const files = [];
  for (const [guide, steps] of Object.entries(manifest)) {
    if (!/^[a-z]+(?:-[a-z]+)*$/.test(guide)) throw new Error(`Invalid guide name: ${guide}`);
    if (!Number.isInteger(steps) || steps < 1) throw new Error(`Invalid step count for ${guide}`);
    for (let step = 1; step <= steps; step += 1) files.push(`${guide}-${step}.png`);
  }
  return files.sort();
}

export async function checkScreens(folder, manifest) {
  const expected = expectedFiles(manifest);
  const problems = [];
  for (const locale of LOCALES) {
    let present = [];
    try {
      present = (await readdir(path.join(folder, locale))).filter((name) => name.endsWith(".png"));
    } catch {
      problems.push(`${locale}: no screens`);
      continue;
    }
    for (const name of expected) {
      if (!present.includes(name)) {
        problems.push(`${locale}/${name}: missing`);
        continue;
      }
      const head = (await readFile(path.join(folder, locale, name))).subarray(0, PNG.length);
      if (!head.equals(PNG)) problems.push(`${locale}/${name}: not a PNG`);
    }
    for (const name of present) {
      if (!expected.includes(name)) problems.push(`${locale}/${name}: not listed in guides.json`);
    }
  }
  return problems;
}

async function main() {
  const folder = process.argv[2];
  if (!folder) throw new Error("Usage: check-guide-screens.mjs <screens folder> [commit]");
  const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
  const manifest = JSON.parse(await readFile(path.join(root, "apps/web/e2e/guides.json"), "utf8"));
  const problems = await checkScreens(folder, manifest);
  if (problems.length > 0) {
    for (const problem of problems) console.error(problem);
    process.exit(1);
  }
  const index = { commit: process.argv[3] ?? null, locales: LOCALES, guides: manifest };
  await writeFile(path.join(folder, "index.json"), `${JSON.stringify(index, null, 2)}\n`);
  console.log(`${expectedFiles(manifest).length * LOCALES.length} guide screens checked`);
}

if (process.argv[1] === fileURLToPath(import.meta.url)) await main();
