'use client';

import { CircleAlert, ListTree } from 'lucide-react';
import { useFormatter, useTranslations } from 'next-intl';
import { useEffect, useState } from 'react';

import type { ActionError } from '@/components/shared/api';
import { ErrorAlert } from '@/components/shared/error-alert';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Spinner } from '@/components/ui/spinner';
import type { Project } from '@/modules/project';

import { getReading } from './authoring.service';
import type { Plan, PlanCoverage, PlanDecision, Reading } from './schema';

/** How often a plan being drafted is read again. */
const POLL_MS = 2000;

export interface PlanPanelProps {
  project: Project;
  reading: Reading;
  plan: Plan;
  /** A newer state of the reading, with its plan. */
  onChange: (reading: Reading) => void;
  /** Opens a decision's proposal, to review and accept it. */
  onOpenProposal: (id: string) => void;
}

/**
 * A reading's plan (DNK-123): its rules grouped into decisions, each drafted into a proposal, the
 * conflicts and gaps between documents, and which sections became which rules.
 */
export function PlanPanel({ project, reading, plan, onChange, onOpenProposal }: PlanPanelProps) {
  const t = useTranslations('plan');
  const format = useFormatter();
  const [error, setError] = useState<ActionError | null>(null);

  useEffect(() => {
    if (plan.status !== 'drafting') return;
    const timer = setTimeout(() => {
      void getReading(project.id, reading.id).then((result) => {
        if (result.ok) onChange(result.data);
        else setError(result.error);
      });
    }, POLL_MS);
    return () => clearTimeout(timer);
  }, [project.id, reading, plan.status, onChange]);

  const total = Math.max(plan.decisionsTotal, 1);
  return (
    <section className="grid min-w-0 gap-3 rounded-md border p-3" aria-label={t('title')}>
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h3 className="flex items-center gap-2 text-sm font-medium">
          <ListTree aria-hidden className="size-4" />
          {t('title')}
        </h3>
        <Badge variant={plan.status === 'failed' ? 'destructive' : 'outline'}>{t(`status.${plan.status}`)}</Badge>
      </div>
      {plan.status === 'drafting' ? (
        <div className="grid gap-1">
          <div
            role="progressbar"
            aria-label={t('progressLabel')}
            aria-valuemin={0}
            aria-valuemax={plan.decisionsTotal}
            aria-valuenow={plan.decisionsDrafted}
            className="h-1.5 overflow-hidden rounded-full bg-muted"
          >
            <div
              className="h-full bg-primary transition-all"
              style={{ width: `${(plan.decisionsDrafted / total) * 100}%` }}
            />
          </div>
          <p className="text-xs text-muted-foreground">
            {plan.decisionsTotal === 0
              ? t('grouping')
              : t('progress', { drafted: plan.decisionsDrafted, total: plan.decisionsTotal })}
            <Spinner className="ml-2 inline size-3" />
          </p>
        </div>
      ) : (
        <p className="text-xs text-muted-foreground">
          {t('cost', {
            drafts: plan.drafts,
            tokens: format.number(plan.inputTokens + plan.outputTokens),
            seconds: Math.round(plan.seconds),
          })}
        </p>
      )}
      {error ? <ErrorAlert error={error} /> : null}
      {plan.status === 'failed' ? (
        <p className="text-sm text-destructive">{t('failed', { error: plan.error ?? '' })}</p>
      ) : null}
      {plan.groupingError ? <p className="text-xs text-muted-foreground">{t('groupedAsOne')}</p> : null}
      {plan.decisions ? (
        <Decisions decisions={plan.decisions} drafts={plan.drafts} onOpenProposal={onOpenProposal} />
      ) : null}
      {plan.coverage ? <Coverage coverage={plan.coverage} decisions={plan.decisions ?? []} /> : null}
    </section>
  );
}

