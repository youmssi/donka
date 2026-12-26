'use client';

import { BookOpenCheck, CircleAlert, CircleCheck, CircleX, ListTree, Sparkles } from 'lucide-react';
import { useTranslations } from 'next-intl';
import { useEffect, useMemo, useState } from 'react';

import type { ActionError } from '@/components/shared/api';
import { ErrorAlert } from '@/components/shared/error-alert';
import { When } from '@/components/shared/format';
import { Alert, AlertDescription, AlertTitle } from '@/components/ui/alert';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Checkbox } from '@/components/ui/checkbox';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Sheet, SheetContent, SheetDescription, SheetHeader, SheetTitle, SheetTrigger } from '@/components/ui/sheet';
import { Spinner } from '@/components/ui/spinner';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs';
import { Textarea } from '@/components/ui/textarea';
import { listDocuments, type LibraryDocument } from '@/modules/documents';
import { useModule } from '@/modules/licence';
import type { Project } from '@/modules/project';

import {
  acceptProposal,
  askForProposal,
  discardProposal,
  getProposal,
  listProposals,
  planDecisions,
  startReading,
} from './authoring.service';
import { PlanPanel } from './plan-panel';
import { ReadingPanel } from './reading-panel';
import { ConversationPanel } from './conversation-panel';
import { diffGraphs } from './graph-diff';
import type { Citation, Proposal, ProposalSummary, Reading } from './schema';

/** How often a drafting proposal is read again. */
export const POLL_MS = 2000;

export interface AssistantSheetProps {
  project: Project;
  /** The decision to change, with the editor's graph; absent to draft a new decision. */
  decision?: { key: string; graph: unknown };
  editable: boolean;
  /**
   * Before a graph is taken: saves what the editor has not saved yet and gives the draft's
   * revision, or `null` when it could not be saved.
   */
  prepare?: () => Promise<number | null>;
  /** After a proposal was accepted. */
  onAccepted: (proposal: Proposal) => void;
}

/**
 * The authoring assistant (DNK-111): asks for a proposal from the project's documents, then shows
 * it with its sources, its checks and what it changes, for the editor to accept in whole or in
 * part. Nothing reaches the draft before they accept. Beside a decision it opens on the
 * conversation about it (DNK-112), where any member asks and a change asked becomes a proposal.
 */
export function AssistantSheet(props: AssistantSheetProps) {
  const t = useTranslations('assistant');
  const licensed = useModule('authoring');
  const [open, setOpen] = useState(false);
  if (!licensed) return null;
  return (
    <Sheet open={open} onOpenChange={setOpen}>
      <SheetTrigger asChild>
        <Button variant="outline" size="sm">
          <Sparkles aria-hidden />
          {props.decision ? t('open') : t('openNew')}
        </Button>
      </SheetTrigger>
      <SheetContent className="w-full gap-0 sm:max-w-xl">
        <SheetHeader className="border-b">
          <SheetTitle>{t('title')}</SheetTitle>
          <SheetDescription>{props.decision ? t('descriptionChange') : t('descriptionNew')}</SheetDescription>
        </SheetHeader>
        <div className="grid flex-1 content-start gap-4 overflow-y-auto p-4">
          {open ? <Assistant {...props} /> : null}
        </div>
      </SheetContent>
    </Sheet>
  );
}

