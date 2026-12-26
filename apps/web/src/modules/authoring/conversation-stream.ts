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
}

/** The text a person typed into a UI message. */
export function textOf(message: UIMessage | undefined): string {
  if (!message) return '';
  return message.parts.map((part) => (part.type === 'text' ? part.text : '')).join('');
}

/** The answer as written so far: a model that starts again starts a new text part. */
export function writtenSoFar(message: UIMessage | undefined): string {
  const texts = (message?.parts ?? []).filter((part) => part.type === 'text');
  const last = texts[texts.length - 1];
  return last && last.type === 'text' ? last.text : '';
}

/** The transport to `POST /projects/{id}/conversation/stream`, with the session and CSRF header. */
export function conversationTransport(projectId: string) {
  return new DefaultChatTransport<ConversationUIMessage>({
    api: `${API_BASE}/projects/${encodeURIComponent(projectId)}/conversation/stream`,
    credentials: 'same-origin',
    headers: { 'x-donka-csrf': '1' },
    prepareSendMessagesRequest: ({ messages, body }) => {
      const { decisionKey, documents } = body as unknown as Asking;
      return {
        body: { decisionKey, question: textOf(messages[messages.length - 1]), documents },
      };
    },
  });
}
