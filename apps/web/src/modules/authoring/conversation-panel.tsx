'use client';

import { useChat } from '@ai-sdk/react';
import {
  ArrowDown,
  BookOpen,
  Brain,
  FileText,
  PenLine,
  Paperclip,
  Send,
  ShieldCheck,
  Sparkles,
  Square,
  Workflow,
} from 'lucide-react';
import { useTranslations } from 'next-intl';
import { useEffect, useMemo, useState } from 'react';

import { errorFromText, type ActionError, type ActionResult } from '@/components/shared/api';
import { ErrorAlert } from '@/components/shared/error-alert';
import { When } from '@/components/shared/format';
import { Attachment, Attachments } from '@/components/ui/attachment';
import { Button } from '@/components/ui/button';
import { Chat, ChatForm, ChatInput } from '@/components/ui/chat';
import {
  MessageScroller,
  MessageScrollerButton,
  MessageScrollerContent,
  MessageScrollerItem,
  MessageScrollerProvider,
  MessageScrollerViewport,
} from '@/components/ui/message-scroller';
import { Checkbox } from '@/components/ui/checkbox';
import { Message, MessageContent, MessageMeta } from '@/components/ui/message';
import { Spinner } from '@/components/ui/spinner';
import {
  Trace,
  TraceCollapsible,
  TraceCollapsibleContent,
  TraceCollapsibleTrigger,
  TraceDescription,
  TraceIcon,
  TraceLine,
  TraceTitle,
} from '@/components/ui/trace';
import { listDocuments, type LibraryDocument } from '@/modules/documents';
import type { Project } from '@/modules/project';

import {
  archiveConversation,
  listConversations,
  readConversation,
  removeConversation,
  renameConversation,
  startConversation,
} from './authoring.service';
import { ConversationThreads } from './conversation-threads';
import {
  conversationTransport,
  progressOf,
  type Asking,
  type ConversationUIMessage,
  type Progress,
} from './conversation-stream';
import type { ConversationMessage, ConversationSource, ConversationThread } from './schema';

/** The longest question the server takes. */
export const MAX_QUESTION = 2000;

export interface ConversationPanelProps {
  project: Project;
  decisionKey: string;
  /** Whether the person may start proposals (editors): a change asked by a viewer is not drafted. */
  editable: boolean;
  /** Opens a proposal a change request started. */
  onOpenProposal: (id: string) => void;
}

/**
 * The conversation about one decision (DNK-112): every member asks about its rules, form and
 * mappings and reads the answers with their sources. A change asked becomes a proposal, checked
 * and shown like any other; nothing is edited from here. The answer is shown as the model writes
 * it (DNK-119, the AI SDK's `useChat` on Studio's UI message stream), then replaced by the answer
 * Studio checked and kept; the person can stop it. While it works, its steps show as a trace:
 * reading the decision, a reasoning model's thinking (shown as it comes, never kept), writing,
 * then Studio checking the answer, each with the seconds it has taken. The Up and Down arrows in
 * an empty box bring back the questions asked here, as in a terminal. The conversation scrolls on
 * its own (shadcn's Message Scroller): a question settles near the top and the answer is followed
 * as it is written while the reader stays at the end; a reader who scrolls up keeps their place,
 * with a button back to the newest message.
 */
