import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { URL } from "node:url";
import { candidatePlan } from "./candidate-release.mjs";
import { assertCandidateReferencesFree } from "./reject-reused-candidate.mjs";
import { runtimeCandidateDigest } from "./runtime-candidate.mjs";

const source = { ref: "develop", sha: "a".repeat(40) };
const workflow = readFileSync(
  new URL("../.github/workflows/candidate-release.yml", import.meta.url),
  "utf8",
);
const imageWorkflow = readFileSync(
  new URL("../.github/workflows/images.yml", import.meta.url),
  "utf8",
);
const guard = readFileSync(
  new URL("./reject-reused-candidate.mjs", import.meta.url),
  "utf8",
);

test("candidate plan accepts independent SemVer release candidates", () => {
  const plan = candidatePlan({ ...source, version: "1.5.0-rc.1" });
  assert.equal(plan.releaseTag, "v1.5.0-rc.1");
  assert.deepEqual(plan.imageTags, ["1.5.0-rc.1"]);
  assert.equal(plan.assetName, "candidate-1.5.0-rc.1.json");
  assert.equal(plan.sourceCommit, source.sha);
});

test("candidate image plan cannot emit a stable, edge, or latest alias", () => {
  const { imageTags } = candidatePlan({ ...source, version: "0.4.0-rc.12" });
  assert.deepEqual(imageTags, ["0.4.0-rc.12"]);
  assert.equal(
    imageTags.some((tag) => ["edge", "latest", "0.4", "0"].includes(tag)),
    false,
  );
});

test("candidate plan rejects stable, malformed, and padded versions", () => {
  for (const version of [
    "1.5.0",
    "v1.5.0-rc.1",
    "1.5.0-rc.0",
    "01.5.0-rc.1",
    "1.5.0-rc.01",
    "1.5.0-rc.1+build",
  ]) {
    assert.throws(
      () => candidatePlan({ ...source, version }),
      /Candidate version/,
    );
  }
});

test("candidate plan requires the reviewed develop ref and a full commit SHA", () => {
  assert.throws(
    () =>
      candidatePlan({ version: "1.5.0-rc.1", ref: "main", sha: source.sha }),
    /develop/,
  );
  assert.throws(
    () =>
      candidatePlan({
        version: "1.5.0-rc.1",
        ref: "develop",
        sha: "a".repeat(39),
      }),
    /full commit SHA/,
  );
});

test("Studio candidate workflow is manual, requires a signed Runtime candidate, and runs the image checks", () => {
  assert.match(workflow, /workflow_dispatch:/);
  assert.match(workflow, /runtime_version:/);
  assert.match(workflow, /candidate: true/);
  assert.match(workflow, /runtime_digest:/);
  assert.match(workflow, /--latest=false/);
  assert.match(workflow, /isImmutable/);
  assert.match(workflow, /cosign verify/);
  assert.match(workflow, /Reject reused Studio references/);
  assert.ok(
    workflow.indexOf("gh release upload") < workflow.indexOf("draft=false"),
  );
});

test("Studio image metadata emits only the requested candidate tag", () => {
  assert.match(
    imageWorkflow,
    /type=raw,value=\$\{\{ inputs\.version \}\},enable=\$\{\{ inputs\.candidate == true \}\}/,
  );
  assert.match(
    imageWorkflow,
    /type=raw,value=latest,enable=\$\{\{ inputs\.version != '' && inputs\.candidate != true \}\}/,
  );
  assert.match(
    imageWorkflow,
    /type=semver,pattern=\{\{major\}\}\.\{\{minor\}\}[^\n]*inputs\.candidate != true/,
  );
  assert.match(
    imageWorkflow,
    /Prerelease versions must use the signed candidate workflow/,
  );
  // The candidate path's copy of this refusal now lives in the guard, with its own tests.
  assert.match(
    guard,
    /Could not confirm that the candidate image tag is unused/,
  );
});

/** A probe pair where neither reference exists, which is the only case that proceeds. */
const free = {
  tag: { status: 2 },
  manifest: { status: 1, stderr: "manifest unknown" },
};

test("a candidate whose references are both unused proceeds", () => {
  assert.doesNotThrow(() => assertCandidateReferencesFree(free));
  assert.doesNotThrow(() =>
    assertCandidateReferencesFree({
      ...free,
      manifest: { status: 1, stderr: "no such manifest: ..." },
    }),
  );
});

test("a duplicate candidate is refused, by its tag or by its image", () => {
  assert.throws(
    () => assertCandidateReferencesFree({ ...free, tag: { status: 0 } }),
    /release tag already exists/,
  );
  assert.throws(
    () =>
      assertCandidateReferencesFree({
        ...free,
        manifest: { status: 0, stderr: "" },
      }),
    /image tag already exists/,
  );
});

test("a reference that cannot be read as absent fails closed", () => {
  // The repository could not be reached: that is not evidence the tag is free.
  for (const status of [1, 128, null]) {
    assert.throws(
      () => assertCandidateReferencesFree({ ...free, tag: { status } }),
      /Could not confirm that the candidate release tag is unused/,
    );
  }
  // The registry answered something other than "absent": denied, rate limited, silent.
  for (const stderr of [
    "unauthorized: authentication required",
    "toomanyrequests",
    "",
  ]) {
    assert.throws(
      () =>
        assertCandidateReferencesFree({
          ...free,
          manifest: { status: 1, stderr },
        }),
      /Could not confirm that the candidate image tag is unused/,
    );
  }
});

const requested = {
  repository: "youmssi/donka-runtime",
  version: "1.29.0-rc.1",
  releaseTag: "v1.29.0-rc.1",
  image: "ghcr.io/youmssi/donka-runtime",
};
const digest = `sha256:${"b".repeat(64)}`;
/** The Runtime candidate's own signed manifest, as Studio downloads it. */
const signed = {
  repository: requested.repository,
  version: requested.version,
  releaseTag: requested.releaseTag,
  image: { digest, ref: `${requested.image}@${digest}` },
};

test("the digest Studio verifies comes from the manifest it asked for", () => {
  assert.equal(runtimeCandidateDigest(signed, requested), digest);
});

test("a signed manifest that is not the one requested is refused", () => {
  const wrong = [
    { ...signed, repository: "youmssi/donka-cli" },
    { ...signed, version: "1.29.0-rc.2" },
    { ...signed, releaseTag: "v1.28.0-rc.1" },
    {
      ...signed,
      image: { digest: "sha256:beef", ref: `${requested.image}@sha256:beef` },
    },
    // The reference points at another image than the digest names: signature checked on one,
    // built on the other.
    {
      ...signed,
      image: { digest, ref: `ghcr.io/youmssi/donka-studio@${digest}` },
    },
    { ...signed, image: undefined },
    {},
    null,
  ];
  for (const manifest of wrong) {
    assert.throws(
      () => runtimeCandidateDigest(manifest, requested),
      /does not match the requested immutable release/,
    );
  }
});

test("the candidate workflow refuses reused references and checks the manifest it verifies", () => {
  assert.match(workflow, /reject-reused-candidate\.mjs/);
  assert.match(workflow, /runtime-candidate\.mjs/);
  // Both guards run before anything is created or published.
  assert.ok(
    workflow.indexOf("reject-reused-candidate.mjs") <
      workflow.indexOf("Create the Studio candidate draft release"),
  );
  // The digest is established before it is verified, and verified before it is used.
  assert.ok(
    workflow.indexOf("runtime-candidate.mjs") <
      workflow.indexOf("Verify the Runtime candidate digest"),
  );
});
