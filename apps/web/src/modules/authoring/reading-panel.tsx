'use client';

import { BookOpenCheck, Check, Plus, Trash2 } from 'lucide-react';
import { useFormatter, useTranslations } from 'next-intl';
import { useEffect, useState } from 'react';

import type { ActionError } from '@/components/shared/api';
import { ErrorAlert } from '@/components/shared/error-alert';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Spinner } from '@/components/ui/spinner';
import type { Project } from '@/modules/project';

import { confirmFields, getReading } from './authoring.service';
import type { FieldType, Reading, ReadingField } from './schema';

/** How often a reading in progress is read again. */
const POLL_MS = 2000;
const TYPES: FieldType[] = ['number', 'integer', 'string', 'boolean', 'date'];

export interface ReadingPanelProps {
  project: Project;
  reading: Reading;
  /** A newer state of the reading: its progress, what it found, or its confirmation. */
  onChange: (reading: Reading) => void;
}

/**
 * A reading of the documents, section by section (DNK-122): its progress while it runs (sections,
 * calls and tokens), then the rules each section states and the data they use, which an editor
 * corrects and confirms. The confirmed data become the proposal's input contract.
 */
export function ReadingPanel({ project, reading, onChange }: ReadingPanelProps) {
  const t = useTranslations('reading');
  const [error, setError] = useState<ActionError | null>(null);

  useEffect(() => {
    if (reading.status !== 'reading') return;
    const timer = setTimeout(() => {
      void getReading(project.id, reading.id).then((result) => {
        if (result.ok) onChange(result.data);
        else setError(result.error);
      });
    }, POLL_MS);
    return () => clearTimeout(timer);
  }, [project.id, reading, onChange]);

  return (
    <section className="grid min-w-0 gap-3 rounded-md border p-3" aria-label={t('title')}>
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h3 className="flex items-center gap-2 text-sm font-medium">
          <BookOpenCheck aria-hidden className="size-4" />
          {t('title')}
        </h3>
        <Badge variant={reading.status === 'failed' ? 'destructive' : 'outline'}>{t(`status.${reading.status}`)}</Badge>
      </div>
      <Progress reading={reading} />
      {error ? <ErrorAlert error={error} /> : null}
      {reading.status === 'failed' ? (
        <p className="text-sm text-destructive">{t('failed', { error: reading.error ?? '' })}</p>
      ) : null}
      {reading.sections ? <Sections reading={reading} /> : null}
      {reading.data && (reading.status === 'ready' || reading.status === 'confirmed') ? (
        <FieldsEditor
          key={`${reading.id}-${reading.status}`}
          project={project}
          reading={reading}
          onConfirmed={onChange}
        />
      ) : null}
    </section>
  );
}

function Progress({ reading }: { reading: Reading }) {
  const t = useTranslations('reading');
  const format = useFormatter();
  const total = Math.max(reading.sectionsTotal, 1);
  return (
    <div className="grid gap-1">
      <div
        role="progressbar"
        aria-label={t('progressLabel')}
        aria-valuemin={0}
        aria-valuemax={reading.sectionsTotal}
        aria-valuenow={reading.sectionsRead}
        className="h-1.5 overflow-hidden rounded-full bg-muted"
      >
        <div
          className="h-full bg-primary transition-all"
          style={{ width: `${(reading.sectionsRead / total) * 100}%` }}
        />
      </div>
      <p className="text-xs text-muted-foreground">
        {t('progress', {
          read: reading.sectionsRead,
          total: reading.sectionsTotal,
          calls: reading.calls,
          tokens: format.number(reading.inputTokens + reading.outputTokens),
        })}
        {reading.status === 'reading' ? <Spinner className="ml-2 inline size-3" /> : null}
      </p>
    </div>
  );
}

function Sections({ reading }: { reading: Reading }) {
  const t = useTranslations('reading');
  const sections = reading.sections ?? [];
  const withRules = sections.filter((s) => s.rules.length > 0);
  const without = sections.filter((s) => s.rules.length === 0 && !s.skipped && !s.error);
  const failed = sections.filter((s) => s.error);
  return (
    <div className="grid gap-2">
      <p className="text-sm">{t('found', { rules: reading.rules, sections: withRules.length })}</p>
      <ol className="grid gap-2" aria-label={t('rules')}>
        {withRules.map((section) => (
          <li key={section.reference} className="grid gap-1 rounded-md bg-muted/40 p-2 text-sm">
            <p className="font-medium">
              <span className="font-mono text-xs text-muted-foreground">{section.reference}</span>{' '}
              {section.heading ?? t('untitled')}
            </p>
            <ul className="grid list-disc gap-0.5 pl-5">
              {section.rules.map((rule, index) => (
                <li key={index}>{t('rule', { condition: rule.condition, action: rule.action })}</li>
              ))}
            </ul>
          </li>
        ))}
      </ol>
      {without.length > 0 ? (
        <p className="text-xs text-muted-foreground">
          {t('noRule', { sections: without.map((s) => s.reference).join(', ') })}
        </p>
      ) : null}
      {failed.length > 0 ? (
        <p className="text-xs text-destructive">
          {t('notRead', { sections: failed.map((s) => s.reference).join(', ') })}
        </p>
      ) : null}
    </div>
  );
}

