'use client';

import { FlaskConical } from 'lucide-react';
import { useLocale, useTranslations } from 'next-intl';
import { useEffect, useMemo, useState } from 'react';

import type { ActionError } from '@/components/shared/api';
import { ErrorAlert } from '@/components/shared/error-alert';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Checkbox } from '@/components/ui/checkbox';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Sheet, SheetContent, SheetDescription, SheetHeader, SheetTitle, SheetTrigger } from '@/components/ui/sheet';
import { Spinner } from '@/components/ui/spinner';
import { Textarea } from '@/components/ui/textarea';
import { getProposal, listProposals, type Proposal } from '@/modules/authoring';
import { useModule } from '@/modules/licence';
import type { Project } from '@/modules/project';

import {
  readInputSchema,
  readPresentation,
  schemaToFields,
  type InputField,
  type Presentation,
  type Texts,
} from './contract';
import { simulateDecision } from './decision.service';
import { PlaygroundAnalysis } from './playground-analysis';
import { connectorNodes, contextOf, resultWording, traceSteps, visibleFields, type Answers } from './playground';
import type { SimulationResult } from './schema';

export interface PlaygroundSheetProps {
  project: Project;
  decision: { id: string; key: string };
  /** The editor's graph, saved or not: what the draft column runs. */
  graph: unknown;
}

type Run = { ok: true; data: SimulationResult } | { ok: false; error: ActionError };

/**
 * The playground (DNK-114): the decision's input taken through its form, as Fieldkit asks it,
 * connector responses set by hand for the run, and a proposal run beside the draft on the same
 * input. Everything runs through the simulator; nothing is saved.
 */
export function PlaygroundSheet(props: PlaygroundSheetProps) {
  const t = useTranslations('playground');
  const [open, setOpen] = useState(false);
  return (
    <Sheet open={open} onOpenChange={setOpen}>
      <SheetTrigger asChild>
        <Button variant="outline" size="sm">
          <FlaskConical aria-hidden />
          {t('open')}
        </Button>
      </SheetTrigger>
      <SheetContent className="w-full gap-0 sm:max-w-3xl">
        <SheetHeader className="border-b">
          <SheetTitle>{t('title')}</SheetTitle>
          <SheetDescription>{t('description')}</SheetDescription>
        </SheetHeader>
        <div className="grid flex-1 content-start gap-5 overflow-y-auto p-4">
          {open ? <Playground {...props} /> : null}
        </div>
      </SheetContent>
    </Sheet>
  );
}

function text(texts: Texts, locale: string): string {
  return (locale.startsWith('fr') ? texts.fr : texts.en) || texts.en || texts.fr;
}

