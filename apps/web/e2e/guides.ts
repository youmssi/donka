import type { Locator, Page, TestInfo } from '@playwright/test';
import { mkdir } from 'node:fs/promises';
import { dirname, join } from 'node:path';

/**
 * The screens of the how-to guides (DNK-115), taken by the live journeys themselves so that a
 * changed screen changes its picture: in English and French, light, at desktop width, when
 * DONKA_GUIDE_SHOTS names the folder. Each file is `<locale>/<guide>-<step>.png`; the steps each
 * guide expects are listed in guides.json, which scripts/check-guide-shots.mjs checks.
 */
const PROJECT = /^chromium-(en|fr)-light-1440$/;

export async function guideShot(
  page: Page,
  testInfo: TestInfo,
  guide: string,
  step: number,
  options: { mask?: Locator[] } = {},
): Promise<void> {
  const folder = process.env.DONKA_GUIDE_SHOTS;
  const locale = PROJECT.exec(testInfo.project.name)?.[1];
  if (!folder || !locale) return;
  const path = join(folder, locale, `${guide}-${step}.png`);
  await mkdir(dirname(path), { recursive: true });
  await page.screenshot({ path, animations: 'disabled', caret: 'hide', mask: options.mask });
}
