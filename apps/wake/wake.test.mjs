import assert from "node:assert/strict";
import { describe, it } from "node:test";

import { addresses, check } from "./wake.mjs";

const env = {
  WAKE_STUDIO_URL: "https://studio.example/",
  WAKE_RUNTIME_URL: "https://runtime.example",
  WAKE_FIELDKIT_URL: "https://fieldkit.example",
};

describe("the wake page", () => {
  it("reads each address and names a missing or wrong one", () => {
    assert.deepEqual(
      addresses(env).map((service) => service.url),
      [
        "https://studio.example",
        "https://runtime.example",
        "https://fieldkit.example",
      ],
    );
    assert.throws(
      () => addresses({ ...env, WAKE_RUNTIME_URL: "" }),
      /WAKE_RUNTIME_URL/,
    );
    assert.throws(
      () => addresses({ ...env, WAKE_FIELDKIT_URL: "http://fieldkit.example" }),
      /WAKE_FIELDKIT_URL/,
    );
    assert.throws(
      () =>
        addresses({
          ...env,
          WAKE_STUDIO_URL: "https://studio.example/sign-in",
        }),
      /WAKE_STUDIO_URL/,
    );
  });

  it("calls each service's health route and is ready only when all three answer", async () => {
    const asked = [];
    const answers = { studio: 200, runtime: 503 };
    const fetcher = async (url) => {
      asked.push(url);
      const host = new URL(url).hostname.split(".")[0];
      if (!(host in answers)) throw new Error("timed out");
      return new Response(answers[host] === 204 ? null : "{}", {
        status: answers[host],
      });
    };
    const waking = await check(addresses(env), fetcher);
    assert.deepEqual(asked.sort(), [
      "https://fieldkit.example/api/health",
      "https://runtime.example/api/health",
      "https://studio.example/api/v1/health",
    ]);
    assert.deepEqual(waking.services, {
      studio: "up",
      runtime: "waking",
      fieldkit: "waking",
    });
    assert.equal(waking.ready, false);
    assert.equal(waking.links.studio, "https://studio.example");

    answers.runtime = 200;
    answers.fieldkit = 204;
    const awake = await check(addresses(env), fetcher);
    assert.equal(awake.ready, true);
  });
});
