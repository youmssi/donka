/** The kept question and answer a stream ends with (a ConversationExchange). */
type Exchange = { question: unknown } & Record<string, unknown>;

/** The request bodies the fake stream was posted, read as JSON. */
export const posted: unknown[] = [];

/**
 * Answers `fetch` with the AI SDK UI message stream Studio's conversation route sends
 * (DNK-119): the question, a reasoning model's `thinking` if given, the answer's text in `pieces`,
 * then the exchange. With `hold`, the stream pauses after the pieces until `release()` is called,
 * so a test sees the answer as it is written, or stops it; with `holdThinking`, it also pauses
 * after the thinking (or before the answer, without thinking) until `think()` is called.
 */
export function streamExchange(
  exchange: Exchange,
  pieces: string[],
  options: { hold?: boolean; thinking?: string[]; holdThinking?: boolean } = {},
) {
  let think = () => {};
  const thought = new Promise<void>((resolve) => {
    think = resolve;
  });
  let release = () => {};
  const held = new Promise<void>((resolve) => {
    release = resolve;
  });
  const fetch = vi.fn(async (_url: RequestInfo | URL, init?: RequestInit) => {
    posted.push(JSON.parse(String(init?.body ?? 'null')));
    const signal = init?.signal;
    const encoder = new TextEncoder();
    const body = new ReadableStream<Uint8Array>({
      async start(controller) {
        const send = (part: unknown) =>
          controller.enqueue(encoder.encode(`data: ${typeof part === 'string' ? part : JSON.stringify(part)}\n\n`));
        send({ type: 'start', messageId: 'a-1' });
        send({ type: 'data-question', data: exchange.question });
        if (options.thinking) {
          send({ type: 'reasoning-start', id: 'r-1' });
          for (const delta of options.thinking) send({ type: 'reasoning-delta', id: 'r-1', delta });
        }
        if (options.holdThinking) await thought;
        if (options.thinking) send({ type: 'reasoning-end', id: 'r-1' });
        send({ type: 'text-start', id: 't-0' });
        for (const delta of pieces) send({ type: 'text-delta', id: 't-0', delta });
        if (options.hold) {
          await Promise.race([
            held,
            new Promise<void>((resolve) => signal?.addEventListener('abort', () => resolve())),
          ]);
          if (signal?.aborted) {
            controller.error(new DOMException('The reader left', 'AbortError'));
            return;
          }
        }
        send({ type: 'text-end', id: 't-0' });
        send({ type: 'data-exchange', data: exchange });
        send({ type: 'finish' });
        send('[DONE]');
        controller.close();
      },
    });
    return new Response(body, {
      status: 200,
      headers: { 'content-type': 'text/event-stream', 'x-vercel-ai-ui-message-stream': 'v1' },
    });
  });
  vi.stubGlobal('fetch', fetch);
  return { fetch, release: () => release(), think: () => think() };
}

/** Answers `fetch` with an `error` part carrying the error body, as Studio sends a failure. */
export function streamError(exchange: Exchange, code: string) {
  const fetch = vi.fn(async (_url: RequestInfo | URL, init?: RequestInit) => {
    posted.push(JSON.parse(String(init?.body ?? 'null')));
    const parts = [
      { type: 'start', messageId: 'a-1' },
      { type: 'data-question', data: exchange.question },
      { type: 'text-start', id: 't-0' },
      { type: 'text-end', id: 't-0' },
      { type: 'error', errorText: JSON.stringify({ code, message: 'The model did not answer.' }) },
    ];
    const text = parts.map((part) => `data: ${JSON.stringify(part)}\n\n`).join('') + 'data: [DONE]\n\n';
    return new Response(text, { status: 200, headers: { 'content-type': 'text/event-stream' } });
  });
  vi.stubGlobal('fetch', fetch);
  return fetch;
}