function FieldsEditor({
  project,
  reading,
  onConfirmed,
}: {
  project: Project;
  reading: Reading;
  onConfirmed: (reading: Reading) => void;
}) {
  const t = useTranslations('reading');
  const [fields, setFields] = useState<ReadingField[]>(() => reading.confirmed ?? reading.data ?? []);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<ActionError | null>(null);
  const [edited, setEdited] = useState(false);

  function change(index: number, next: Partial<ReadingField>) {
    setFields((list) => list.map((field, i) => (i === index ? { ...field, ...next } : field)));
    setEdited(true);
  }

  async function confirm() {
    setBusy(true);
    setError(null);
    const result = await confirmFields(project.id, reading.id, fields);
    setBusy(false);
    if (result.ok) {
      setEdited(false);
      onConfirmed(result.data);
    } else setError(result.error);
  }

  const confirmed = reading.status === 'confirmed' && !edited;
  return (
    <fieldset className="grid gap-2">
      <legend className="mb-1 text-sm font-medium">{t('data')}</legend>
      <p className="text-xs text-muted-foreground">{t('dataHint')}</p>
      <ul className="grid gap-2" aria-label={t('data')}>
        {fields.map((field, index) => (
          <li key={index} className="grid gap-2 rounded-md border p-2 sm:grid-cols-[2fr_1fr_1fr_auto]">
            <Input
              aria-label={t('name')}
              className="font-mono"
              value={field.name}
              onChange={(event) => change(index, { name: event.target.value })}
            />
            <Select value={field.type} onValueChange={(type) => change(index, { type: type as FieldType })}>
              <SelectTrigger aria-label={t('type')} className="w-full">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                {TYPES.map((type) => (
                  <SelectItem key={type} value={type}>
                    {t(`types.${type}`)}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
            <Input
              aria-label={t('unit')}
              placeholder={t('unit')}
              value={field.unit ?? ''}
              onChange={(event) => change(index, { unit: event.target.value || null })}
            />
            <Button
              type="button"
              variant="ghost"
              size="icon"
              aria-label={t('remove', { name: field.name })}
              onClick={() => {
                setFields((list) => list.filter((_, i) => i !== index));
                setEdited(true);
              }}
            >
              <Trash2 aria-hidden />
            </Button>
            <Input
              aria-label={t('description')}
              placeholder={t('description')}
              className="sm:col-span-2"
              value={field.description ?? ''}
              onChange={(event) => change(index, { description: event.target.value })}
            />
            <Input
              aria-label={t('values')}
              placeholder={t('valuesHint')}
              className="sm:col-span-2"
              value={(field.values ?? []).join(', ')}
              onChange={(event) =>
                change(index, {
                  values: event.target.value
                    .split(',')
                    .map((v) => v.trim())
                    .filter((v) => v !== ''),
                })
              }
            />
            {field.sections && field.sections.length > 0 ? (
              <p className="text-xs text-muted-foreground sm:col-span-4">
                {t('usedIn', { sections: field.sections.join(', ') })}
              </p>
            ) : null}
          </li>
        ))}
      </ul>
      <div className="flex flex-wrap items-center gap-2">
        <Button
          type="button"
          variant="outline"
          size="sm"
          onClick={() => {
            setFields((list) => [...list, { name: '', type: 'string', values: [], description: '', sections: [] }]);
            setEdited(true);
          }}
        >
          <Plus aria-hidden />
          {t('add')}
        </Button>
        <Button
          type="button"
          size="sm"
          disabled={busy || fields.length === 0 || confirmed}
          onClick={() => void confirm()}
        >
          {busy ? <Spinner /> : <Check aria-hidden />}
          {confirmed ? t('confirmed') : t('confirm')}
        </Button>
      </div>
      {error ? <ErrorAlert error={error} /> : null}
    </fieldset>
  );
}
