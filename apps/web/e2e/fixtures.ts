import { test as base, expect, type APIRequestContext, type Page, type BrowserContext } from '@playwright/test';
import { createHmac, randomUUID } from 'node:crypto';
import { z } from 'zod';

import en from '../src/messages/en.json';
import fr from '../src/messages/fr.json';
import { origin, required, settings } from './settings';

export type Messages = typeof en;

export interface UiOptions {
  appLocale: 'en' | 'fr';
  theme: 'light' | 'dark';
}
interface Fixtures extends UiOptions {
  messages: typeof en;
  admin: APIRequestContext;
  services: APIRequestContext;
  appearance: void;
  pageErrors: void;
  reviewer: BrowserContext;
  explaining: BrowserContext;
}

async function appearance(context: BrowserContext, theme: UiOptions['theme'], studio = settings().studio) {
  await context.addInitScript(
    ({ origin, value }) => {
      // Editor sandboxes have opaque origins and must not access the app's storage.
      if (window === window.top && location.origin === origin) localStorage.setItem('theme', value);
    },
    { origin: studio, value: theme },
  );
}

// WebKit reports a Next.js router fetch that fails before an answer as an uncaught "access control
// checks" error. In the static export the router probes a page with a HEAD request to the page
// itself (to prefetch a link), then fetches its payload (`?_rsc=` on navigation); either can be cut
// off, by a full page load or while the page stays where it is. Nothing the person sees depends on
// a prefetch. Studio's own requests all go to `/api/`: a failed fetch there, or on another origin,
// still fails the journey. WebKit's message may carry a prefix (an unhandled rejection), so the
// whole message and stack are searched, and the page's own address is not used.
const CANCELLED_FETCH = /Fetch API cannot load (\S+) due to access control checks/;

function routerFetch(text: string, studio: string) {
  const cancelled = CANCELLED_FETCH.exec(text)?.[1];
  if (cancelled === undefined || !URL.canParse(cancelled)) return false;
  const url = new URL(cancelled);
  return url.origin === studio && !url.pathname.startsWith('/api/');
}

function pageErrors(context: BrowserContext, studio = settings().studio) {
  const errors: string[] = [];
  const listen = (page: Page) => {
    page.on('pageerror', (error) => {
      if (!routerFetch(`${error.message}\n${error.stack ?? ''}`, studio)) {
        // The exact message and the page's address, to tell a cut-off router fetch from another failure.
        errors.push(
          `${error.stack ?? error.message}\n    message ${JSON.stringify(error.message)} on page ${page.url()}`,
        );
      }
    });
    // Any Content-Security-Policy violation fails the journey (DNK-85).
    page.on('console', (message) => {
      if (message.type() === 'error' && message.text().includes('Content Security Policy')) {
        errors.push(message.text());
      }
    });
  };
  context.on('page', listen);
  context.pages().forEach(listen);
  return errors;
}

export const test = base.extend<Fixtures>({
  appLocale: ['en', { option: true }],
  theme: ['light', { option: true }],
  storageState: async ({}, run) => run(required('DONKA_E2E_AUTH_FILE')),
  messages: async ({ appLocale }, run) => run(appLocale === 'fr' ? fr : en),
  admin: async ({ playwright }, run) => {
    const api = await playwright.request.newContext({
      baseURL: settings().studio,
      storageState: required('DONKA_E2E_AUTH_FILE'),
      extraHTTPHeaders: { 'x-donka-csrf': '1' },
    });
    try {
      await run(api);
    } finally {
      await api.dispose();
    }
  },
  services: async ({ playwright }, run) => {
    const api = await playwright.request.newContext({ storageState: { cookies: [], origins: [] } });
    try {
      await run(api);
    } finally {
      await api.dispose();
    }
  },
  reviewer: async ({ browser, appLocale, theme }, run, testInfo) => {
    const context = await browser.newContext({
      baseURL: settings().studio,
      storageState: { cookies: [], origins: [] },
      viewport: testInfo.project.use.viewport,
      locale: appLocale,
      colorScheme: theme,
    });
    await appearance(context, theme);
    const errors = pageErrors(context);
    try {
      await run(context);
    } finally {
      await context.close();
      expect(errors, 'No reviewer JavaScript page errors').toEqual([]);
    }
  },
  explaining: async ({ browser, appLocale, theme }, run, testInfo) => {
    const studio = origin('DONKA_E2E_EXPLAIN_STUDIO_URL');
    const context = await browser.newContext({
      baseURL: studio,
      storageState: required('DONKA_E2E_AUTH_FILE'),
      viewport: testInfo.project.use.viewport,
      locale: appLocale,
      colorScheme: theme,
    });
    await appearance(context, theme, studio);
    const errors = pageErrors(context, studio);
    try {
      await run(context);
    } finally {
      await context.close();
      expect(errors, 'No explanation-instance JavaScript page errors').toEqual([]);
    }
  },
  appearance: [
    async ({ context, theme }, run) => {
      await appearance(context, theme);
      await run();
    },
    { auto: true },
  ],
  pageErrors: [
    async ({ context }, run) => {
      const errors = pageErrors(context);
      await run();
      expect(errors, 'No unexpected JavaScript page errors').toEqual([]);
    },
    { auto: true },
  ],
});
export { expect };

