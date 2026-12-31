import { readFile } from 'node:fs/promises';
import { dirname, resolve } from 'node:path';
import type { ApiSchemas } from '../src/components/shared/api';
import { test, expect, unique } from './fixtures';
import { guideShot } from './guides';
import { openPage } from './navigation';
import { origin } from './settings';

// A policy becomes a decision through the assistant, from the document library to the playground
// (DNK-110, DNK-111, DNK-112, DNK-114), on the instance that has a language model. The model is the
// controlled endpoint: it answers what the case records, in turn (scripts/feature-explain.py).
test('a policy becomes a decision through the assistant, then is questioned and tried in the playground', async ({
  explaining,
  admin,
  services,
  messages: m,
  appLocale,
}, testInfo) => {
  const fixtures = resolve(dirname(testInfo.file), '../../../crates/authoring');
  const policy = await readFile(resolve(fixtures, 'eval/credit/policy.md'));
  const proposal = await readFile(resolve(fixtures, 'tests/recorded/credit-good.json'), 'utf8');
  const key = unique('authoring');
  const created = await admin.post('/api/v1/projects', { data: { key, name: 'Salary loans', description: '' } });
  await expect(created).toBeOK();
  const project: ApiSchemas['ProjectResponse'] = await created.json();
  await expect(await admin.put('/api/v1/me/tours/editor')).toBeOK();

  // What the model answers: the proposal, then the answer to a question about it.
  const answer = {
    kind: 'answer',
    text: 'An applicant under 21 is declined: the Eligibility table requires an age from 21 to 65.',
    sources: ['node:Eligibility', 'policy.md#4'],
  };
  const model = `${origin('DONKA_E2E_EXPLAIN_SERVICE_URL')}/cases/${key}`;
  await expect(await services.put(model, { data: { answers: [proposal, JSON.stringify(answer)] } })).toBeOK();

  // 1. The policy goes into the document library, read into sections.
  let page = await openPage(explaining, `/${appLocale}/projects/documents?p=${key}`);
  const uploaded = page.waitForResponse(
    (reply) => reply.url().includes(`/projects/${project.id}/documents`) && reply.request().method() === 'POST',
  );
  await page
    .getByLabel(m.documents.chooseFile, { exact: true })
    .setInputFiles({ name: 'policy.md', mimeType: 'text/markdown', buffer: policy });
  expect((await uploaded).ok()).toBe(true);
  await expect(page.getByText('policy.md', { exact: true }).first()).toBeVisible();

  // 2. A new decision is drafted from it, checked by the engine, and accepted.
  page = await openPage(explaining, `/${appLocale}/projects/decisions?p=${key}`, page);
  await page.getByRole('button', { name: m.assistant.openNew, exact: true }).click();
  const sheet = page.getByRole('dialog', { name: m.assistant.title, exact: true });
  await sheet.getByLabel(m.assistant.key, { exact: true }).fill('credit/salary-loan');
  await sheet.getByRole('checkbox').first().check();
  await sheet
    .getByLabel(m.assistant.request, { exact: true })
    .fill(`Create the salary loan eligibility decision from the policy. [case:${key}]`);
  await guideShot(page, testInfo, 'draft-with-the-assistant', 1);
  await sheet.getByRole('button', { name: m.assistant.ask, exact: true }).click();
  await expect(sheet.getByText(m.assistant.checksPassed, { exact: true })).toBeVisible({ timeout: 60_000 });
  await expect(sheet.getByText(/policy\.md#4/).first()).toBeVisible();
  await expect(
    sheet.getByText('How should self-employed applicants be treated? The policy names them but gives no rule.', {
      exact: true,
    }),
  ).toBeVisible();
  await guideShot(page, testInfo, 'draft-with-the-assistant', 2);
  await testInfo.attach('assistant-proposal', {
    body: await page.screenshot({ fullPage: true, animations: 'disabled' }),
    contentType: 'image/png',
  });
  await sheet.getByRole('button', { name: m.assistant.accept, exact: true }).click();
  await expect(page).toHaveURL(/\/projects\/decision\/?\?/, { timeout: 30_000 });
  const decisions = await admin.get(`/api/v1/projects/${project.id}/decisions`);
  await expect(decisions).toBeOK();
  expect(JSON.stringify(await decisions.json())).toContain('credit/salary-loan');

  // 3. A member asks why an applicant is refused; the answer cites the node and the section.
  await page.getByRole('button', { name: m.assistant.open, exact: true }).click();
  const assistant = page.getByRole('dialog', { name: m.assistant.title, exact: true });
  await assistant
    .getByLabel(m.conversation.question, { exact: true })
    .fill(`Why is an applicant of 20 refused? [case:${key}]`);
  await assistant.getByRole('button', { name: m.conversation.send, exact: true }).click();
  // The answer is streamed (DNK-119), then replaced by the one Studio checked and kept.
  await expect(assistant.getByText(answer.text, { exact: true })).toBeVisible({ timeout: 30_000 });
  await expect(assistant.getByRole('button', { name: m.conversation.send, exact: true })).toBeVisible();
  await expect(assistant.getByText(m.conversation.writing, { exact: true })).toBeHidden();
  // The steps it showed while it worked are gone once the answer is kept.
  await expect(assistant.getByLabel(m.conversation.steps, { exact: true })).toBeHidden();
  await expect(assistant.getByText(/Eligibility/).first()).toBeVisible();

  // The thread took its name from the question it was started with (DNK-126), and the bar that
  // carries it stays on one row at every width: the picker, the button that starts another
  // thread and the actions menu share a top, so the conversation never loses a row of height.
  const picker = assistant.getByRole('button', { name: /Why is an applicant of 20 refused/ });
  await expect(picker).toBeVisible();
  const another = assistant.getByRole('button', { name: m.conversation.threads.new, exact: true });
  const actions = assistant.getByRole('button', { name: m.conversation.threads.actions, exact: true });
  const tops = await Promise.all([picker, another, actions].map(async (one) => (await one.boundingBox())?.y));
  expect(new Set(tops).size, `the thread bar wrapped: ${JSON.stringify(tops)}`).toBe(1);
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);

  // Another thread opens empty beside the first, which keeps its messages.
  await another.click();
  await expect(assistant.getByText(m.conversation.emptyTitle, { exact: true })).toBeVisible();
  await expect(assistant.getByText(answer.text, { exact: true })).toBeHidden();
  await assistant.getByRole('button', { name: m.conversation.threads.untitled, exact: true }).click();
  await assistant.getByRole('menuitem', { name: /Why is an applicant of 20 refused/ }).click();
  await expect(assistant.getByText(answer.text, { exact: true })).toBeVisible();

  await guideShot(page, testInfo, 'draft-with-the-assistant', 3);
  await page.keyboard.press('Escape');
  await expect(assistant).toBeHidden();

  // 4. The playground asks the decision's own form and runs the draft: 20 is declined. A required
  // field's label ends with an asterisk.
  await page.getByRole('button', { name: m.playground.open, exact: true }).click();
  const playground = page.getByRole('dialog', { name: m.playground.title, exact: true });
  const field = (label: string) => playground.getByLabel(new RegExp(`^${label}(?: \\*)?$`));
  await expect(playground.getByText(m.playground.formTitle, { exact: true })).toBeVisible();
  await field(appLocale === 'fr' ? 'Âge' : 'Age').fill('20');
  await field(appLocale === 'fr' ? 'Revenu mensuel net' : 'Net monthly income').fill('2000000');
  await field('loan\\.amount').fill('5000000');
  await field('loan\\.months').fill('24');
  await guideShot(page, testInfo, 'try-in-the-playground', 1);
  await playground.getByRole('button', { name: m.playground.run, exact: true }).click();
  const draft = playground.getByRole('region', { name: m.playground.draft, exact: true });
  await expect(draft).toContainText('"decline"');
  await guideShot(page, testInfo, 'try-in-the-playground', 2);
  // The same form at 35 is approved.
  await field(appLocale === 'fr' ? 'Âge' : 'Age').fill('35');
  await playground.getByRole('button', { name: m.playground.run, exact: true }).click();
  await expect(draft).toContainText('"approve"');
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
  await testInfo.attach('playground', {
    body: await page.screenshot({ fullPage: true, animations: 'disabled' }),
    contentType: 'image/png',
  });

  // Each step is recorded in the audit log, with the model's two calls.
  for (const action of [
    'authoring_document.uploaded',
    'authoring_proposal.requested',
    'authoring_proposal.accepted',
    'authoring_conversation.asked',
  ]) {
    const audit = await admin.get(`/api/v1/projects/${project.id}/audit`, { params: { action } });
    await expect(audit).toBeOK();
    expect((await audit.json()).total, action).toBeGreaterThanOrEqual(1);
  }
  const calls = (await (await services.get(model)).json()).calls;
  expect(calls).toHaveLength(2);
});
