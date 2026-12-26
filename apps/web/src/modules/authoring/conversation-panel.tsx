'use client';

import { useChat } from '@ai-sdk/react';
import { FileText, Paperclip, Send, Sparkles, Square, Workflow } from 'lucide-react';
import { useTranslations } from 'next-intl';
import { useEffect, useMemo, useState } from 'react';

import { errorFromText, type ActionError } from '@/components/shared/api';
import { ErrorAlert } from '@/components/shared/error-alert';
import { When } from '@/components/shared/format';
import { Attachment, Attachments } from '@/components/ui/attachment';
import { Button } from '@/components/ui/button';
import { Chat, ChatForm, ChatInput, ChatMessages } from '@/components/ui/chat';
import { Checkbox } from '@/components/ui/checkbox';
import { Message, MessageContent, MessageMeta } from '@/components/ui/message';
import { Spinner } from '@/components/ui/spinner';
import { listDocuments, type LibraryDocument } from '@/modules/documents';
import type { Project } from '@/modules/project';

import { readConversation } from './authoring.service';
import { conversationTransport, writtenSoFar, type Asking, type ConversationUIMessage } from './conversation-stream';
import type { ConversationMessage, ConversationSource } from './schema';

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
 * Studio checked and kept; the person can stop it.
 */
export function ConversationPanel({ project, decisionKey, editable, onOpenProposal }: ConversationPanelProps) {
  const t = useTranslations('conversation');
  const [messages, setMessages] = useState<ConversationMessage[] | null>(null);
  const [documents, setDocuments] = useState<LibraryDocument[] | null>(null);
  const [chosen, setChosen] = useState<string[]>([]);
  const [picking, setPicking] = useState(false);
  const [question, setQuestion] = useState('');
  const [notice, setNotice] = useState<string | null>(null);
  const [error, setError] = useState<ActionError | null>(null);
  const [reloaded, setReloaded] = useState(0);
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
  const written = writtenSoFar(chat.messages.findLast((m) => m.role === 'assistant'));

  useEffect(() => {
    let cancelled = false;
    void readConversation(project.id, decisionKey).then((result) => {
      if (cancelled) return;
      if (result.ok) setMessages(result.data);
      else setError(result.error);
    });
    return () => {
      cancelled = true;
    };
  }, [project.id, decisionKey, reloaded]);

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
    void chat.sendMessage({ text }, { body: { decisionKey, documents: chosen } satisfies Asking });
  }

  function stopAnswer() {
    void chat.stop();
    chat.setMessages([]);
    // The question was kept; the answer was not.
    setReloaded((n) => n + 1);
  }

  const named = (id: string) => documents?.find((d) => d.id === id)?.name ?? id;
  return (
    <Chat className="-m-4 min-h-[60vh]">
      <ChatMessages aria-label={t('messages')}>
        {!messages ? (
          <Spinner />
        ) : messages.length === 0 ? (
          <div className="grid gap-1 text-sm text-muted-foreground">
            <p className="font-medium text-foreground">{t('emptyTitle')}</p>
            <p>{editable ? t('emptyEditor') : t('emptyViewer')}</p>
          </div>
        ) : (
          messages.map((message) => <MessageItem key={message.id} message={message} onOpenProposal={onOpenProposal} />)
        )}
        {busy && !answered ? (
          written === '' ? (
            <p className="flex items-center gap-2 text-sm text-muted-foreground" role="status">
              <Spinner /> {t('thinking')}
            </p>
          ) : (
            <Message from="assistant" aria-busy="true">
              <MessageContent>
                <MessageMeta>{t('writing')}</MessageMeta>
                <p className="whitespace-pre-wrap" aria-live="polite">
                  {written}
                </p>
              </MessageContent>
            </Message>
          )
        ) : null}
      </ChatMessages>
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
          onChange={(event) => setQuestion(event.target.value)}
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