export function unique(prefix: string): string {
  const suffix = randomUUID().replaceAll('-', '').slice(0, 16);
  // Project keys are limited to 40 characters. A 64-bit random suffix keeps
  // fixture keys collision resistant without making record references too wide on mobile.
  const prefixLimit = 40 - suffix.length - 1;
  return `${prefix.slice(0, prefixLimit).replace(/-+$/, '')}-${suffix}`;
}

/** Invited/activated account fixture; the journey signs in through the real UI. */
export async function newUser(
  admin: APIRequestContext,
  services: APIRequestContext,
  locale: UiOptions['appLocale'],
  isAdmin = false,
) {
  const email = `${unique('journey')}@donka.local`;
  const password = 'disposable feature journey passphrase';
  await expect(await admin.post('/api/v1/users/invitations', { data: { email, locale, isAdmin } })).toBeOK();
  await expect(
    await admin.post('/api/v1/auth/password-setup', {
      data: { token: await passwordLink(services, email), password },
    }),
  ).toBeOK();
  return { email, password };
}

const mailList = z.object({
  messages: z.array(
    z.object({
      ID: z.string(),
      To: z.array(z.object({ Address: z.string() })),
    }),
  ),
});
const mailBody = z.object({ Text: z.string().optional(), HTML: z.string().optional() });

export async function passwordLink(api: APIRequestContext, email: string, previous?: string): Promise<string> {
  let token: string | undefined;
  await expect
    .poll(
      async () => {
        const list = await api.get(`${settings().mailpit}/api/v1/messages`);
        await expect(list).toBeOK();
        for (const message of mailList.parse(await list.json()).messages) {
          if (!message.To.some((to) => to.Address === email)) continue;
          const response = await api.get(`${settings().mailpit}/api/v1/message/${message.ID}`);
          await expect(response).toBeOK();
          const body = mailBody.parse(await response.json());
          const found = (body.Text ?? body.HTML ?? '').match(/setup-password\/?\?token=([A-Za-z0-9_-]+)/)?.[1];
          if (found && found !== previous) {
            token = found;
            return true;
          }
        }
        return false;
      },
      { timeout: 60_000, message: 'The test recipient receives the invitation/reset in Mailpit' },
    )
    .toBe(true);
  if (!token) throw new Error('The matching password link was not found');
  return token;
}

/** RFC 6238 code (SHA-1, six digits, 30 s) for a base32 key, at `time` seconds. */
export function totp(key: string, time = Date.now() / 1000): string {
  const alphabet = 'ABCDEFGHIJKLMNOPQRSTUVWXYZ234567';
  let bits = '';
  for (const char of key.replace(/=+$/, '')) bits += alphabet.indexOf(char).toString(2).padStart(5, '0');
  const secret = Buffer.from(bits.match(/.{8}/g)?.map((byte) => parseInt(byte, 2)) ?? []);
  const counter = Buffer.alloc(8);
  counter.writeBigUInt64BE(BigInt(Math.floor(time / 30)));
  const mac = createHmac('sha1', secret).update(counter).digest();
  const offset = (mac.at(-1) ?? 0) & 0xf;
  return String((mac.readUInt32BE(offset) & 0x7fffffff) % 1_000_000).padStart(6, '0');
}