function Assistant({ project, decision, editable, prepare, onAccepted }: AssistantSheetProps) {
  const t = useTranslations('assistant');
  const [history, setHistory] = useState<ProposalSummary[] | null>(null);
  const [selected, setSelected] = useState<string | null>(null);
  const [error, setError] = useState<ActionError | null>(null);
  const [refreshed, setRefreshed] = useState(0);

  useEffect(() => {
    let cancelled = false;
    void listProposals(project.id, decision?.key).then((result) => {
      if (cancelled) return;
      if (result.ok) setHistory(result.data);
      else setError(result.error);
    });
    return () => {
      cancelled = true;
    };
  }, [project.id, decision?.key, refreshed]);

  if (selected) {
    return (
      <ProposalPanel
        project={project}
        id={selected}
        current={decision?.graph}
        editable={editable}
        prepare={prepare}
        onBack={() => {
          setSelected(null);
          setRefreshed((n) => n + 1);
        }}
        onAccepted={onAccepted}
      />
    );
  }
  const proposals = (
    <>
      {error ? <ErrorAlert error={error} /> : null}
      {editable ? (
        <AskForm
          project={project}
          decisionKey={decision?.key}
          onAsked={(proposal) => setSelected(proposal.id)}
          onOpenProposal={setSelected}
        />
      ) : null}
      <section className="grid gap-2" aria-label={t('history')}>
        <h3 className="text-sm font-medium">{t('history')}</h3>
        {!history ? (
          <Spinner />
        ) : history.length === 0 ? (
          <p className="text-sm text-muted-foreground">{t('noProposals')}</p>
        ) : (
          <ul className="grid gap-2">
            {history.map((item) => (
              <li key={item.id}>
                <button
                  type="button"
                  className="grid w-full gap-1 rounded-md border p-3 text-start text-sm hover:bg-muted"
                  onClick={() => setSelected(item.id)}
                >
                  <span className="flex flex-wrap items-center gap-2">
                    <StatusBadge proposal={item} />
                    <span className="font-mono">{item.decisionKey}</span>
                  </span>
                  <span className="text-muted-foreground">
                    {item.requestedBy.email} · <When value={item.requestedAt} as="ago" />
                  </span>
                </button>
              </li>
            ))}
          </ul>
        )}
      </section>
    </>
  );
  if (!decision) return proposals;
  return (
    <Tabs defaultValue="conversation" className="gap-4">
      <TabsList className="w-full">
        <TabsTrigger value="conversation">{t('conversation')}</TabsTrigger>
        <TabsTrigger value="proposals">{t('history')}</TabsTrigger>
      </TabsList>
      <TabsContent value="conversation" className="grid">
        <ConversationPanel
          project={project}
          decisionKey={decision.key}
          editable={editable}
          onOpenProposal={setSelected}
        />
      </TabsContent>
      <TabsContent value="proposals" className="grid content-start gap-4">
        {proposals}
      </TabsContent>
    </Tabs>
  );
}

function StatusBadge({ proposal }: { proposal: ProposalSummary }) {
  const t = useTranslations('assistant');
  if (proposal.status === 'ready') {
    return (
      <Badge variant={proposal.passed ? 'secondary' : 'destructive'}>
        {proposal.passed ? t('readyPassed') : t('readyFailed')}
      </Badge>
    );
  }
  return (
    <Badge variant={proposal.status === 'failed' ? 'destructive' : 'outline'}>{t(`status.${proposal.status}`)}</Badge>
  );
}

