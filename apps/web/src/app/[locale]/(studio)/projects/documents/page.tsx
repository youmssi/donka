import type { Metadata } from 'next';
import { getTranslations, setRequestLocale } from 'next-intl/server';

import { DocumentsPage } from '@/modules/documents';

export async function generateMetadata({ params }: PageProps<'/[locale]/projects/documents'>): Promise<Metadata> {
  const { locale } = await params;
  const t = await getTranslations({ locale, namespace: 'project' });
  return { title: t('documents') };
}

export default async function Page({ params }: PageProps<'/[locale]/projects/documents'>) {
  const { locale } = await params;
  setRequestLocale(locale);
  return <DocumentsPage />;
}
