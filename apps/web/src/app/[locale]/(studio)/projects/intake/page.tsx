import type { Metadata } from 'next';
import { getTranslations, setRequestLocale } from 'next-intl/server';

import { IntakePage } from '@/modules/intake';

export async function generateMetadata({ params }: PageProps<'/[locale]/projects/intake'>): Promise<Metadata> {
  const { locale } = await params;
  const t = await getTranslations({ locale, namespace: 'project' });
  return { title: t('intake') };
}

export default async function Page({ params }: PageProps<'/[locale]/projects/intake'>) {
  const { locale } = await params;
  setRequestLocale(locale);
  return <IntakePage />;
}
