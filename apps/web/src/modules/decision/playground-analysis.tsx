'use client';

import { useTranslations } from 'next-intl';
import { useEffect, useState } from 'react';

import type { ActionError } from '@/components/shared/api';
import { ErrorAlert } from '@/components/shared/error-alert';
import { Button } from '@/components/ui/button';
import { Field, FieldLabel } from '@/components/ui/field';
import { useModule } from '@/modules/licence';
import type { Project } from '@/modules/project';
import {
  AnalysisResult,
  analysisDates,
  cancelAnalysis,
  getAnalysis,
  startDraftAnalysis,
  type AnalysisJob,
} from '@/modules/release';

export interface PlaygroundAnalysisProps {
  project: Project;
  decisionKey: string;
  /** The editor's draft, saved or not. */
  draft: unknown;
  /** The proposal shown beside it, when one is chosen. */
  proposal: unknown | null;
}

/**
 * The draft, or the proposal beside it, run against the decisions production recorded (DNK-58),
 * with the same job, limits, audit and wording as the production approval's analysis (DNK-56).
 * Owners only; nothing is saved but the run's counts and the identifiers of changed records.
 */
export function PlaygroundAnalysis({ project, decisionKey, draft, proposal }: PlaygroundAnalysisProps) {
  const t = useTranslations('playground');
  const a = useTranslations('approvals.analysis');
  const licensed = useModule('analysis');
  const [subject, setSubject] = useState<'draft' | 'proposal'>('draft');
  const [dates, setDates] = useState(analysisDates);
  const [job, setJob] = useState<AnalysisJob | null>(null);
  const [error, setError] = useState<ActionError | null>(null);
  const [busy, setBusy] = useState(false);
  const active = job?.status === 'queued' || job?.status === 'running';
  // Without a proposal beside the draft, the draft is what runs.
  const runs = proposal ? subject : 'draft';
  const chosen = runs === 'proposal' ? proposal : draft;

  useEffect(() => {
    if (!active || !job) return;
    const timer = setTimeout(() => {
      void getAnalysis(project.id, job.id).then((result) => {
        if (result.ok) setJob(result.data);
        else setError(result.error);
      });
    }, 750);
    return () => clearTimeout(timer);
  }, [active, job, project.id]);

  if (project.role !== 'owner' || !licensed) return null;

  async function run() {
    setBusy(true);
    setError(null);
    const result = await startDraftAnalysis(project.id, {
      decisionKey,
      content: chosen,
      from: `${dates.from}T00:00:00.000Z`,
      until: `${dates.until}T23:59:59.999Z`,
    });
    if (result.ok) setJob(result.data);
    else setError(result.error);
    setBusy(false);
  }

  async function cancel() {
    if (!job) return;
    setBusy(true);
    const result = await cancelAnalysis(project.id, job.id);
    if (result.ok) setJob(result.data);
    else setError(result.error);
    setBusy(false);
  }

  return (
    <section className="grid gap-3 border-t pt-4" aria-labelledby="playground-past">
      <h3 id="playground-past" className="text-sm font-medium">
        {t('pastTitle')}
      </h3>
      <p className="text-sm text-muted-foreground">{t('pastDescription')}</p>
      <p className="text-sm text-muted-foreground">{a('limitation')}</p>
      {error ? <ErrorAlert error={error} /> : null}
      <div className="grid gap-3 sm:grid-cols-3">
        {proposal ? (
          <Field>
            <FieldLabel htmlFor="playground-past-subject">{t('pastSubject')}</FieldLabel>
            <select
              id="playground-past-subject"
              className="h-9 w-full rounded-md border border-input bg-background px-3 text-sm"
              value={runs}
              onChange={(event) => setSubject(event.target.value as 'draft' | 'proposal')}
              disabled={Boolean(active) || busy}
            >
              <option value="draft">{t('draft')}</option>
              <option value="proposal">{t('proposal')}</option>
            </select>
          </Field>
        ) : null}
        <Field>
          <FieldLabel htmlFor="playground-past-from">{a('from')}</FieldLabel>
          <input
            id="playground-past-from"
            type="date"
            className="h-9 w-full rounded-md border border-input bg-background px-3 text-sm"
            value={dates.from}
            onChange={(event) => setDates((current) => ({ ...current, from: event.target.value }))}
            disabled={Boolean(active) || busy}
          />
        </Field>
        <Field>
          <FieldLabel htmlFor="playground-past-until">{a('until')}</FieldLabel>
          <input
            id="playground-past-until"
            type="date"
            className="h-9 w-full rounded-md border border-input bg-background px-3 text-sm"
            value={dates.until}
            onChange={(event) => setDates((current) => ({ ...current, until: event.target.value }))}
            disabled={Boolean(active) || busy}
          />
        </Field>
      </div>
      <div className="flex flex-wrap gap-2">
        <Button onClick={() => void run()} disabled={busy || Boolean(active) || !dates.from || !dates.until}>
          {a('run')}
        </Button>
        {active ? (
          <Button variant="outline" onClick={() => void cancel()} disabled={busy}>
            {a('cancel')}
          </Button>
        ) : null}
      </div>
      {job ? <AnalysisResult job={job} /> : null}
    </section>
  );
}
