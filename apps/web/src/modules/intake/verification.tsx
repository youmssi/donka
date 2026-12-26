'use client';

import { FileDown, Search, ShieldAlert } from 'lucide-react';
import { useLocale, useTranslations } from 'next-intl';
import { useState } from 'react';
import { toast } from 'sonner';

import type { ActionError } from '@/components/shared/api';
import { ErrorAlert } from '@/components/shared/error-alert';
import { When } from '@/components/shared/format';
import { Alert, AlertDescription } from '@/components/ui/alert';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Checkbox } from '@/components/ui/checkbox';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Textarea } from '@/components/ui/textarea';
import { useCurrentUser } from '@/modules/identity';
import { useMembers, type Project } from '@/modules/project';

import {
  OUTCOMES,
  fieldsOf,
  objectOf,
  valueAt,
  type DocumentCheck,
  type Field,
  type RequestOutcome,
  type Verification as VerificationData,
  type VerificationState,
} from './schema';
import { useVerification } from './useIntake';

const STATE_VARIANT: Record<VerificationState, 'default' | 'secondary' | 'destructive' | 'outline'> = {
  passed: 'default',
  review: 'secondary',
  compliance: 'destructive',
  pending_confirmation: 'outline',
  overridden: 'outline',
};

export function VerificationBadge({ state }: { state: VerificationState | null | undefined }) {
  const t = useTranslations('verification');
  if (!state) return null;
  return <Badge variant={STATE_VARIANT[state]}>{t(`states.${state}`)}</Badge>;
}

/** A value as the officer types it: numbers stay numbers, true and false stay booleans. */
function typed(text: string, declared: unknown): unknown {
  if (typeof declared === 'number') {
    const number = Number(text.replace(/\s/g, '').replace(',', '.'));
    return text.trim() === '' || Number.isNaN(number) ? text : number;
  }
  if (typeof declared === 'boolean') return text === 'true';
  return text;
}

function shown(value: unknown): string {
  if (value === null || value === undefined) return '';
  return typeof value === 'object' ? JSON.stringify(value) : String(value);
}

/**
 * Verification at the branch (DNK-82): the officer finds the customer in the core banking system,
 * records the documents, checks each declared value and has the release decide again; gaps above
 * the product's threshold, or missing documents, send the request to review.
 */
