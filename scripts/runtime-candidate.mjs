import { readFile } from "node:fs/promises";
import process from "node:process";
import { pathToFileURL } from "node:url";

const scriptUrl = process.argv[1] ? pathToFileURL(process.argv[1]).href : "";
const digestPattern = /^sha256:[a-f0-9]{64}$/;

/**
 * Reads the digest Studio must verify and then build on, from the Runtime candidate's own
 * signed manifest, and refuses any manifest that is not the one asked for.
 *
 * The digest decides which Runtime image the signature is checked against, so a manifest
 * naming another repository, another version, another release or another image must never
 * reach `cosign verify`: it would verify honestly and stage the wrong Runtime.
 */
export function runtimeCandidateDigest(
  manifest,
  { repository, version, releaseTag, image },
) {
  const wrong =
    manifest?.repository !== repository ||
    manifest?.version !== version ||
    manifest?.releaseTag !== releaseTag ||
    !digestPattern.test(manifest?.image?.digest ?? "") ||
    manifest.image.ref !== `${image}@${manifest.image.digest}`;
  if (wrong) {
    throw new Error(
      "Runtime candidate manifest does not match the requested immutable release.",
    );
  }
  return manifest.image.digest;
}

if (import.meta.url === scriptUrl) {
  const { RUNTIME_VERSION, RUNTIME_RELEASE_TAG, RUNTIME_IMAGE } = process.env;
  try {
    const manifest = JSON.parse(await readFile(process.argv[2], "utf8"));
    process.stdout.write(
      runtimeCandidateDigest(manifest, {
        repository: "youmssi/donka-runtime",
        version: RUNTIME_VERSION,
        releaseTag: RUNTIME_RELEASE_TAG,
        image: RUNTIME_IMAGE,
      }),
    );
  } catch (error) {
    process.stderr.write(`::error::${error.message}\n`);
    process.exitCode = 1;
  }
}
