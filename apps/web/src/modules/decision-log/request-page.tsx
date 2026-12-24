'use client';

import { Eye } from 'lucide-react';
import { useSearchParams } from 'next/navigation';
import { useLocale, useTranslations } from 'next-intl';

import { ErrorAlert } from '@/components/shared/error-alert';
import { When } from '@/components/shared/format';
import { PageHeader } from '@/components/shared/layout/page-header';
import { PageSkeleton } from '@/components/shared/page-skeleton';
import { Alert, AlertDescription } from '@/components/ui/alert';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Link } from '@/i18n/navigation';
import { FollowUp, Verification } from '@/modules/intake';
import { ProjectFrame, projectHref, recordHref, type Project } from '@/modules/project';

import { EnvironmentBadge } from './decision-log-page';
import { Detail, JsonCard } from './record-page';
import type { IntakeRequest } from './schema';
import { useRequest } from './useDecisionLog';

/** One request sent from Fieldkit: what was answered, by whom, and what the Runtime decided. */
export function RequestPage() {
  const id = useSearchParams().get('r') ?? '';
  return (
    <ProjectFrame section="request" header={() => null}>
      {(project) => <RequestView project={project} id={id} />}
    </ProjectFrame>
  );
}

function RequestView({ project, id }: { project: Project; id: string }) {
  const t = useTranslations('decisionLog');
  const common = useTranslations('common');
  const query = useRequest(project.id, id);
  const result = query.data;

  if (!id || (result && !result.ok && result.error.code === 'REQUEST_NOT_FOUND')) {
    return (
      <div className="grid gap-4">
        <ErrorAlert error={{ code: 'REQUEST_NOT_FOUND' }} title={t('requestNotFoundTitle')} />
        <Button asChild variant="outline" className="w-fit">
          <Link href={projectHref('intake', project.key)}>{t('backToQueue')}</Link>
        </Button>
      </div>
    );
  }
  if (!result) return <PageSkeleton />;
  if (!result.ok) {
    return (
      <ErrorAlert
        error={result.error}
        action={
          <Button variant="outline" size="sm" className="mt-2" onClick={() => void query.refetch()}>
            {common('retry')}
          </Button>
        }
      />
    );
  }

  const request = result.data;
  return (
    <div className="grid min-w-0 gap-6">
      <PageHeader
        title={request.reference}
        description={t('requestOf', { key: request.decisionKey })}
        badges={<Badge variant="secondary">{request.mode === 'assisted' ? t('assisted') : t('selfService')}</Badge>}
        actions={
          request.decisionId ? (
            <Button asChild variant="outline">
              <Link href={recordHref(project.key, request.decisionId)}>{t('openRecord')}</Link>
            </Button>
          ) : null
        }
      />
      <Alert>
        <Eye aria-hidden />
        <AlertDescription>{t('requestAudited')}</AlertDescription>
      </Alert>
      <div className="grid items-start gap-6 lg:grid-cols-3">
        <div className="grid min-w-0 gap-6">
          <RequestSummary request={request} />
          <FollowUp project={project} id={request.id} />
        </div>
        <div className="grid min-w-0 gap-6 lg:col-span-2">
          <Verification
            project={project}
            id={request.id}
            answers={request.answers}
            verification={request.verification}
          />
          <JsonCard title={t('answers')} description={t('answersDescription')} value={request.answers} />
          <JsonCard title={t('output')} description={t('outputDescription')} value={request.result} />
        </div>
      </div>
    </div>
  );
}

interface Consent {
  at?: string;
  text?: Partial<Record<'en' | 'fr', string>>;
}

interface Callback {
  phone?: string;
  consent?: Consent;
}

interface Agent {
  name?: string;
  email?: string;
}

function RequestSummary({ request }: { request: IntakeRequest }) {
  const t = useTranslations('decisionLog');
  const locale = useLocale() as 'en' | 'fr';
  const consent = (request.consent ?? null) as Consent | null;
  const agent = (request.agent ?? null) as Agent | null;
  const callback = (request.callback ?? null) as Callback | null;
  return (
    <Card>
      <CardHeader>
        <CardTitle>{t('summary')}</CardTitle>
      </CardHeader>
      <CardContent>
        <dl className="grid gap-3 text-sm">
          <Detail label={t('decision')}>
            <span className="font-mono">{request.decisionKey}</span>
          </Detail>
          <Detail label={t('reference')}>{request.reference}</Detail>
          <Detail label={t('filledBy')}>
            {agent ? (
              <span className="break-all">{[agent.name, agent.email].filter(Boolean).join(' · ')}</span>
            ) : (
              t('selfService')
            )}
          </Detail>
          <Detail label={t('environment')}>
            <EnvironmentBadge environment={request.environment} />
          </Detail>
          <Detail label={t('received')}>
            <When value={request.receivedAt} as="dateTime" />
          </Detail>
          <Detail label={t('consent')}>
            {consent?.at ? (
              <span className="grid gap-1">
                <When value={consent.at} as="dateTime" />
                {consent.text?.[locale] ? (
                  <span className="text-muted-foreground">{t('consentText', { text: consent.text[locale] })}</span>
                ) : null}
              </span>
            ) : (
              <span className="text-muted-foreground">{t('noConsent')}</span>
            )}
          </Detail>
          <Detail label={t('callback')}>
            <CallbackDetail request={request} callback={callback} locale={locale} />
          </Detail>
          <Detail label={t('requestId')}>
            <span className="font-mono text-xs break-all">{request.id}</span>
          </Detail>
        </dl>
      </CardContent>
    </Card>
  );
}

/** The number the applicant left for a call back, the consent they gave, and when it goes. */
function CallbackDetail({
  request,
  callback,
  locale,
}: {
  request: IntakeRequest;
  callback: Callback | null;
  locale: 'en' | 'fr';
}) {
  const t = useTranslations('decisionLog');
  if (callback?.phone) {
    const consent = callback.consent;
    return (
      <span className="grid gap-1">
        <a
          className="font-mono break-all underline-offset-4 hover:underline"
          href={`tel:${callback.phone.replace(/[^+\d]/g, '')}`}
        >
          {callback.phone}
        </a>
        {consent?.at ? <When value={consent.at} as="dateTime" /> : null}
        {consent?.text?.[locale] ? (
          <span className="text-muted-foreground">{t('consentText', { text: consent.text[locale] })}</span>
        ) : null}
        {request.callbackEraseAt ? (
          <span className="text-muted-foreground">
            {t('callbackErases')} <When value={request.callbackEraseAt} as="dateTime" />
          </span>
        ) : null}
      </span>
    );
  }
  if (request.callbackErasedAt) {
    return (
      <span className="text-muted-foreground">
        {t('callbackErased')} <When value={request.callbackErasedAt} as="dateTime" />
      </span>
    );
  }
  return <span className="text-muted-foreground">{t('noCallback')}</span>;
}