function AskForm({
  project,
  decisionKey,
  onAsked,
  onOpenProposal,
}: {
  project: Project;
  decisionKey?: string;
  onAsked: (proposal: Proposal) => void;
  onOpenProposal: (id: string) => void;
}) {
  const t = useTranslations('assistant');
  const [documents, setDocuments] = useState<LibraryDocument[] | null>(null);
  const [chosen, setChosen] = useState<string[]>([]);
  const [request, setRequest] = useState('');
  const [key, setKey] = useState(decisionKey ?? '');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<ActionError | null>(null);
  const [reading, setReading] = useState<Reading | null>(null);

  useEffect(() => {
    let cancelled = false;
    void listDocuments(project.id).then((result) => {
      if (cancelled) return;
      if (result.ok) setDocuments(result.data);
      else setError(result.error);
    });
    return () => {
      cancelled = true;
    };
  }, [project.id]);

  async function read() {
    setBusy(true);
    setError(null);
    const result = await startReading(project.id, chosen);
    setBusy(false);
    if (result.ok) setReading(result.data);
    else setError(result.error);
  }

  async function ask(event: React.FormEvent) {
    event.preventDefault();
    setBusy(true);
    setError(null);
    const result = await askForProposal(project.id, {
      request: request.trim(),
      decisionKey: key.trim(),
      documents: reading ? [] : chosen,
      readingId: reading?.id,
    });
    setBusy(false);
    if (result.ok) onAsked(result.data);
    else setError(result.error);
  }

  async function plan() {
    if (!reading) return;
    setBusy(true);
    setError(null);
    const result = await planDecisions(project.id, reading.id, {
      request: request.trim(),
      decisionKey: key.trim(),
    });
    setBusy(false);
    if (result.ok) setReading(result.data);
    else setError(result.error);
  }

  const agreed = reading?.status === 'confirmed';
  const planning = reading?.plan?.status === 'drafting';
  const ready = request.trim() !== '' && key.trim() !== '' && (reading ? agreed : chosen.length > 0);
  return (
    <form className="grid gap-3 rounded-md border p-3" onSubmit={(event) => void ask(event)}>
      {decisionKey ? null : (
        <div className="grid gap-1">
          <Label htmlFor="assistant-key">{t('key')}</Label>
          <Input
            id="assistant-key"
            className="font-mono"
            placeholder="credit/salary-loan"
            value={key}
            onChange={(event) => setKey(event.target.value)}
          />
        </div>
      )}
      <fieldset className="grid gap-2">
        <legend className="mb-1 text-sm font-medium">{t('documents')}</legend>
        {!documents ? (
          <Spinner />
        ) : documents.length === 0 ? (
          <p className="text-sm text-muted-foreground">{t('noDocuments')}</p>
        ) : (
          documents.map((document) => (
            <label key={document.id} className="flex items-center gap-2 text-sm">
              <Checkbox
                checked={chosen.includes(document.id)}
                disabled={reading !== null}
                onCheckedChange={(checked) =>
                  setChosen((list) => (checked ? [...list, document.id] : list.filter((id) => id !== document.id)))
                }
              />
              <span className="min-w-0 truncate">{document.name}</span>
              <span className="text-muted-foreground">v{document.latest}</span>
            </label>
          ))
        )}
      </fieldset>
      {reading ? (
        <>
          <ReadingPanel project={project} reading={reading} onChange={setReading} />
          {reading.plan ? (
            <PlanPanel
              project={project}
              reading={reading}
              plan={reading.plan}
              onChange={setReading}
              onOpenProposal={onOpenProposal}
            />
          ) : null}
          <Button
            type="button"
            variant="ghost"
            size="sm"
            className="justify-self-start"
            onClick={() => setReading(null)}
          >
            {t('withoutReading')}
          </Button>
        </>
      ) : (
        <div className="grid gap-1">
          <Button
            type="button"
            variant="outline"
            className="justify-self-start"
            disabled={chosen.length === 0 || busy}
            onClick={() => void read()}
          >
            <BookOpenCheck aria-hidden />
            {t('readFirst')}
          </Button>
          <p className="text-xs text-muted-foreground">{t('readFirstHint')}</p>
        </div>
      )}
      <div className="grid gap-1">
        <Label htmlFor="assistant-request">{t('request')}</Label>
        <Textarea
          id="assistant-request"
          rows={3}
          placeholder={decisionKey ? t('requestChangeHint') : t('requestNewHint')}
          value={request}
          onChange={(event) => setRequest(event.target.value)}
        />
      </div>
      <p className="text-xs text-muted-foreground">{t('sentToModel')}</p>
      {error ? <ErrorAlert error={error} /> : null}
      <Button type="submit" disabled={!ready || busy || planning}>
        {busy ? <Spinner /> : <Sparkles aria-hidden />}
        {reading && !agreed ? t('confirmFirst') : t('ask')}
      </Button>
      {agreed && !decisionKey ? (
        <div className="grid gap-1">
          <Button type="button" variant="outline" disabled={!ready || busy || planning} onClick={() => void plan()}>
            <ListTree aria-hidden />
            {t('planDecisions')}
          </Button>
          <p className="text-xs text-muted-foreground">{t('planHint')}</p>
        </div>
      ) : null}
    </form>
  );
}

