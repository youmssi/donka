import type { ApiSchemas } from '../src/components/shared/api';
import { expect, passwordLink, test, unique } from './fixtures';
import { openPage } from './navigation';
import { expressionGraph, issueToken, ruleProject, snapshot, stage, version, waitLive } from './release-fixtures';
import { origin } from './settings';

/** How long the scheduled policy waits before it is due. */
const WAIT_MS = 25_000;

test('a policy approved for a date takes effect then, and not before', async ({
  context,
  reviewer,
  admin,
  services,
  messages: m,
  appLocale,
}, testInfo) => {
  for (const tour of ['releases', 'environments']) await expect(await admin.put(`/api/v1/me/tours/${tour}`)).toBeOK();
  const project = await ruleProject(admin, 'effective');
  const { path, key } = project;

  // A second owner, because the author of a release cannot approve it.
  const email = `${unique('effective-owner')}@donka.local`;
  const password = 'disposable effective date passphrase';
  await expect(
    await admin.post('/api/v1/users/invitations', { data: { email, locale: appLocale, isAdmin: false } }),
  ).toBeOK();
  await expect(
    await admin.post('/api/v1/auth/password-setup', { data: { token: await passwordLink(services, email), password } }),
  ).toBeOK();
  await expect(await admin.post(`${path}/members`, { data: { email, role: 'owner' } })).toBeOK();
  const ownerPage = await openPage(reviewer, `/${appLocale}/sign-in`);
  await ownerPage.getByLabel(m.signIn.email, { exact: true }).fill(email);
  await ownerPage.getByLabel(m.signIn.password, { exact: true }).fill(password);
  await ownerPage.getByRole('button', { name: m.signIn.submit, exact: true }).click();
  await expect(ownerPage).toHaveURL(new RegExp(`/${appLocale}/?$`));

  /** Asks for production and has the second owner approve it; `effectiveAt` schedules it. */
  async function toProduction(releaseId: string, effectiveAt?: string) {
    const asked = await admin.post(`${path}/approvals`, {
      data: { releaseId, ...(effectiveAt ? { effectiveAt, timeZone: 'Africa/Douala' } : {}) },
    });
    await expect(asked).toBeOK();
    const approval: ApiSchemas['ApprovalResponse'] = await asked.json();
    await expect(
      await reviewer.request.post(`/api/v1/projects/${project.id}/approvals/${approval.id}/approve`, {
        headers: { 'x-donka-csrf': '1' },
      }),
    ).toBeOK();
    return approval;
  }

  // The policy in force: it doubles.
  const added = await admin.post(`${path}/decisions`, { data: { key: 'score', content: expressionGraph(2) } });
  await expect(added).toBeOK();
  const decision: ApiSchemas['DecisionResponse'] = await added.json();
  await version(admin, `${path}/decisions/${decision.id}`, 'Doubles');
  const doubling = await snapshot(admin, path, 'Doubles');
  await stage(admin, path, doubling.id);
  await toProduction(doubling.id);
  await waitLive(admin, path, 'production', doubling.id);

  const runtime = origin('DONKA_E2E_PRODUCTION_RUNTIME_URL');
  const token = await issueToken(admin, path, 'production', 'Effective date verification');
  /** What production decides, or null while the Runtime does not serve this project yet. */
  async function decide(input: number) {
    const response = await services.post(`${runtime}/api/projects/${key}/evaluate/score`, {
      headers: { 'X-Access-Token': token.token },
      data: { context: { input } },
    });
    if (!response.ok()) return null;
    return (await response.json()).result.output as number;
  }
  await expect.poll(async () => decide(10), { timeout: 60_000 }).toBe(20);

  // The policy to come: it triples, from a set instant.
  const saved = await admin.put(`${path}/decisions/${decision.id}`, {
    data: { content: expressionGraph(3), revision: 1 },
  });
  await expect(saved).toBeOK();
  await version(admin, `${path}/decisions/${decision.id}`, 'Triples');
  const tripling = await snapshot(admin, path, 'Triples');
  await stage(admin, path, tripling.id);

  // A schedule an owner changes their mind about: it is cancelled before its instant.
  const nextYear = new Date(Date.now() + 365 * 24 * 3600 * 1000).toISOString();
  await toProduction(tripling.id, nextYear);
  const page = await openPage(context, `/${appLocale}/projects/environments?p=${key}`);
  const production = page.getByRole('region', { name: m.environments.production, exact: true });
  await expect(
    production.getByText(m.environments.scheduledTitle.replace('{version}', tripling.version), { exact: true }),
  ).toBeVisible({ timeout: 30_000 });
  await testInfo.attach('scheduled-release', {
    body: await page.screenshot({ fullPage: true, animations: 'disabled' }),
    contentType: 'image/png',
  });
  // The page never scrolls sideways, including at 390 px.
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);

  await production.getByRole('button', { name: m.environments.cancelSchedule, exact: true }).click();
  await expect(
    production.getByText(m.environments.scheduledTitle.replace('{version}', tripling.version), { exact: true }),
  ).toHaveCount(0, { timeout: 30_000 });
  // Cancelling put the release in force back out: production still doubles.
  await expect.poll(async () => decide(10), { timeout: 60_000 }).toBe(20);

  // Now the real one, due in a few seconds.
  const due = new Date(Date.now() + WAIT_MS).toISOString();
  await toProduction(tripling.id, due);
  // Published, but not in force: the Runtime holds the artifact and keeps deciding as before.
  // Nothing is asked of the page here. It was opened before this schedule existed, so it does
  // not show it, and the panel is proven on the cancelled schedule above; reloading to look
  // again would spend the few seconds this one deliberately has.
  expect(await decide(10)).toBe(20);

  // The instant passes. Nothing is deployed at that moment: the Runtime switches on its own,
  // from the artifact it already holds, which is the point of the whole story.
  await expect.poll(async () => decide(10), { timeout: WAIT_MS + 60_000, intervals: [2_000] }).toBe(30);

  // Scheduling, cancelling and the instant passing are all recorded.
  for (const [action, total] of [
    ['release.scheduled', 2],
    ['release.schedule_cancelled', 1],
    ['release.schedule_applied', 1],
  ] as const) {
    await expect
      .poll(
        async () => {
          const audit = await admin.get(`${path}/audit`, { params: { action } });
          await expect(audit).toBeOK();
          return (await audit.json()).total;
        },
        { timeout: 60_000 },
      )
      .toBe(total);
  }
  // The clock applied it, not a person.
  const applied = await admin.get(`${path}/audit`, { params: { action: 'release.schedule_applied' } });
  expect((await applied.json()).items[0].actor).toBeNull();
});