export function ConversationPanel({ project, decisionKey, editable, onOpenProposal }: ConversationPanelProps) {
  const t = useTranslations('conversation');
  const [messages, setMessages] = useState<ConversationMessage[] | null>(null);
  // The decision's threads (DNK-126), and which one is open. `null` until they are read.
  const [threads, setThreads] = useState<ConversationThread[] | null>(null);
  const [thread, setThread] = useState<string | null>(null);
  const [showingAside, setShowingAside] = useState(false);
  const [documents, setDocuments] = useState<LibraryDocument[] | null>(null);
  const [chosen, setChosen] = useState<string[]>([]);
  const [picking, setPicking] = useState(false);
  const [question, setQuestion] = useState('');
  const [notice, setNotice] = useState<string | null>(null);
  const [error, setError] = useState<ActionError | null>(null);
  const [reloaded, setReloaded] = useState(0);
  // Bumped whenever a question may have changed the threads: the first one on a decision makes
  // one, and the first one in a thread names it. Apart from `reloaded`, so reading the threads
  // again does not read the conversation again with it.
  const [threadsRead, setThreadsRead] = useState(0);
  // The kept answer can arrive before the stream ends: from then on it replaces the draft.
  const [answered, setAnswered] = useState(false);
  const transport = useMemo(() => conversationTransport(project.id), [project.id]);
  const chat = useChat<ConversationUIMessage>({
    transport,
    onData: (part) => {
      if (part.type === 'data-question') {
        const kept = part.data;
        setMessages((list) => [...(list ?? []), kept]);
        setQuestion('');
        setThreadsRead((n) => n + 1);
      } else if (part.type === 'data-exchange') {
        const { answer, changeNotStarted } = part.data;
        setMessages((list) => [...(list ?? []), answer]);
        setAnswered(true);
        if (changeNotStarted === 'viewer') setNotice(t('changeViewer'));
        if (changeNotStarted === 'no_documents') setNotice(t('changeNoDocuments'));
      }
    },
    onFinish: () => chat.setMessages([]),
    onError: (failed) => {
      setError(errorFromText(failed.message));
      chat.setMessages([]);
      // The question is kept even when the model did not answer.
      setReloaded((n) => n + 1);
    },
  });
  const busy = chat.status === 'submitted' || chat.status === 'streaming';
  const progress = progressOf(chat.messages.findLast((m) => m.role === 'assistant'));
  // The questions asked here, newest last, and which one the arrows show (none: a new question).
  const [asked, setAsked] = useState<string[]>([]);
  const [recalled, setRecalled] = useState<number | null>(null);

  // The threads of this decision. The one last worked in opens, which is what the server would
  // have picked anyway, so the panel reads the same conversation as before this feature existed.
  useEffect(() => {
    let cancelled = false;
    void listConversations(project.id, decisionKey, showingAside).then((result) => {
      if (cancelled) return;
      if (!result.ok) {
        setError(result.error);
        return;
      }
      setThreads(result.data);
      setThread((open) => (open && result.data.some((one) => one.id === open) ? open : (result.data[0]?.id ?? null)));
    });
    return () => {
      cancelled = true;
    };
  }, [project.id, decisionKey, showingAside, reloaded, threadsRead]);

  useEffect(() => {
    if (thread === null) return;
    let cancelled = false;
    void readConversation(project.id, decisionKey, thread).then((result) => {
      if (cancelled) return;
      if (result.ok) setMessages(result.data);
      else setError(result.error);
    });
    return () => {
      cancelled = true;
    };
  }, [project.id, decisionKey, thread, reloaded]);

  // A decision nobody has asked about has no thread yet, so it has no messages either: the first
  // question makes one. Read from the state rather than written into it, so switching threads
  // costs no extra render, and the messages in hand stay up until the next thread's arrive.
  const shown = threads !== null && thread === null ? [] : messages;

  useEffect(() => {
    let cancelled = false;
    void listDocuments(project.id).then((result) => {
      if (!cancelled && result.ok) setDocuments(result.data);
    });
    return () => {
      cancelled = true;
    };
  }, [project.id]);

  function send(event: React.FormEvent) {
    event.preventDefault();
    const text = question.trim();
    if (text === '' || busy) return;
    setError(null);
    setNotice(null);
    setAnswered(false);
    setAsked((list) => (list[list.length - 1] === text ? list : [...list, text]));
    setRecalled(null);
    void chat.sendMessage(
      { text },
      { body: { decisionKey, documents: chosen, conversationId: thread ?? undefined } satisfies Asking },
    );
  }

  /** Starts a thread and opens it; its first question names it. */
  function startThread() {
    setError(null);
    void startConversation(project.id, decisionKey).then((result) => {
      if (!result.ok) {
        setError(result.error);
        return;
      }
      setThreads((list) => [result.data, ...(list ?? [])]);
      setThread(result.data.id);
      setMessages([]);
    });
  }

  /**
   * Applies a change to one thread, then reads the list again so the names, the counts and the
   * order follow. A refusal (an owner's act asked by an editor, or a thread a proposal in the
   * decision rests on) is shown as any other error.
   */
  function changeThread(done: Promise<ActionResult<unknown>>) {
    setError(null);
    void done.then((result) => {
      if (!result.ok) setError(result.error);
      setReloaded((n) => n + 1);
    });
  }

  function stopAnswer() {
    void chat.stop();
    chat.setMessages([]);
    // The question was kept; the answer was not.
    setReloaded((n) => n + 1);
  }

  const named = (id: string) => documents?.find((d) => d.id === id)?.name ?? id;
  return (
    <Chat className="-m-4 h-[calc(100dvh-10rem)] min-h-96">
      <ConversationThreads
        threads={threads}
        current={thread}
        editable={editable}
        removable={project.role === 'owner'}
        showingAside={showingAside}
        onOpen={setThread}
        onStart={startThread}
        onRename={(id, title) => changeThread(renameConversation(project.id, id, title))}
        onAside={(id, aside) => changeThread(archiveConversation(project.id, id, aside))}
        onRemove={(id) => {
          // The one removed cannot stay open: the list picks the next thread.
          setThread(null);
          changeThread(removeConversation(project.id, id));
        }}
        onShowAside={setShowingAside}
      />
      <MessageScrollerProvider autoScroll defaultScrollPosition="end">
        <MessageScroller className="flex-1">
          <MessageScrollerViewport aria-label={t('messages')}>
            <MessageScrollerContent aria-label={t('messages')} aria-busy={busy} className="gap-3 p-4">
              {!shown ? (
                <Spinner />
              ) : shown.length === 0 ? (
                <div className="grid gap-1 text-sm text-muted-foreground">
                  <p className="font-medium text-foreground">{t('emptyTitle')}</p>
                  <p>{editable ? t('emptyEditor') : t('emptyViewer')}</p>
                </div>
              ) : (
                shown.map((message) => (
                  <MessageScrollerItem key={message.id} messageId={message.id} scrollAnchor={message.role === 'person'}>
                    <MessageItem message={message} onOpenProposal={onOpenProposal} />
                  </MessageScrollerItem>
                ))
              )}
              {busy && !answered ? (
                <MessageScrollerItem messageId="working">
                  <Working progress={progress} />
                </MessageScrollerItem>
              ) : null}
            </MessageScrollerContent>
          </MessageScrollerViewport>
          <MessageScrollerButton>
            <ArrowDown />
            <span className="sr-only">{t('latest')}</span>
          </MessageScrollerButton>
        </MessageScroller>
      </MessageScrollerProvider>
      <ChatForm aria-label={t('ask')} onSubmit={send} className="sticky bottom-0 bg-background">
        {notice ? (
          <p className="text-sm text-muted-foreground" role="status">
            {notice}
          </p>
        ) : null}
        {error ? <ErrorAlert error={error} /> : null}
        {chosen.length > 0 ? (
          <Attachments aria-label={t('attached')}>
            {chosen.map((id) => (
              <Attachment
                key={id}
                icon={<FileText aria-hidden />}
                name={named(id)}
                removeLabel={t('remove', { name: named(id) })}
                onRemove={() => setChosen((list) => list.filter((d) => d !== id))}
              />
            ))}
          </Attachments>
        ) : null}
        {picking ? (
          <fieldset className="grid max-h-40 gap-2 overflow-y-auto rounded-md border p-2">
            <legend className="px-1 text-xs text-muted-foreground">{t('documents')}</legend>
            {!documents ? (
              <Spinner />
            ) : documents.length === 0 ? (
              <p className="text-sm text-muted-foreground">{t('noDocuments')}</p>
            ) : (
              documents.map((document) => (
                <label key={document.id} className="flex items-center gap-2 text-sm">
                  <Checkbox
                    checked={chosen.includes(document.id)}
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
        ) : null}
        <ChatInput
          aria-label={t('question')}
          placeholder={t('placeholder')}
          maxLength={MAX_QUESTION}
          value={question}
          disabled={busy}
          onChange={(event) => {
            setQuestion(event.target.value);
            setRecalled(null);
          }}
          onKeyDown={(event) => {
            // As in a terminal: Up brings back the previous question, Down the next, in an empty
            // box or one showing a question brought back.
            if (event.key !== 'ArrowUp' && event.key !== 'ArrowDown') return;
            if (asked.length === 0 || (question !== '' && recalled === null)) return;
            const from = recalled ?? asked.length;
            const to = event.key === 'ArrowUp' ? Math.max(0, from - 1) : from + 1;
            event.preventDefault();
            if (to >= asked.length) {
              setRecalled(null);
              setQuestion('');
            } else {
              setRecalled(to);
              setQuestion(asked[to] ?? '');
            }
          }}
        />
        <div className="flex flex-wrap items-center justify-between gap-2">
          <Button
            type="button"
            variant="ghost"
            size="sm"
            aria-expanded={picking}
            onClick={() => setPicking((open) => !open)}
          >
            <Paperclip aria-hidden />
            {chosen.length > 0 ? t('attachedCount', { count: chosen.length }) : t('attach')}
          </Button>
          {busy ? (
            <Button type="button" size="sm" variant="outline" onClick={stopAnswer}>
              <Square aria-hidden />
              {t('stop')}
            </Button>
          ) : (
            <Button type="submit" size="sm" disabled={question.trim() === ''}>
              <Send aria-hidden />
              {t('send')}
            </Button>
          )}
        </div>
        <p className="text-xs text-muted-foreground">{t('sentToModel')}</p>
      </ChatForm>
    </Chat>
  );
}

/** The time now, again every second. */
function useNow(): number {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(timer);
  }, []);
  return now;
}

type Phase = 'reading' | 'thinking' | 'writing' | 'checking';

/**
 * What the assistant is doing while it answers, as steps of a trace: reading the decision, its
 * thinking (a reasoning model's, open while it comes, then folded), writing the answer, then
 * Studio checking it. The step at work shimmers and counts its seconds, so a slow local model
 * still shows that it works.
 */
function Working({ progress }: { progress: Progress }) {
  const t = useTranslations('conversation');
  const { thinking, answer } = progress;
  const phase: Phase = answer?.done ? 'checking' : answer ? 'writing' : thinking ? 'thinking' : 'reading';
  const now = useNow();
  // When each step started, as the steps arrive.
  const [marks, setMarks] = useState<Partial<Record<Phase, number>>>(() => ({ reading: now }));
  if (marks[phase] === undefined) setMarks({ ...marks, [phase]: now });
  const [open, setOpen] = useState<boolean>();
  const seconds = (from: Phase, to: Phase[]) => {
    const start = marks[from] ?? now;
    const end = to.map((next) => marks[next]).find((at) => at !== undefined) ?? now;
    return t('seconds', { count: Math.max(0, Math.round((end - start) / 1000)) });
  };
  const thinkingNow = phase === 'thinking';
  return (
    <Message from="assistant" aria-busy="true">
      <MessageContent className="w-full">
        <MessageMeta>{t('assistant')}</MessageMeta>
        <Trace aria-label={t('steps')}>
          <TraceLine status={phase === 'reading' ? 'running' : undefined}>
            <TraceIcon>
              <BookOpen />
            </TraceIcon>
            <TraceTitle>{phase === 'reading' ? t('reading') : t('read')}</TraceTitle>
            <TraceDescription>{seconds('reading', ['thinking', 'writing', 'checking'])}</TraceDescription>
          </TraceLine>
          {thinking ? (
            <TraceCollapsible open={open ?? thinkingNow} onOpenChange={setOpen}>
              <TraceCollapsibleTrigger>
                <TraceLine status={thinkingNow ? 'running' : undefined}>
                  <TraceIcon>
                    <Brain />
                  </TraceIcon>
                  <TraceTitle>{thinkingNow ? t('thinkingNow') : t('thought')}</TraceTitle>
                  <TraceDescription>{seconds('thinking', ['writing', 'checking'])}</TraceDescription>
                </TraceLine>
              </TraceCollapsibleTrigger>
              <TraceCollapsibleContent className="max-h-64 overflow-y-auto text-xs whitespace-pre-wrap">
                {thinking.text}
              </TraceCollapsibleContent>
            </TraceCollapsible>
          ) : null}
          {answer ? (
            <TraceLine status={phase === 'writing' ? 'running' : undefined}>
              <TraceIcon>
                <PenLine />
              </TraceIcon>
              <TraceTitle>{phase === 'writing' ? t('writing') : t('wrote')}</TraceTitle>
              <TraceDescription>{seconds('writing', ['checking'])}</TraceDescription>
            </TraceLine>
          ) : null}
          {phase === 'checking' ? (
            <TraceLine status="running">
              <TraceIcon>
                <ShieldCheck />
              </TraceIcon>
              <TraceTitle>{t('checking')}</TraceTitle>
            </TraceLine>
          ) : null}
        </Trace>
        <p className="sr-only" role="status" aria-live="polite">
          {t(`now.${phase}`)}
        </p>
        {answer && answer.text !== '' ? <p className="whitespace-pre-wrap">{answer.text}</p> : null}
      </MessageContent>
    </Message>
  );
}

function MessageItem({
  message,
  onOpenProposal,
}: {
  message: ConversationMessage;
  onOpenProposal: (id: string) => void;
}) {
  const t = useTranslations('conversation');
  const mine = message.role === 'person';
  return (
    <Message from={mine ? 'user' : 'assistant'}>
      <MessageContent>
        <MessageMeta>
          {mine ? (message.author?.email ?? t('formerMember')) : t('assistant')} ·{' '}
          <When value={message.createdAt} as="ago" />
        </MessageMeta>
        <p className="whitespace-pre-wrap">{message.text}</p>
        {message.documents.length > 0 ? (
          <Attachments aria-label={t('attached')}>
            {message.documents.map((document) => (
              <Attachment
                key={document.id}
                icon={<FileText aria-hidden />}
                name={document.name}
                detail={`v${document.version}`}
              />
            ))}
          </Attachments>
        ) : null}
        {message.sources.length > 0 ? (
          <Attachments aria-label={t('sources')}>
            {message.sources.map((source) => (
              <SourceItem key={source.reference} source={source} />
            ))}
          </Attachments>
        ) : null}
        {message.proposalId ? (
          <Button
            variant="outline"
            size="sm"
            className="justify-self-start"
            onClick={() => onOpenProposal(message.proposalId ?? '')}
          >
            <Sparkles aria-hidden />
            {t('openProposal')}
          </Button>
        ) : null}
      </MessageContent>
    </Message>
  );
}

function SourceItem({ source }: { source: ConversationSource }) {
  const t = useTranslations('conversation');
  if (source.reference.startsWith('node:')) {
    return (
      <Attachment icon={<Workflow aria-hidden />} name={source.reference.slice('node:'.length)} detail={t('node')} />
    );
  }
  return <Attachment icon={<FileText aria-hidden />} name={source.reference} detail={source.heading ?? undefined} />;
}