export function Verification({
  project,
  id,
  answers,
  verification,
}: {
  project: Project;
  id: string;
  answers: unknown;
  verification: VerificationData;
}) {
  const t = useTranslations('verification');
  const locale = useLocale() as 'en' | 'fr';
  const me = useCurrentUser();
  const members = useMembers(project.id).data;
  const actions = useVerification(project.id, id);
  const settings = verification.settings;
  const declared = fieldsOf(answers);
  const [values, setValues] = useState<Record<string, string>>(() =>
    Object.fromEntries(declared.map(({ path, value }) => [path, shown(valueAt(verification.verified, path) ?? value)])),
  );
  const [customerNumber, setCustomerNumber] = useState(verification.customerNumber ?? '');
  const [notFound, setNotFound] = useState(false);
  const [documents, setDocuments] = useState<DocumentCheck[]>(() =>
    settings.checklist.map(
      (item) =>
        verification.documents.find((doc) => doc.key === item.key) ?? {
          key: item.key,
          received: false,
          expiresOn: null,
        },
    ),
  );
  const [outcome, setOutcome] = useState<RequestOutcome>('review');
  const [reason, setReason] = useState('');
  const [error, setError] = useState<ActionError | null>(null);
  const canAct = project.role !== 'viewer';
  const emailOf = (userId: string | null | undefined) =>
    (members?.ok ? members.data.find((member) => member.userId === userId)?.email : undefined) ?? '';
  const state = verification.state ?? null;
  const overridable =
    canAct && (state === 'review' || state === 'passed' || (state === 'compliance' && project.role === 'owner'));
  const confirmable = canAct && state === 'pending_confirmation' && verification.overrideBy !== me.id;

  const done = (ok: boolean, failure?: ActionError, message = t('saved')) => {
    if (ok) {
      setError(null);
      toast.success(message);
    } else if (failure) {
      setError(failure);
    }
  };

  const lookUp = async () => {
    const result = await actions.lookup.mutateAsync(customerNumber);
    if (!result.ok) return done(false, result.error);
    setNotFound(!result.data.found);
    if (!result.data.found) return;
    const found = fieldsOf(result.data.fields);
    setValues((current) => {
      const next = { ...current };
      for (const { path, value } of found) next[path] = shown(value);
      return next;
    });
    done(true, undefined, t('prefilled', { count: found.length }));
  };

  const verified = (): Record<string, unknown> =>
    objectOf(declared.map(({ path, value }): Field => ({ path, value: typed(values[path] ?? '', value) })));

  const download = async () => {
    const result = await actions.sheet.mutateAsync(locale);
    if (!result.ok) return done(false, result.error);
    const url = URL.createObjectURL(result.data.blob);
    const link = document.createElement('a');
    link.href = url;
    link.download = result.data.name;
    link.click();
    URL.revokeObjectURL(url);
  };

  return (
    <Card>
      <CardHeader>
        <CardTitle className="flex flex-wrap items-center gap-2">
          {t('title')}
          <VerificationBadge state={state} />
        </CardTitle>
        <CardDescription>{t('description', { percent: settings.gapPercent })}</CardDescription>
      </CardHeader>
      <CardContent className="grid gap-6 text-sm">
        {error ? <ErrorAlert error={error} /> : null}
        {state === 'compliance' ? (
          <Alert variant="destructive">
            <ShieldAlert aria-hidden />
            <AlertDescription>{t('complianceNotice')}</AlertDescription>
          </Alert>
        ) : null}

        {settings.lookupDecision && canAct ? (
          <form
            className="grid gap-2"
            onSubmit={(event) => {
              event.preventDefault();
              void lookUp();
            }}
          >
            <Label htmlFor="verification-customer">{t('customerNumber')}</Label>
            <div className="flex flex-wrap gap-2">
              <Input
                id="verification-customer"
                className="max-w-xs"
                value={customerNumber}
                maxLength={64}
                onChange={(event) => setCustomerNumber(event.target.value)}
              />
              <Button type="submit" variant="outline" disabled={!customerNumber.trim() || actions.lookup.isPending}>
                <Search aria-hidden />
                {t('findCustomer')}
              </Button>
            </div>
            {notFound ? <span className="text-muted-foreground">{t('customerNotFound')}</span> : null}
          </form>
        ) : null}

        {settings.checklist.length > 0 ? (
          <fieldset className="grid gap-2" disabled={!canAct}>
            <legend className="mb-2 font-medium">{t('documents')}</legend>
            {settings.checklist.map((item, index) => {
              const doc = documents[index] ?? { key: item.key, received: false, expiresOn: null };
              const missing = verification.missingDocuments.includes(item.key);
              return (
                <div key={item.key} className="flex flex-wrap items-center gap-3 rounded-md border p-2">
                  <Checkbox
                    id={`document-${item.key}`}
                    checked={doc.received}
                    onCheckedChange={(checked) =>
                      setDocuments((current) =>
                        current.map((d, i) => (i === index ? { ...d, received: checked === true } : d)),
                      )
                    }
                  />
                  <Label htmlFor={`document-${item.key}`} className="font-normal">
                    {item.label}
                    {item.required ? <span className="text-muted-foreground"> · {t('required')}</span> : null}
                  </Label>
                  {item.expires ? (
                    <Input
                      type="date"
                      aria-label={t('expiresOn', { document: item.label })}
                      className="w-fit"
                      value={doc.expiresOn ?? ''}
                      onChange={(event) =>
                        setDocuments((current) =>
                          current.map((d, i) => (i === index ? { ...d, expiresOn: event.target.value || null } : d)),
                        )
                      }
                    />
                  ) : null}
                  {missing && state ? <Badge variant="secondary">{t('missing')}</Badge> : null}
                </div>
              );
            })}
            {canAct ? (
              <Button
                type="button"
                variant="outline"
                size="sm"
                className="w-fit"
                disabled={actions.documents.isPending}
                onClick={() =>
                  void actions.documents
                    .mutateAsync(documents)
                    .then((result) => done(result.ok, result.ok ? undefined : result.error))
                }
              >
                {t('saveDocuments')}
              </Button>
            ) : null}
          </fieldset>
        ) : null}

        <fieldset className="grid gap-2" disabled={!canAct}>
          <legend className="mb-2 font-medium">{t('values')}</legend>
          <div className="grid gap-2 sm:grid-cols-2">
            {declared.map(({ path, value }) => {
              const gap = verification.gaps.find((g) => g.path === path);
              return (
                <div key={path} className="grid gap-1">
                  <Label htmlFor={`verified-${path}`} className="font-mono text-xs break-all">
                    {path}
                  </Label>
                  <Input
                    id={`verified-${path}`}
                    inputMode={typeof value === 'number' ? 'decimal' : undefined}
                    value={values[path] ?? ''}
                    onChange={(event) => setValues((current) => ({ ...current, [path]: event.target.value }))}
                  />
                  <span className="text-xs text-muted-foreground">
                    {t('declared', { value: shown(value) })}
                    {gap ? (
                      <span className={gap.exceeds ? 'text-destructive' : undefined}>
                        {' · '}
                        {gap.percent === null || gap.percent === undefined
                          ? t('differs')
                          : t('gap', { percent: gap.percent })}
                      </span>
                    ) : null}
                  </span>
                </div>
              );
            })}
          </div>
          {canAct ? (
            <Button
              type="button"
              className="w-fit"
              disabled={actions.verify.isPending}
              onClick={() =>
                void actions.verify
                  .mutateAsync(verified())
                  .then((result) => done(result.ok, result.ok ? undefined : result.error, t('verified')))
              }
            >
              {actions.verify.isPending ? t('verifying') : t('verify')}
            </Button>
          ) : null}
        </fieldset>

        {state ? (
          <section className="grid gap-2" aria-label={t('outcome')}>
            <span className="font-medium">{t('outcome')}</span>
            <dl className="grid gap-1">
              <div className="flex flex-wrap gap-2">
                <dt className="text-muted-foreground">{t('verifiedBy')}</dt>
                <dd className="break-all">
                  {emailOf(verification.verifiedBy)}
                  {verification.verifiedAt ? (
                    <>
                      {' · '}
                      <When value={verification.verifiedAt} as="dateTime" />
                    </>
                  ) : null}
                </dd>
              </div>
              {verification.screening ? (
                <div className="flex flex-wrap gap-2">
                  <dt className="text-muted-foreground">{t('screening')}</dt>
                  <dd>{state === 'compliance' ? t('screeningHit') : t('screeningClear')}</dd>
                </div>
              ) : null}
              {verification.releaseId ? (
                <div className="flex flex-wrap gap-2">
                  <dt className="text-muted-foreground">{t('release')}</dt>
                  <dd className="font-mono text-xs break-all">{verification.releaseId}</dd>
                </div>
              ) : null}
              {verification.missingDocuments.length > 0 ? (
                <div className="flex flex-wrap gap-2">
                  <dt className="text-muted-foreground">{t('missingDocuments')}</dt>
                  <dd>
                    {verification.missingDocuments
                      .map((key) => settings.checklist.find((item) => item.key === key)?.label ?? key)
                      .join(', ')}
                  </dd>
                </div>
              ) : null}
            </dl>
            {verification.result !== null && verification.result !== undefined ? (
              <pre className="max-h-64 overflow-auto rounded-md bg-muted/50 p-3 font-mono text-xs">
                {JSON.stringify(verification.result, null, 2)}
              </pre>
            ) : null}
          </section>
        ) : null}

        {verification.overrideOutcome ? (
          <section className="grid gap-1 rounded-md border p-3" aria-label={t('override')}>
            <span className="font-medium">
              {t('overrideTo', { outcome: t(`outcomes.${verification.overrideOutcome}`) })}
            </span>
            {verification.overrideReason ? <p>{verification.overrideReason}</p> : null}
            <span className="text-xs break-all text-muted-foreground">
              {t('overrideBy', { email: emailOf(verification.overrideBy) })}
              {verification.overrideConfirmedBy
                ? ` · ${t('confirmedBy', { email: emailOf(verification.overrideConfirmedBy) })}`
                : ''}
            </span>
            {state === 'pending_confirmation' ? (
              confirmable ? (
                <Button
                  type="button"
                  size="sm"
                  className="mt-2 w-fit"
                  disabled={actions.confirm.isPending}
                  onClick={() =>
                    void actions.confirm
                      .mutateAsync()
                      .then((result) => done(result.ok, result.ok ? undefined : result.error, t('confirmed')))
                  }
                >
                  {t('confirm')}
                </Button>
              ) : (
                <span className="text-muted-foreground">{t('awaitingSecond')}</span>
              )
            ) : null}
          </section>
        ) : null}

        {overridable ? (
          <form
            className="grid gap-2 rounded-md border p-3"
            onSubmit={(event) => {
              event.preventDefault();
              void actions.override.mutateAsync({ outcome, reason }).then((result) => {
                done(result.ok, result.ok ? undefined : result.error);
                if (result.ok) setReason('');
              });
            }}
          >
            <span className="font-medium">{t('overrideTitle')}</span>
            <span className="text-muted-foreground">
              {settings.secondPerson ? t('overrideSecondPerson') : t('overrideHint')}
            </span>
            <Select value={outcome} onValueChange={(value) => setOutcome(value as RequestOutcome)}>
              <SelectTrigger className="w-full" aria-label={t('overrideOutcome')}>
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                {OUTCOMES.map((value) => (
                  <SelectItem key={value} value={value}>
                    {t(`outcomes.${value}`)}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
            <Label htmlFor="verification-reason">{t('reason')}</Label>
            <Textarea
              id="verification-reason"
              value={reason}
              maxLength={2000}
              onChange={(event) => setReason(event.target.value)}
            />
            <Button type="submit" size="sm" className="w-fit" disabled={!reason.trim() || actions.override.isPending}>
              {t('overrideSubmit')}
            </Button>
          </form>
        ) : null}

        <Button
          type="button"
          variant="outline"
          className="w-fit"
          disabled={actions.sheet.isPending}
          onClick={() => void download()}
        >
          <FileDown aria-hidden />
          {t('sheet')}
        </Button>
      </CardContent>
    </Card>
  );
}