function ProposalPanel({
  project,
  id,
  current,
  editable,
  prepare,
  onBack,
  onAccepted,
}: {
  project: Project;
  id: string;
  current: unknown;
  editable: boolean;
  prepare?: () => Promise<number | null>;
  onBack: () => void;
  onAccepted: (proposal: Proposal) => void;
}) {
  const t = useTranslations('assistant');
  const [proposal, setProposal] = useState<Proposal | null>(null);
  const [error, setError] = useState<ActionError | null>(null);

  // Read it, then again while it drafts.
  useEffect(() => {
    let cancelled = false;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const read = async () => {
      const result = await getProposal(project.id, id);
      if (cancelled) return;
      if (!result.ok) {
        setError(result.error);
        return;
      }
      setProposal(result.data);
      if (result.data.status === 'drafting') timer = setTimeout(() => void read(), POLL_MS);
    };
    void read();
    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  }, [project.id, id]);

  return (
    <div className="grid gap-4">
      <Button variant="ghost" size="sm" className="justify-self-start" onClick={onBack}>
        {t('back')}
      </Button>
      {error ? <ErrorAlert error={error} /> : null}
      {!proposal ? (
        <Spinner />
      ) : (
        <>
          <p className="text-sm">
            <span className="text-muted-foreground">{t('asked')} </span>
            {proposal.request}
          </p>
          {proposal.status === 'drafting' ? (
            <p className="flex items-center gap-2 text-sm" role="status" aria-live="polite">
              <Spinner /> {t('drafting')}
            </p>
          ) : proposal.status === 'failed' ? (
            <Alert variant="destructive">
              <CircleX aria-hidden />
              <AlertTitle>{t('failedTitle')}</AlertTitle>
              <AlertDescription>{proposal.error}</AlertDescription>
            </Alert>
          ) : proposal.proposal ? (
            <ProposalView
              project={project}
              proposal={proposal}
              current={current}
              editable={editable}
              prepare={prepare}
              onDecided={(next) => {
                setProposal(next);
                if (next.status === 'accepted') onAccepted(next);
              }}
            />
          ) : null}
        </>
      )}
    </div>
  );
}

function Sources({ sources }: { sources: Citation[] }) {
  const t = useTranslations('assistant');
  if (sources.length === 0) return null;
  return (
    <span className="flex flex-wrap gap-1">
      {sources.map((source) => (
        <Badge key={source.reference} variant="outline" className="max-w-full font-normal">
          <span className="truncate">
            {source.heading
              ? `${source.reference} · ${source.heading}`
              : t('unknownSource', { reference: source.reference })}
          </span>
        </Badge>
      ))}
    </span>
  );
}

