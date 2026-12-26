import type { ApiSchemas } from '../src/components/shared/api';
import { test, expect, unique } from './fixtures';
import { openPage } from './navigation';
import { ruleProject, snapshot, stage, version } from './release-fixtures';
import { settings } from './settings';

/** A graph of one expression node: each key answered by its expression. */
function graph(expressions: Record<string, string>) {
  return {
    nodes: [
      { id: 'input', name: 'Request', type: 'inputNode', position: { x: 0, y: 0 } },
      {
        id: 'calculate',
        name: 'Calculate',
        type: 'expressionNode',
        position: { x: 0, y: 160 },
        content: {
          expressions: Object.entries(expressions).map(([key, value], index) => ({ id: `e${index}`, key, value })),
        },
      },
      { id: 'output', name: 'Response', type: 'outputNode', position: { x: 0, y: 320 } },
    ],
    edges: [
      { id: 'in', sourceId: 'input', targetId: 'calculate' },
      { id: 'out', sourceId: 'calculate', targetId: 'output' },
    ],
  };
}

// An officer verifies a request at the branch (DNK-82): the staging Runtime finds the customer in
// a core banking stand-in, screens the applicant and decides again on the verified values; the
// gap with what was declared sends the request to review, an override keeps it with a reason, a
// screening match sends it to compliance, and the pre-assessment sheet downloads.
test('an officer verifies a request at the branch through the Runtime', async ({
  context,
  admin,
  services,
  messages: m,
  appLocale,
}, testInfo) => {
  const t = m.verification;
  const project = await ruleProject(admin, 'verify');
  const { key, path } = project;
  const decisions = {
    limit: graph({ decision: 'applicant.monthlyIncome >= 400000 ? "approve" : "review"' }),
    'customer-lookup': graph({ 'applicant.monthlyIncome': 'customerNumber == "C-1" ? 380000 : 0' }),
    screening: graph({ hit: 'applicant.name == "Blocked"' }),
  };
  for (const [decisionKey, content] of Object.entries(decisions)) {
    const added = await admin.post(`${path}/decisions`, { data: { key: decisionKey, content } });
    await expect(added).toBeOK();
    const decision: ApiSchemas['DecisionResponse'] = await added.json();
    await version(admin, `${path}/decisions/${decision.id}`, `Verification: ${decisionKey}`);
  }
  const release = await snapshot(admin, path, 'Verification at the branch');
  await stage(admin, path, release.id);

  const issued = await admin.post('/api/v1/decision-log/tokens', {
    data: { environment: 'staging', name: unique('fieldkit') },
  });
  expect(issued.status()).toBe(201);
  const { token } = (await issued.json()) as { token: string };
  const reference = `FK-${unique('v').slice(-8).toUpperCase()}`;
  const sent = await services.post(`${settings().studio}/api/v1/intake/requests`, {
    headers: { Authorization: `Bearer ${token}` },
    data: {
      releaseId: release.id,
      decisionKey: 'limit',
      reference,
      mode: 'self_service',
      answers: { applicant: { monthlyIncome: 450000, name: 'Ada' } },
      result: { decision: 'approve' },
      outcome: 'favourable',
      locale: appLocale,
    },
  });
  await expect(sent).toBeOK();
  const { id } = (await sent.json()) as { id: string };

  // The owner sets how the product is verified, from the queue.
  let page = await openPage(context, `/${appLocale}/projects/intake?p=${key}`);
  await page.getByRole('button', { name: t.settings, exact: true }).click();
  const dialog = page.getByRole('dialog', { name: t.settings });
  await dialog.getByLabel(t.product, { exact: true }).click();
  await page.getByRole('option', { name: 'limit', exact: true }).click();
  await dialog.getByLabel(t.lookupDecision, { exact: true }).click();
  await page.getByRole('option', { name: 'customer-lookup', exact: true }).click();
  await dialog.getByLabel(t.screeningDecision, { exact: true }).click();
  await page.getByRole('option', { name: 'screening', exact: true }).click();
  await dialog.getByRole('button', { name: t.addDocument, exact: true }).click();
  await dialog.getByLabel(t.documentKey, { exact: true }).fill('id');
  await dialog.getByLabel(t.documentLabel, { exact: true }).fill('Identity card');
  await dialog.getByLabel(t.documentExpires, { exact: true }).check();
  const saved = page.waitForResponse(
    (reply) => reply.request().method() === 'PUT' && reply.url().endsWith('/verification-settings'),
  );
  await dialog.getByRole('button', { name: t.saveSettings, exact: true }).click();
  expect((await saved).ok()).toBe(true);
  await expect(dialog).toBeHidden();

  // Saving issued Studio's token; the Runtime accepts it once the environment is published again.
  const lookup = `${path}/requests/${id}/verification/lookup`;
  await expect
    .poll(async () => (await admin.post(lookup, { data: { customerNumber: 'C-1' } })).status(), { timeout: 90_000 })
    .toBe(200);

  // The officer finds the customer, records the identity card and has the release decide again.
  page = await openPage(context, `/${appLocale}/projects/request?p=${key}&r=${id}`, page);
  const card = page.getByText(t.title, { exact: true });
  await expect(card).toBeVisible();
  await page.getByLabel(t.customerNumber, { exact: true }).fill('C-1');
  await page.getByRole('button', { name: t.findCustomer, exact: true }).click();
  await expect(page.getByLabel('applicant.monthlyIncome', { exact: true })).toHaveValue('380000');
  await page.getByRole('checkbox', { name: /Identity card/ }).check();
  await page.getByLabel(t.expiresOn.replace('{document}', 'Identity card'), { exact: true }).fill('2030-01-01');
  const documents = page.waitForResponse(
    (reply) => reply.request().method() === 'PUT' && reply.url().endsWith('/verification/documents'),
  );
  await page.getByRole('button', { name: t.saveDocuments, exact: true }).click();
  expect((await documents).ok()).toBe(true);
  await page.getByRole('button', { name: t.verify, exact: true }).click();
  const badge = (text: string) => page.locator('[data-slot=badge]', { hasText: text });
  await expect(badge(t.states.review)).toBeVisible({ timeout: 30_000 });
  await expect(page.getByText(/15[.,]6 %/)).toBeVisible();
  await expect(page.getByText(/"decision": "review"/)).toBeVisible();
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
  await testInfo.attach('verification-review', {
    body: await page.screenshot({ fullPage: true, animations: 'disabled' }),
    contentType: 'image/png',
  });

  // The officer keeps the favourable result, with a reason.
  await page.getByLabel(t.overrideOutcome, { exact: true }).click();
  await page.getByRole('option', { name: t.outcomes.favourable, exact: true }).click();
  await page.getByLabel(t.reason, { exact: true }).fill('The employer confirmed the salary in writing.');
  await page.getByRole('button', { name: t.overrideSubmit, exact: true }).click();
  await expect(badge(t.states.overridden)).toBeVisible();
  await expect(page.getByText('The employer confirmed the salary in writing.')).toBeVisible();

  // The pre-assessment sheet downloads.
  const download = page.waitForEvent('download');
  await page.getByRole('button', { name: t.sheet, exact: true }).click();
  expect((await download).suggestedFilename()).toMatch(/^pre-assessment-FK-.+\.pdf$/);

  // A screening match sends the request to compliance, without asking the release.
  await page.getByLabel('applicant.name', { exact: true }).fill('Blocked');
  await page.getByRole('button', { name: t.verify, exact: true }).click();
  await expect(badge(t.states.compliance)).toBeVisible({ timeout: 30_000 });
  await expect(page.getByText(t.complianceNotice)).toBeVisible();

  for (const action of [
    'verification_settings.changed',
    'intake_customer.looked_up',
    'intake_documents.recorded',
    'intake_request.verified',
    'intake_request.overridden',
    'intake_sheet.exported',
    'intake_request.screening_hit',
  ]) {
    const audit = await admin.get(`${path}/audit`, { params: { action } });
    await expect(audit).toBeOK();
    expect((await audit.json()).total, action).toBeGreaterThanOrEqual(1);
  }
});
