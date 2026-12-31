import { DefaultChatTransport } from 'ai/ui';
import type { UIMessage } from 'ai';

import { API_BASE } from '@/components/shared/api';

import type { ConversationExchange, ConversationMessage } from './schema';

/**
 * The parts Studio's streamed conversation route sends besides the answer's text (DNK-119): the
 * kept question as soon as it is kept, a restart when the model starts its answer again, and the
 * kept exchange once the answer is checked.
 */
export type ConversationData = {
  question: ConversationMessage;
  restart: Record<string, never>;
  exchange: ConversationExchange;
};

export type ConversationUIMessage = UIMessage<never, ConversationData>;

/** What a question is sent with, besides its text. */
export interface Asking {
  decisionKey: string;
  documents: string[];
  /** The thread to ask in (DNK-126); left out, the server picks the one last worked in. */
  conversationId?: string;
}

/** The text a person typed into a UI message. */
export function textOf(message: UIMessage | undefined): string {
  if (!message) return '';
  return message.parts.map((part) => (part.type === 'text' ? part.text : '')).join('');
}

/** Where the assistant's answer stands while it is written: its thinking, then its text. */
export interface Progress {
  /** A reasoning model's thinking, shown while it thinks and never kept. */
  thinking: { text: string; done: boolean } | null;
  /** The answer's text so far, and whether the model has finished writing it. */
  answer: { text: string; done: boolean } | null;
}

/**
 * The thinking and the answer of the newest attempt: a model asked again (an answer that did not
 * match) starts a new text part, and only the last one, with the thinking before it, counts.
 */
export function progressOf(message: UIMessage | undefined): Progress {
  const parts = message?.parts ?? [];
  let thinking: Progress['thinking'] = null;
  let answer: Progress['answer'] = null;
  for (const part of parts) {
    if (part.type === 'reasoning') {
      if (answer) answer = null;
      thinking = { text: part.text, done: part.state === 'done' };
    } else if (part.type === 'text') {
      answer = { text: part.text, done: part.state === 'done' };
    }
  }
  return { thinking, answer };
}

/** The transport to `POST /projects/{id}/conversation/stream`, with the session and CSRF header. */
export function conversationTransport(projectId: string) {
  return new DefaultChatTransport<ConversationUIMessage>({
    api: `${API_BASE}/projects/${encodeURIComponent(projectId)}/conversation/stream`,
    credentials: 'same-origin',
    headers: { 'x-donka-csrf': '1' },
    prepareSendMessagesRequest: ({ messages, body }) => {
      const { decisionKey, documents, conversationId } = body as unknown as Asking;
      return {
        body: {
          decisionKey,
          question: textOf(messages[messages.length - 1]),
          documents,
          // Left out while the threads are still being read: the server then takes the thread
          // last worked in, which is the one the panel would have opened anyway.
          ...(conversationId ? { conversationId } : {}),
        },
      };
    },
  });
}