function ProposalView({
  project,
  proposal,
  current,
  editable,
  prepare,
  onDecided,
}: {
  project: Project;
  proposal: Proposal;
  current: unknown;
  editable: boolean;
  prepare?: () => Promise<number | null>;
  onDecided: (proposal: Proposal) => void;
}) {
  const t = useTranslations('assistant');
  // Shown only once drafted: the panel renders this view only with a proposal.
  const body = proposal.proposal as NonNullable<Proposal['proposal']>;
  const diff = useMemo(() => diffGraphs(current, body.graph), [current, body.graph]);
  const [graph, setGraph] = useState(true);
  const [scenarios, setScenarios] = useState<number[]>(() => body.scenarios.map((_, index) => index));
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<ActionError | null>(null);
  const [unsaved, setUnsaved] = useState(false);
  const decidable = editable && proposal.status === 'ready';
  const failedScenarios = body.checks.scenarios.filter((s) => !s.passed);

  async function accept() {
    setBusy(true);
    setError(null);
    setUnsaved(false);
    let revision: number | undefined;
    if (graph && current !== undefined && prepare) {
      const prepared = await prepare();
      if (prepared === null) {
        setBusy(false);
        setUnsaved(true);
        return;
      }
      revision = prepared;
    }
    const result = await acceptProposal(project.id, proposal.id, { graph, scenarios, revision });
    setBusy(false);
    if (result.ok) onDecided(result.data);
    else setError(result.error);
  }

  async function discard() {
    setBusy(true);
    setError(null);
    const result = await discardProposal(project.id, proposal.id);
    setBusy(false);
    if (result.ok) onDecided(result.data);
    else setError(result.error);
  }

  return (
    <div className="grid gap-4">
      <p className="text-sm">{body.summary}</p>

      {proposal.passed ? (
        <Alert>
          <CircleCheck aria-hidden />
          <AlertTitle>{t('checksPassed')}</AlertTitle>
          <AlertDescription>
            {body.passedFirst ? t('checksPassedFirst') : t('checksCorrected', { attempts: proposal.attempts })}
          </AlertDescription>
        </Alert>
      ) : (
        <Alert variant="destructive">
          <CircleAlert aria-hidden />
          <AlertTitle>{t('checksFailed', { attempts: proposal.attempts })}</AlertTitle>
          <AlertDescription>
            <ul className="list-disc ps-4">
              {body.checks.graph ? <li>{t('graphRefused', { reason: body.checks.graph })}</li> : null}
              {failedScenarios.map((scenario) => (
                <li key={scenario.name}>
                  {t('scenarioFailed', { name: scenario.name, problems: scenario.problems.join('; ') })}
                </li>
              ))}
              {body.checks.unknownSources.map((reference) => (
                <li key={reference}>{t('unknownSource', { reference })}</li>
              ))}
            </ul>
          </AlertDescription>
        </Alert>
      )}

      <section className="grid gap-2">
        <h3 className="text-sm font-medium">{t('whatChanges')}</h3>
        <ul className="grid gap-1 text-sm">
          {diff.contractChanged ? <li>{t('contractChanged')}</li> : null}
          {diff.added.map((node) => (
            <li key={`a-${node.id}`}>{t('nodeAdded', { name: node.name })}</li>
          ))}
          {diff.changed.map((node) => (
            <li key={`c-${node.id}`}>{t('nodeChanged', { name: node.name })}</li>
          ))}
          {diff.removed.map((node) => (
            <li key={`r-${node.id}`}>{t('nodeRemoved', { name: node.name })}</li>
          ))}
        </ul>
        <ul className="grid gap-2">
          {body.changes.map((change, index) => (
            <li key={index} className="grid gap-1 rounded-md border p-2 text-sm">
              <span className="flex flex-wrap items-center gap-2">
                <span className="font-medium">{change.target}</span>
                {change.assumption ? <Badge variant="destructive">{t('assumption')}</Badge> : null}
              </span>
              <span>{change.description}</span>
              <Sources sources={change.sources} />
            </li>
          ))}
        </ul>
      </section>

      {body.questions.length > 0 ? (
        <section className="grid gap-2">
          <h3 className="text-sm font-medium">{t('questions')}</h3>
          <ul className="grid gap-2">
            {body.questions.map((question, index) => (
              <li key={index} className="grid gap-1 rounded-md border border-dashed p-2 text-sm">
                <span>{question.text}</span>
                <Sources sources={question.sources} />
              </li>
            ))}
          </ul>
        </section>
      ) : null}

      <section className="grid gap-2">
        <h3 className="text-sm font-medium">{decidable ? t('choose') : t('proposed')}</h3>
        <label className="flex items-center gap-2 text-sm">
          <Checkbox checked={graph} disabled={!decidable} onCheckedChange={(checked) => setGraph(checked === true)} />
          {t('takeGraph')}
        </label>
        {body.scenarios.map((scenario, index) => {
          const check = body.checks.scenarios.find((s) => s.name === scenario.name);
          return (
            <label key={index} className="flex items-start gap-2 text-sm">
              <Checkbox
                className="mt-0.5"
                checked={scenarios.includes(index)}
                disabled={!decidable}
                onCheckedChange={(checked) =>
                  setScenarios((list) => (checked ? [...list, index] : list.filter((i) => i !== index)))
                }
              />
              <span className="grid min-w-0 gap-0.5">
                <span>
                  {t('takeScenario', { name: scenario.name })}{' '}
                  {check ? (
                    <Badge variant={check.passed ? 'secondary' : 'destructive'}>
                      {check.passed ? t('passes') : t('fails')}
                    </Badge>
                  ) : null}
                </span>
                <code className="truncate text-xs text-muted-foreground">{JSON.stringify(scenario.expected)}</code>
              </span>
            </label>
          );
        })}
      </section>

      <p className="text-xs text-muted-foreground">
        {t('meta', {
          model: proposal.model ?? '',
          seconds: Math.round(proposal.seconds),
          tokensIn: proposal.inputTokens,
          tokensOut: proposal.outputTokens,
        })}
      </p>

      {error ? <ErrorAlert error={error} /> : null}
      {unsaved ? (
        <Alert variant="destructive" role="alert">
          <CircleAlert aria-hidden />
          <AlertDescription>{t('notSaved')}</AlertDescription>
        </Alert>
      ) : null}
      {decidable ? (
        <div className="flex flex-wrap gap-2">
          <Button disabled={busy || (!graph && scenarios.length === 0)} onClick={() => void accept()}>
            {busy ? <Spinner /> : null}
            {t('accept')}
          </Button>
          <Button variant="outline" disabled={busy} onClick={() => void discard()}>
            {t('discard')}
          </Button>
        </div>
      ) : proposal.status === 'accepted' ? (
        <p className="text-sm" role="status">
          {t('accepted', { email: proposal.decidedBy?.email ?? '' })}
        </p>
      ) : proposal.status === 'discarded' ? (
        <p className="text-sm" role="status">
          {t('discarded', { email: proposal.decidedBy?.email ?? '' })}
        </p>
      ) : null}
    </div>
  );
}
