import assert from "node:assert/strict";
import { createServer } from "node:http";
import { describe, it } from "node:test";

import { answersFrom, journey, questions } from "./check-demo.mjs";

const contract = {
  type: "object",
  required: ["applicant", "loan"],
  properties: {
    applicant: {
      type: "object",
      required: ["age"],
      properties: { age: { type: "integer" }, nickname: { type: "string" } },
    },
    loan: {
      type: "object",
      required: ["amount"],
      properties: { amount: { type: "number" } },
    },
  },
};

function serve(handler) {
  return new Promise((resolve) => {
    const server = createServer(handler).listen(0, "127.0.0.1", () => {
      resolve({
        url: `http://127.0.0.1:${server.address().port}`,
        close: () => server.close(),
      });
    });
  });
}

function reply(response, status, body, headers = {}) {
  response.writeHead(status, {
    "content-type": "application/json",
    ...headers,
  });
  response.end(JSON.stringify(body));
}

describe("the demo journey check", () => {
  it("lists a form's questions and answers them from the first scenario that covers them", () => {
    const form = questions(contract);
    assert.deepEqual(form, [
      { path: "applicant.age", required: true },
      { path: "applicant.nickname", required: false },
      { path: "loan.amount", required: true },
    ]);
    const scenarios = [
      { name: "no loan", input: { applicant: { age: 30 } } },
      {
        name: "full",
        input: {
          applicant: { age: 41 },
          loan: { amount: 5 },
          policy: { rate: 1 },
        },
      },
    ];
    assert.deepEqual(answersFrom(form, scenarios), {
      scenario: "full",
      answers: { "applicant.age": 41, "loan.amount": 5 },
    });
    assert.equal(answersFrom(form, scenarios.slice(0, 1)), null);
  });

  it("runs the whole journey and names the first link that fails", async () => {
    let logged = 0;
    const sent = [];
    const studio = await serve((request, response) => {
      if (request.url === "/api/v1/health")
        return reply(response, 200, { status: "ok" });
      if (request.url === "/api/v1/auth/demo" && request.method === "POST") {
        assert.equal(request.headers["x-donka-csrf"], "1");
        return reply(
          response,
          200,
          {},
          { "set-cookie": "donka_session=s1; HttpOnly; Path=/" },
        );
      }
      assert.equal(request.headers.cookie, "donka_session=s1");
      if (request.url === "/api/v1/projects") {
        return reply(response, 200, {
          items: [{ id: "p1", key: "retail-credit", name: "Retail credit" }],
          total: 1,
        });
      }
      if (request.url === "/api/v1/projects/p1/decision-log?reference=FK-1") {
        logged += 1;
        return reply(response, 200, { items: [], total: logged > 1 ? 1 : 0 });
      }
      return reply(response, 404, {});
    });
    const runtime = await serve((request, response) =>
      reply(response, 200, { status: "ok" }),
    );
    const fieldkit = await serve((request, response) => {
      if (request.url === "/api/health")
        return reply(response, 200, { status: "ok" });
      if (request.url === "/api/forms")
        return reply(response, 200, { forms: [{ key: "loan" }] });
      if (request.url === "/api/forms/loan/contract")
        return reply(response, 200, { contract });
      if (request.url === "/api/forms/loan/submissions") {
        let body = "";
        request.on("data", (chunk) => (body += chunk));
        request.on("end", () => {
          sent.push(JSON.parse(body));
          reply(response, 200, { reference: "FK-1", outcome: "approve" });
        });
        return undefined;
      }
      return reply(response, 404, {});
    });
    const pack = new URL("./fixtures/check-demo", import.meta.url).pathname;
    const env = {
      DEMO_STUDIO_URL: studio.url,
      DEMO_RUNTIME_URL: runtime.url,
      DEMO_FIELDKIT_URL: fieldkit.url,
      DEMO_PACK: pack,
      DEMO_WAKE_SECONDS: "1",
      DEMO_LOG_SECONDS: "30",
    };
    try {
      const lines = [];
      await journey(env, (line) => lines.push(line));
      assert.equal(lines.length, 4);
      assert.match(lines[3], /decision log holds FK-1/);
      assert.deepEqual(sent, [
        {
          answers: { "applicant.age": 41, "loan.amount": 5 },
          consent: true,
          locale: "en",
        },
      ]);

      await assert.rejects(
        journey({ ...env, DEMO_PROJECT: "sme-treasury" }, () => {}),
        /does not see the project sme-treasury/,
      );
      await assert.rejects(
        journey({ ...env, DEMO_FORM: "other" }, () => {}),
        /no form other/,
      );
      await assert.rejects(
        journey({ ...env, DEMO_RUNTIME_URL: "" }, () => {}),
        /DEMO_RUNTIME_URL/,
      );
    } finally {
      studio.close();
      runtime.close();
      fieldkit.close();
    }
  });
});
