#!/usr/bin/env node
/**
 * The public demo's journey, against its live addresses: each service wakes and answers, a
 * visitor signs in to Studio and sees the demo project, a form sent through Fieldkit gets the
 * Runtime's answer, and Studio's decision log holds that decision under the same reference.
 * The first link that fails is named, and the script exits with 1.
 *
 *   DEMO_STUDIO_URL=… DEMO_RUNTIME_URL=… DEMO_FIELDKIT_URL=… node scripts/check-demo.mjs
 *
 * Optional: DEMO_PROJECT (retail-credit), DEMO_FORM (the first form Fieldkit lists),
 * DEMO_PACK (packs/<project>), DEMO_WAKE_SECONDS (240), DEMO_LOG_SECONDS (120).
 */
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

/** The leaves of a JSON Schema's object properties, as Fieldkit names its questions. */
export function questions(schema, prefix = "") {
  const found = [];
  const required = new Set(schema?.required ?? []);
  for (const [name, property] of Object.entries(schema?.properties ?? {})) {
    const path = prefix ? `${prefix}.${name}` : name;
    if (property?.type === "object" && property.properties) {
      for (const inner of questions(property, path)) {
        found.push({
          ...inner,
          required: inner.required && required.has(name),
        });
      }
    } else {
      found.push({ path, required: required.has(name) });
    }
  }
  return found;
}

/** A value of nested JSON at a dotted path; `undefined` when it has none. */
function at(value, path) {
  return path
    .split(".")
    .reduce(
      (node, key) =>
        node === null || typeof node !== "object" ? undefined : node[key],
      value,
    );
}

/**
 * Answers for the form, taken from the first test scenario of the pack that answers every
 * required question: the pack's own fictional applicants, so the journey needs no data of its own.
 */
export function answersFrom(form, scenarios) {
  for (const scenario of scenarios) {
    if (
      !form.every(
        (question) =>
          !question.required || at(scenario.input, question.path) !== undefined,
      )
    ) {
      continue;
    }
    const answers = {};
    for (const question of form) {
      const value = at(scenario.input, question.path);
      if (value !== undefined && value !== null && typeof value !== "object") {
        answers[question.path] = value;
      } else if (Array.isArray(value)) {
        answers[question.path] = value;
      }
    }
    return { scenario: scenario.name, answers };
  }
  return null;
}

/** The `name=value` pairs of a response's cookies, to send back. */
export function cookiesOf(response) {
  return response.headers
    .getSetCookie()
    .map((cookie) => cookie.split(";")[0])
    .join("; ");
}

class Failed extends Error {}

function address(env, name) {
  const raw = (env[name] ?? "").trim().replace(/\/+$/, "");
  if (!/^https?:\/\/[^/\s]+$/.test(raw)) {
    throw new Failed(`${name}: the service's address, without a path`);
  }
  return raw;
}

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

async function call(url, init = {}, timeoutMs = 30_000) {
  try {
    return await fetch(url, {
      ...init,
      signal: AbortSignal.timeout(timeoutMs),
    });
  } catch (error) {
    throw new Failed(`${url}: no answer (${error.message})`);
  }
}

async function json(response, what) {
  if (!response.ok) {
    throw new Failed(
      `${what}: HTTP ${response.status} ${(await response.text()).slice(0, 300)}`,
    );
  }
  return response.json();
}

async function wake(name, url, deadline) {
  for (;;) {
    try {
      const response = await fetch(url, {
        signal: AbortSignal.timeout(20_000),
      });
      if (response.ok) return;
    } catch {
      // Still waking: Koyeb holds or refuses the first requests while the instance starts.
    }
    if (Date.now() > deadline)
      throw new Failed(`${name} did not wake up (${url})`);
    await sleep(5_000);
  }
}

export async function journey(env, log = console.log) {
  const studio = address(env, "DEMO_STUDIO_URL");
  const runtime = address(env, "DEMO_RUNTIME_URL");
  const fieldkit = address(env, "DEMO_FIELDKIT_URL");
  const project = env.DEMO_PROJECT || "retail-credit";
  const root = fileURLToPath(new URL("..", import.meta.url));
  const pack = env.DEMO_PACK || `${root}packs/${project}`;

  const deadline = Date.now() + Number(env.DEMO_WAKE_SECONDS || 240) * 1000;
  await Promise.all([
    wake("Studio", `${studio}/api/v1/health`, deadline),
    wake("The Runtime", `${runtime}/api/health`, deadline),
    wake("Fieldkit", `${fieldkit}/api/health`, deadline),
  ]);
  log("ok   the three services answer");

  const signIn = await call(`${studio}/api/v1/auth/demo`, {
    method: "POST",
    headers: { "x-donka-csrf": "1" },
  });
  await json(signIn, "Studio: Try the demo");
  const session = { cookie: cookiesOf(signIn) };
  const projects = await json(
    await call(`${studio}/api/v1/projects`, { headers: session }),
    "Studio: projects",
  );
  const found = projects.items.find((item) => item.key === project);
  if (!found)
    throw new Failed(`Studio: the visitor does not see the project ${project}`);
  log(`ok   a visitor signs in to Studio and sees ${found.name}`);

  const listed = await json(
    await call(`${fieldkit}/api/forms`),
    "Fieldkit: forms",
  );
  const key = env.DEMO_FORM || listed.forms[0]?.key;
  if (!key || !listed.forms.some((form) => form.key === key)) {
    throw new Failed(`Fieldkit: no form ${key ?? ""} in the portal`);
  }
  const { contract } = await json(
    await call(`${fieldkit}/api/forms/${key}/contract`),
    `Fieldkit: the ${key} contract`,
  );
  const scenarios = JSON.parse(readFileSync(`${pack}/scenarios.json`, "utf8"));
  const filled = answersFrom(questions(contract), scenarios);
  if (filled === null)
    throw new Failed(
      `No scenario of ${pack} answers every required question of ${key}`,
    );
  const sent = await json(
    await call(`${fieldkit}/api/forms/${key}/submissions`, {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({
        answers: filled.answers,
        consent: true,
        locale: "en",
      }),
    }),
    `Fieldkit: sending ${key}`,
  );
  if (!sent.reference || !sent.outcome) {
    throw new Failed(
      `Fieldkit: ${key} was sent but shows no decision (${JSON.stringify(sent).slice(0, 300)})`,
    );
  }
  log(
    `ok   Fieldkit sends ${key} (${filled.scenario}): ${sent.outcome}, reference ${sent.reference}`,
  );

  const until = Date.now() + Number(env.DEMO_LOG_SECONDS || 120) * 1000;
  const search = `${studio}/api/v1/projects/${found.id}/decision-log?reference=${encodeURIComponent(sent.reference)}`;
  for (;;) {
    const page = await json(
      await call(search, { headers: session }),
      "Studio: decision log",
    );
    if (page.total > 0) break;
    if (Date.now() > until)
      throw new Failed(
        `Studio: no decision with reference ${sent.reference} in the decision log`,
      );
    await sleep(5_000);
  }
  log(`ok   Studio's decision log holds ${sent.reference}`);
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  journey(process.env).catch((error) => {
    console.error(
      `fail ${error instanceof Failed ? error.message : error.stack}`,
    );
    process.exit(1);
  });
}
