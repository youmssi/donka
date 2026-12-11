import type { Metadata } from 'next';
import { getTranslations, setRequestLocale } from 'next-intl/server';

import { RequestPage } from '@/modules/decision-log';

export async function generateMetadata({ params }: PageProps<'/[locale]/projects/request'>): Promise<Metadata> {
  const { locale } = await params;
  const t = await getTranslations({ locale, namespace: 'project' });
  return { title: t('request') };
}

export default async function Page({ params }: PageProps<'/[locale]/projects/request'>) {
  const { locale } = await params;
  setRequestLocale(locale);
  return <RequestPage />;
}