function Decisions({
  decisions,
  drafts,
  onOpenProposal,
}: {
  decisions: PlanDecision[];
  drafts: number;
  onOpenProposal: (id: string) => void;
}) {
  const t = useTranslations('plan');
  return (
    <div className="grid gap-2">
      <p className="text-sm font-medium">{t('decisions', { count: decisions.length })}</p>
      <ul className="grid gap-2" aria-label={t('decisionsLabel')}>
        {decisions.map((decision) => {
          const kept = decision.scores[decision.kept];
          return (
            <li key={decision.key} className="grid gap-1 rounded-md bg-muted/40 p-2 text-sm">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <p className="min-w-0">
                  <span className="font-medium">{decision.name}</span>{' '}
                  <span className="font-mono text-xs break-all text-muted-foreground">{decision.key}</span>
                </p>
                {decision.proposalId ? (
                  <Button
                    type="button"
                    size="sm"
                    variant="outline"
                    onClick={() => onOpenProposal(decision.proposalId as string)}
                  >
                    {t('open')}
                  </Button>
                ) : null}
              </div>
              <p className="text-xs text-muted-foreground">
                {t('rules', { count: decision.rules.length })}
                {kept
                  ? ` · ${
                      drafts > 1
                        ? t('kept', { passed: kept.passed, total: kept.total, drafts: decision.scores.length })
                        : t('passes', { passed: kept.passed, total: kept.total })
                    }`
                  : null}
              </p>
              {decision.error ? (
                <p className="text-xs text-destructive">{t('notDrafted', { error: decision.error })}</p>
              ) : null}
              {decision.findings.length > 0 ? (
                <ul className="grid gap-0.5 text-xs" aria-label={t('findings')}>
                  {decision.findings.map((finding, index) => (
                    <li key={index} className="flex items-start gap-1">
                      <CircleAlert aria-hidden className="mt-0.5 size-3 shrink-0 text-amber-600" />
                      <span>
                        {t(`kinds.${finding.kind}`)}: {finding.text}
                      </span>
                    </li>
                  ))}
                </ul>
              ) : null}
            </li>
          );
        })}
      </ul>
    </div>
  );
}

function Coverage({ coverage, decisions }: { coverage: PlanCoverage; decisions: PlanDecision[] }) {
  const t = useTranslations('plan');
  const names = new Map(decisions.map((d) => [d.key, d.name]));
  const withRules = coverage.sections.filter((s) => s.rules.length > 0);
  // The table checks' findings are shown with their decision; here, what is open between the
  // documents and what the drafts asked.
  const questions = coverage.questions.filter(
    (q) => q.kind === 'question' || ((q.kind === 'conflict' || q.kind === 'gap') && !q.decision),
  );
  return (
    <div className="grid gap-2">
      <p className="text-sm font-medium">{t('coverage')}</p>
      <p className="text-xs text-muted-foreground">
        {t('covered', { covered: coverage.covered, total: coverage.withRules })}
      </p>
      <ol className="grid gap-2" aria-label={t('coverageLabel')}>
        {withRules.map((section) => (
          <li key={section.reference} className="grid gap-1 rounded-md border p-2 text-sm">
            <p className="font-medium">
              <span className="font-mono text-xs text-muted-foreground">{section.reference}</span>{' '}
              {section.heading ?? t('untitled')}
            </p>
            <ul className="grid gap-0.5 pl-1 text-xs">
              {section.rules.map((rule, index) => (
                <li key={index} className="grid gap-0.5 sm:grid-cols-[1fr_auto] sm:gap-2">
                  <span>{t('rule', { condition: rule.condition, action: rule.action })}</span>
                  <span className={rule.decision ? 'text-muted-foreground' : 'text-destructive'}>
                    {rule.decision
                      ? `${names.get(rule.decision) ?? rule.decision}${rule.cited ? '' : ` · ${t('notCited')}`}`
                      : t('noDecision')}
                  </span>
                </li>
              ))}
            </ul>
          </li>
        ))}
      </ol>
      {coverage.withoutRules.length > 0 ? (
        <p className="text-xs text-muted-foreground">
          {t('withoutRules', { sections: coverage.withoutRules.join(', ') })}
        </p>
      ) : null}
      {questions.length > 0 ? (
        <div className="grid gap-1">
          <p className="text-sm font-medium">{t('questions')}</p>
          <ul className="grid gap-1 text-sm" aria-label={t('questions')}>
            {questions.map((question, index) => (
              <li key={index} className="grid gap-0.5 rounded-md bg-muted/40 p-2">
                <span className="text-xs text-muted-foreground">
                  {t(`kinds.${question.kind}`)}
                  {question.decision ? ` · ${names.get(question.decision) ?? question.decision}` : ''}
                  {question.sources.length > 0 ? ` · ${question.sources.join(', ')}` : ''}
                </span>
                <span>{question.text}</span>
              </li>
            ))}
          </ul>
        </div>
      ) : null}
    </div>
  );
}