function Playground({ project, decision, graph }: PlaygroundSheetProps) {
  const t = useTranslations('playground');
  const locale = useLocale();
  const authoring = useModule('authoring');
  const schema = useMemo(() => readInputSchema(graph), [graph]);
  const fields = useMemo(() => (schema ? (schemaToFields(schema) ?? []) : []), [schema]);
  const presentation = useMemo(() => readPresentation(schema, fields), [schema, fields]);
  const connectors = useMemo(() => connectorNodes(graph), [graph]);

  const [answers, setAnswers] = useState<Answers>({});
  const [json, setJson] = useState('{}');
  const [byHand, setByHand] = useState<Record<string, string>>({});
  const [proposals, setProposals] = useState<Proposal[] | null>(null);
  const [compare, setCompare] = useState<string>('');
  const [proposal, setProposal] = useState<Proposal | null>(null);
  const [running, setRunning] = useState(false);
  const [invalid, setInvalid] = useState<string | null>(null);
  const [runs, setRuns] = useState<{ draft: Run; proposal: Run | null } | null>(null);

  // The ready proposals for this decision, to run beside the draft.
  useEffect(() => {
    if (!authoring) return;
    let cancelled = false;
    void listProposals(project.id, decision.key).then((result) => {
      if (cancelled || !result.ok) return;
      setProposals(result.data.filter((item) => item.status === 'ready') as Proposal[]);
    });
    return () => {
      cancelled = true;
    };
  }, [authoring, project.id, decision.key]);

  useEffect(() => {
    if (!compare) return;
    let cancelled = false;
    void getProposal(project.id, compare).then((result) => {
      if (!cancelled && result.ok) setProposal(result.data);
    });
    return () => {
      cancelled = true;
    };
  }, [project.id, compare]);

  async function run() {
    setInvalid(null);
    let context: unknown;
    if (fields.length > 0) {
      context = contextOf(fields, answers);
    } else {
      try {
        context = JSON.parse(json);
      } catch {
        setInvalid(t('invalidJson', { what: t('input') }));
        return;
      }
    }
    const responses: Record<string, unknown> = {};
    for (const [id, value] of Object.entries(byHand)) {
      try {
        responses[id] = JSON.parse(value);
      } catch {
        setInvalid(t('invalidJson', { what: connectors.find((c) => c.id === id)?.name ?? id }));
        return;
      }
    }
    const set = Object.keys(responses).length > 0 ? responses : undefined;
    setRunning(true);
    const proposed = compare && proposal?.proposal ? proposal.proposal.graph : null;
    const [draft, other] = await Promise.all([
      simulateDecision(project.id, decision.id, graph, context, set),
      proposed ? simulateDecision(project.id, decision.id, proposed, context, set) : Promise.resolve(null),
    ]);
    setRunning(false);
    setRuns({ draft, proposal: other });
  }

  return (
    <>
      <section className="grid gap-3" aria-labelledby="playground-input">
        <h3 id="playground-input" className="text-sm font-medium">
          {fields.length > 0 ? t('formTitle') : t('input')}
        </h3>
        {fields.length > 0 ? (
          <FormInput
            fields={fields}
            presentation={presentation}
            answers={answers}
            onChange={setAnswers}
            locale={locale}
          />
        ) : (
          <>
            <p className="text-sm text-muted-foreground">{t('noContract')}</p>
            <Textarea
              aria-label={t('input')}
              rows={5}
              className="font-mono text-xs"
              value={json}
              onChange={(e) => setJson(e.target.value)}
            />
          </>
        )}
      </section>

      {connectors.length > 0 ? (
        <section className="grid gap-3" aria-labelledby="playground-connectors">
          <h3 id="playground-connectors" className="text-sm font-medium">
            {t('connectors')}
          </h3>
          <p className="text-sm text-muted-foreground">{t('connectorsHint')}</p>
          {connectors.map((connector) => {
            const set = byHand[connector.id] !== undefined;
            return (
              <div key={connector.id} className="grid gap-2 rounded-md border p-3">
                <label className="flex items-center gap-2 text-sm">
                  <Checkbox
                    checked={set}
                    onCheckedChange={(checked) =>
                      setByHand((current) => {
                        const next = { ...current };
                        if (checked) next[connector.id] = JSON.stringify(connector.mock ?? {}, null, 2);
                        else delete next[connector.id];
                        return next;
                      })
                    }
                  />
                  {t('setByHand', { name: connector.name })}
                </label>
                {set ? (
                  <Textarea
                    aria-label={t('response', { name: connector.name })}
                    rows={4}
                    className="font-mono text-xs"
                    value={byHand[connector.id]}
                    onChange={(e) => setByHand((current) => ({ ...current, [connector.id]: e.target.value }))}
                  />
                ) : null}
              </div>
            );
          })}
        </section>
      ) : null}

      {authoring && proposals && proposals.length > 0 ? (
        <section className="grid gap-2">
          <Label htmlFor="playground-compare">{t('compare')}</Label>
          <select
            id="playground-compare"
            className="h-9 rounded-md border bg-transparent px-2 text-sm"
            value={compare}
            onChange={(e) => {
              setCompare(e.target.value);
              setProposal(null);
            }}
          >
            <option value="">{t('compareNone')}</option>
            {proposals.map((item) => (
              <option key={item.id} value={item.id}>
                {t('compareOption', { email: item.requestedBy.email, date: item.requestedAt.slice(0, 10) })}
              </option>
            ))}
          </select>
        </section>
      ) : null}

      {invalid ? (
        <p className="text-sm text-destructive" role="alert">
          {invalid}
        </p>
      ) : null}
      <Button
        className="justify-self-start"
        disabled={running || (compare !== '' && !proposal)}
        onClick={() => void run()}
      >
        {running ? <Spinner /> : <FlaskConical aria-hidden />}
        {t('run')}
      </Button>

      {runs ? (
        <div className="grid gap-4 md:grid-cols-2">
          <RunColumn title={t('draft')} run={runs.draft} presentation={presentation} locale={locale} />
          {runs.proposal && proposal?.proposal ? (
            <RunColumn
              title={t('proposal')}
              run={runs.proposal}
              presentation={presentation}
              locale={locale}
              sources={proposal.proposal.changes.flatMap((change) => change.sources)}
            />
          ) : null}
        </div>
      ) : null}

      <PlaygroundAnalysis
        project={project}
        decisionKey={decision.key}
        draft={graph}
        proposal={compare && proposal?.proposal ? proposal.proposal.graph : null}
      />
    </>
  );
}

