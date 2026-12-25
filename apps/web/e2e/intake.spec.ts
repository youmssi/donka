import type { ApiSchemas } from '../src/components/shared/api';
import { test, expect, unique } from './fixtures';
import { guideShot } from './guides';
import { openPage } from './navigation';
import { expressionGraph, ruleProject, snapshot, stage, version } from './release-fixtures';
import { required, settings } from './settings';

// A request an applicant sent from Fieldkit reaches Studio's follow-up queue, where a member takes
// it, logs the call and moves it on (DNK-81, DNK-93). Fieldkit's call is made as fieldkit-server
// makes it: the intake route, with the decision-log token an administrator issued for staging.
test('a request sent from Fieldkit is followed up in Studio: owner, call and status', async ({
  context,
  admin,
  services,
  messages: m,
  appLocale,
}, testInfo) => {
  const project = await ruleProject(admin, 'intake');
  const { key, path } = project;
  const added = await admin.post(`${path}/decisions`, { data: { key: 'limit', content: expressionGraph(2) } });
  await expect(added).toBeOK();
  const decision: ApiSchemas['DecisionResponse'] = await added.json();
  await version(admin, `${path}/decisions/${decision.id}`, 'Pre-qualification limit');
  const release = await snapshot(admin, path, 'Pre-qualification');
  await stage(admin, path, release.id);
  const issued = await admin.post('/api/v1/decision-log/tokens', {
    data: { environment: 'staging', name: unique('fieldkit') },
  });
  expect(issued.status()).toBe(201);
  const { token } = (await issued.json()) as { token: string };

  const reference = `FK-${unique('r').slice(-8).toUpperCase()}`;
  const submission = {
    releaseId: release.id,
    decisionKey: 'limit',
    decisionId: crypto.randomUUID(),
    reference,
    mode: 'assisted',
    answers: { input: 12 },
    result: { output: 24 },
    consent: { at: new Date().toISOString(), text: { en: 'We use your answers', fr: 'Nous utilisons vos réponses' } },
    agent: { name: 'Awa Branch', email: 'awa@bank.example' },
    locale: appLocale,
  };
  const sent = await services.post(`${settings().studio}/api/v1/intake/requests`, {
    headers: { Authorization: `Bearer ${token}` },
    data: submission,
  });
  await expect(sent).toBeOK();
  const { id } = (await sent.json()) as { id: string };

  // The queue lists it; opening it shows the follow-up.
  let page = await openPage(context, `/${appLocale}/projects/intake?p=${key}`);
  await expect(page.getByRole('heading', { name: m.intake.title, exact: true })).toBeVisible();
  const row = page.getByRole('link').filter({ hasText: reference });
  await expect(row).toBeVisible({ timeout: 30_000 });
  await guideShot(page, testInfo, 'follow-up-requests', 1);

  // An owner sees who new requests go to (DNK-125).
  await page.getByRole('button', { name: m.assignmentRules.open, exact: true }).click();
  const rules = page.getByRole('dialog', { name: m.assignmentRules.title, exact: true });
  await expect(rules.getByText(m.assignmentRules.addTitle, { exact: true })).toBeVisible();
  await guideShot(page, testInfo, 'follow-up-requests', 3);
  await page.keyboard.press('Escape');
  await expect(rules).toBeHidden();

  await row.click();
  await expect(page).toHaveURL(new RegExp(`r=${id}`));
  await expect(page.getByText(m.intake.followUp, { exact: true })).toBeVisible();

  // The admin takes it…
  const assigned = page.waitForResponse((reply) => reply.request().method() !== 'GET' && reply.url().includes(id));
  await page.getByLabel(m.intake.owner, { exact: true }).click();
  await page.getByRole('option', { name: required('DONKA_E2E_ADMIN_EMAIL'), exact: true }).click();
  expect((await assigned).ok()).toBe(true);
  // …logs a call that reached the applicant…
  await page.getByLabel(m.intake.callOutcome, { exact: true }).click();
  await page.getByRole('option', { name: m.intake.callOutcomes.reached, exact: true }).click();
  const logged = page.waitForResponse((reply) => reply.request().method() === 'POST' && reply.url().includes(id));
  await page.getByRole('button', { name: m.intake.saveCall, exact: true }).click();
  expect((await logged).ok()).toBe(true);
  // …and moves it on to verification.
  const moved = page.waitForResponse((reply) => reply.request().method() !== 'GET' && reply.url().includes(id));
  await page.getByLabel(m.intake.status, { exact: true }).click();
  await page.getByRole('option', { name: m.intake.statuses.in_verification, exact: true }).click();
  expect((await moved).ok()).toBe(true);
  await guideShot(page, testInfo, 'follow-up-requests', 2);
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
  await testInfo.attach('intake-follow-up', {
    body: await page.screenshot({ fullPage: true, animations: 'disabled' }),
    contentType: 'image/png',
  });

  // The queue shows the owner and the new status, and the log keeps each step.
  page = await openPage(context, `/${appLocale}/projects/intake?p=${key}`, page);
  const listed = page.getByRole('row').filter({ hasText: reference });
  await expect(listed).toContainText(m.intake.statuses.in_verification);
  await expect(listed).toContainText(required('DONKA_E2E_ADMIN_EMAIL'));
  for (const action of [
    'intake_request.viewed',
    'intake_request.assigned',
    'intake_call.logged',
    'intake_request.status_changed',
  ]) {
    const audit = await admin.get(`${path}/audit`, { params: { action } });
    await expect(audit).toBeOK();
    expect((await audit.json()).total, action).toBeGreaterThanOrEqual(1);
  }
});