function FormInput({
  fields,
  presentation,
  answers,
  onChange,
  locale,
}: {
  fields: InputField[];
  presentation: Presentation;
  answers: Answers;
  onChange: (answers: Answers) => void;
  locale: string;
}) {
  const t = useTranslations('playground');
  const shown = new Set(visibleFields(fields, answers).map((field) => field.path));
  const placed = new Set(presentation.steps.flatMap((step) => step.fields));
  const groups = [
    ...presentation.steps.map((step) => ({ title: text(step.title, locale), paths: step.fields })),
    ...(fields.some((field) => !placed.has(field.path))
      ? [{ title: '', paths: fields.filter((field) => !placed.has(field.path)).map((field) => field.path) }]
      : []),
  ];
  const set = (path: string, value: string) => onChange({ ...answers, [path]: value });
  return (
    <div className="grid gap-4">
      {groups.map((group, index) => (
        <fieldset key={index} className="grid gap-3">
          {group.title ? <legend className="mb-1 text-sm font-medium">{group.title}</legend> : null}
          {group.paths
            .map((path) => fields.find((field) => field.path === path))
            .filter((field): field is InputField => !!field && shown.has(field.path))
            .map((field) => {
              const id = `playground-${field.path}`;
              const label = text(field.label, locale) || field.path;
              const help = text(field.help, locale);
              const options = presentation.options[field.path] ?? {};
              return (
                <div key={field.path} className="grid gap-1">
                  {field.type === 'boolean' ? (
                    <label className="flex items-center gap-2 text-sm">
                      <Checkbox
                        checked={answers[field.path] === 'true'}
                        onCheckedChange={(checked) => set(field.path, checked ? 'true' : 'false')}
                      />
                      {label}
                    </label>
                  ) : (
                    <>
                      <Label htmlFor={id}>
                        {label}
                        {field.required ? <span aria-hidden> *</span> : null}
                      </Label>
                      {field.values.length > 0 ? (
                        <select
                          id={id}
                          className="h-9 rounded-md border bg-transparent px-2 text-sm"
                          value={answers[field.path] ?? ''}
                          onChange={(e) => set(field.path, e.target.value)}
                        >
                          <option value="">{t('choose')}</option>
                          {field.values.map((value) => (
                            <option key={String(value)} value={String(value)}>
                              {options[String(value)] ? text(options[String(value)] as Texts, locale) : String(value)}
                            </option>
                          ))}
                        </select>
                      ) : (
                        <Input
                          id={id}
                          type={field.type === 'string' ? (field.format === 'date' ? 'date' : 'text') : 'number'}
                          value={answers[field.path] ?? ''}
                          onChange={(e) => set(field.path, e.target.value)}
                        />
                      )}
                    </>
                  )}
                  {help ? <p className="text-xs text-muted-foreground">{help}</p> : null}
                </div>
              );
            })}
        </fieldset>
      ))}
    </div>
  );
}

function RunColumn({
  title,
  run,
  presentation,
  locale,
  sources,
}: {
  title: string;
  run: Run;
  presentation: Presentation;
  locale: string;
  sources?: { reference: string; heading?: string | null }[];
}) {
  const t = useTranslations('playground');
  const wording = run.ok ? resultWording(presentation, run.data.result) : null;
  const steps = run.ok ? traceSteps(run.data.trace) : [];
  const cited = sources ? [...new Map(sources.map((source) => [source.reference, source])).values()] : [];
  return (
    <section className="grid content-start gap-3 rounded-md border p-3" aria-label={title}>
      <h3 className="text-sm font-medium">{title}</h3>
      {!run.ok ? (
        <ErrorAlert error={run.error} />
      ) : (
        <>
          {wording ? (
            <p className="text-sm">
              <Badge variant="secondary">{t(`outcome.${wording.outcome}`)}</Badge> {text(wording.text, locale)}
            </p>
          ) : null}
          <pre className="max-h-48 overflow-auto rounded bg-muted p-2 text-xs">
            {JSON.stringify(run.data.result, null, 2)}
          </pre>
          <details>
            <summary className="cursor-pointer text-sm">{t('trace', { count: steps.length })}</summary>
            <ol className="mt-2 grid gap-1 text-xs">
              {steps.map((step) => (
                <li key={step.id} className="flex justify-between gap-2">
                  <span className="min-w-0 truncate">{step.name}</span>
                  <span className="text-muted-foreground">{step.performance}</span>
                </li>
              ))}
            </ol>
          </details>
          {cited.length > 0 ? (
            <div className="grid gap-1">
              <p className="text-sm text-muted-foreground">{t('sources')}</p>
              <span className="flex flex-wrap gap-1">
                {cited.map((source) => (
                  <Badge key={source.reference} variant="outline" className="max-w-full font-normal">
                    <span className="truncate">
                      {source.heading ? `${source.reference} · ${source.heading}` : source.reference}
                    </span>
                  </Badge>
                ))}
              </span>
            </div>
          ) : null}
        </>
      )}
    </section>
  );
}
