import { screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';

import type { LibraryDocument } from '@/modules/documents';
import type { Project } from '@/modules/project';
import { renderWithProviders } from '@/test/render';

import { posted, streamError, streamExchange } from '@/test/ui-stream';

import { readConversation } from './authoring.service';
import { ConversationPanel } from './conversation-panel';
import type { ConversationExchange, ConversationMessage } from './schema';

vi.mock('./authoring.service', () => ({ readConversation: vi.fn() }));
const policy: LibraryDocument = {
  id: 'd-1',
  name: 'policy.md',
  createdAt: '2026-12-01T09:00:00Z',
  versions: 1,
  latest: 3,
  format: 'markdown',
  sizeBytes: 4096,
  sections: 7,
  updatedAt: '2026-12-01T09:00:00Z',
  updatedBy: 'u-1',
  readBy: 'studio',
  flaggedPages: 0,
};
vi.mock('@/modules/documents', () => ({ listDocuments: () => Promise.resolve({ ok: true, data: [policy] }) }));

const read = vi.mocked(readConversation);

const project: Project = {
  id: 'p-1',
  key: 'credit',
  name: 'Credit',
  description: '',
  createdAt: '2026-09-28T09:00:00Z',
  archivedAt: null,
  role: 'viewer',
};

const question: ConversationMessage = {
  id: 'm-1',
  role: 'person',
  author: { id: 'u-2', email: 'vera@bank.example' },
  createdAt: '2026-12-21T09:00:00Z',
  text: 'Who is eligible?',
  sources: [],
  documents: [{ id: 'd-1', name: 'policy.md', version: 3 }],
};
const answer: ConversationMessage = {
  id: 'm-2',
  role: 'assistant',
  createdAt: '2026-12-21T09:00:01Z',
  text: 'Applicants of 21 to 65.',
  sources: [{ reference: 'policy.md#4', heading: 'Eligibility' }, { reference: 'node:Eligibility' }],
  documents: [],
};

function exchange(overrides: Partial<ConversationExchange> = {}): ConversationExchange {
  return { question, answer, ...overrides };
}

function renderPanel(editable = false, onOpenProposal = vi.fn()) {
  renderWithProviders(
    <ConversationPanel
      project={project}
      decisionKey="credit/salary-loan"
      editable={editable}
      onOpenProposal={onOpenProposal}
    />,
  );
  return onOpenProposal;
}

beforeEach(() => {
  vi.clearAllMocks();
  posted.length = 0;
  read.mockResolvedValue({ ok: true, data: [] });
  streamExchange(exchange(), ['Applicants ', 'of 21 ', 'to 65.']);
});

afterEach(() => {
  vi.unstubAllGlobals();
});

describe('ConversationPanel', () => {
  it('shows the conversation so far with who asked and the sources of each answer', async () => {
    read.mockResolvedValue({ ok: true, data: [question, answer] });
    renderPanel();
    const log = await screen.findByRole('log', { name: 'Conversation' });
    expect(await within(log).findByText('Who is eligible?')).toBeInTheDocument();
    expect(within(log).getByText(/vera@bank.example/)).toBeInTheDocument();
    expect(within(log).getByText('Applicants of 21 to 65.')).toBeInTheDocument();
    const sources = within(log).getByRole('list', { name: 'Sources' });
    expect(within(sources).getByText('policy.md#4')).toBeInTheDocument();
    expect(within(sources).getByText('Eligibility', { selector: '.text-muted-foreground' })).toBeInTheDocument();
    expect(within(sources).getByText('node')).toBeInTheDocument();
    expect(read).toHaveBeenCalledWith('p-1', 'credit/salary-loan');
  });

  it('asks with attached documents, and Enter sends', async () => {
    renderPanel();
    expect(await screen.findByText('Ask about this decision')).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: /attach documents/i }));
    await userEvent.click(await screen.findByRole('checkbox'));
    const attached = screen.getByRole('list', { name: 'Attached documents' });
    expect(within(attached).getByText('policy.md')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: /1 document/i })).toBeInTheDocument();
    await userEvent.type(screen.getByLabelText('Your question'), 'Who is eligible?{Enter}');

    expect(await screen.findByText('Applicants of 21 to 65.')).toBeInTheDocument();
    expect(posted).toEqual([{ decisionKey: 'credit/salary-loan', question: 'Who is eligible?', documents: ['d-1'] }]);
    expect(screen.getByLabelText('Your question')).toHaveValue('');
  });

  it('removes an attached document before sending', async () => {
    renderPanel();
    await userEvent.click(await screen.findByRole('button', { name: /attach documents/i }));
    await userEvent.click(await screen.findByRole('checkbox'));
    await userEvent.click(screen.getByRole('button', { name: 'Remove policy.md' }));
    await userEvent.type(screen.getByLabelText('Your question'), 'Why?');
    await userEvent.click(screen.getByRole('button', { name: /^send$/i }));
    await screen.findByText('Applicants of 21 to 65.');
    expect(posted).toEqual([expect.objectContaining({ documents: [] })]);
  });

  it('opens the proposal a change started', async () => {
    streamExchange(exchange({ answer: { ...answer, proposalId: 'pr-9' } }), ['I will ', 'propose it.']);
    const open = renderPanel(true);
    await userEvent.type(await screen.findByLabelText('Your question'), 'Raise the age limit');
    await userEvent.click(screen.getByRole('button', { name: /^send$/i }));
    await userEvent.click(await screen.findByRole('button', { name: /open the proposal/i }));
    expect(open).toHaveBeenCalledWith('pr-9');
  });

  it('says why a change was not drafted', async () => {
    streamExchange(exchange({ changeNotStarted: 'viewer' }), ['A change.']);
    renderPanel();
    await userEvent.type(await screen.findByLabelText('Your question'), 'Raise the age limit');
    await userEvent.click(screen.getByRole('button', { name: /^send$/i }));
    expect(await screen.findByText(/an editor of the project can ask for it/i)).toBeInTheDocument();

    streamExchange(exchange({ changeNotStarted: 'no_documents' }), ['A change.']);
    await userEvent.type(screen.getByLabelText('Your question'), 'Raise the age limit');
    await userEvent.click(screen.getByRole('button', { name: /^send$/i }));
    expect(await screen.findByText(/attach the documents it rests on/i)).toBeInTheDocument();
  });

  it('keeps the question when the assistant does not answer', async () => {
    streamError(exchange(), 'ASSISTANT_UNAVAILABLE');
    renderPanel();
    await userEvent.type(await screen.findByLabelText('Your question'), 'Who is eligible?');
    read.mockResolvedValue({ ok: true, data: [question] });
    await userEvent.click(screen.getByRole('button', { name: /^send$/i }));
    expect(await screen.findByText(/the assistant did not answer/i)).toBeInTheDocument();
    const log = screen.getByRole('log', { name: 'Conversation' });
    expect(await within(log).findByText('Who is eligible?')).toBeInTheDocument();
    expect(read).toHaveBeenCalledTimes(2);
  });

  it('shows the answer as it is written, then the answer Studio kept', async () => {
    const stream = streamExchange(exchange(), ['Applicants ', 'of 21'], { hold: true });
    renderPanel();
    await userEvent.type(await screen.findByLabelText('Your question'), 'Who is eligible?{Enter}');
    expect(await screen.findByText('Applicants of 21')).toBeInTheDocument();
    expect(screen.getByText('Writing the answer…')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Stop' })).toBeInTheDocument();
    stream.release();
    expect(await screen.findByText('Applicants of 21 to 65.')).toBeInTheDocument();
    expect(screen.queryByText('Writing the answer…')).not.toBeInTheDocument();
    expect(
      within(screen.getByRole('log', { name: 'Conversation' })).getByRole('list', { name: 'Sources' }),
    ).toBeInTheDocument();
    expect(screen.getByRole('button', { name: /^send$/i })).toBeInTheDocument();
  });

  it('shows what the assistant does and its thinking while it works, and keeps none of it', async () => {
    const stream = streamExchange(exchange(), ['Applicants ', 'of 21'], {
      hold: true,
      thinking: ['Section 4 ', 'gives the ages.'],
      holdThinking: true,
    });
    renderPanel();
    await userEvent.type(await screen.findByLabelText('Your question'), 'Who is eligible?{Enter}');
    const steps = await screen.findByLabelText('What the assistant is doing');
    // Thinking: open while it comes, its seconds counted.
    expect(await within(steps).findByText('Thinking…')).toBeInTheDocument();
    expect(within(steps).getByText('Read the decision')).toBeInTheDocument();
    expect(within(steps).getByText('Section 4 gives the ages.')).toBeVisible();
    expect(within(steps).getByRole('button', { name: /thinking/i })).toHaveAttribute('aria-expanded', 'true');
    expect(within(steps).getAllByText(/^\d+ s$/).length).toBeGreaterThan(0);
    expect(screen.getByText('The assistant is thinking.')).toBeInTheDocument();

    // Writing: the thinking folds, and can be opened again.
    stream.think();
    expect(await within(steps).findByText('Writing the answer…')).toBeInTheDocument();
    const thought = within(steps).getByRole('button', { name: /thought/i });
    expect(thought).toHaveAttribute('aria-expanded', 'false');
    await userEvent.click(thought);
    expect(thought).toHaveAttribute('aria-expanded', 'true');
    expect(screen.getByText('Applicants of 21')).toBeInTheDocument();

    // Only the question and the checked answer stay.
    stream.release();
    expect(await screen.findByText('Applicants of 21 to 65.')).toBeInTheDocument();
    expect(screen.queryByLabelText('What the assistant is doing')).not.toBeInTheDocument();
    expect(screen.queryByText('Section 4 gives the ages.')).not.toBeInTheDocument();
  });

  it('shows that it reads the decision before the model answers', async () => {
    const stream = streamExchange(exchange(), ['Applicants of 21 to 65.'], { holdThinking: true });
    renderPanel();
    await userEvent.type(await screen.findByLabelText('Your question'), 'Who is eligible?{Enter}');
    const steps = await screen.findByLabelText('What the assistant is doing');
    expect(within(steps).getByText('Reading the decision…')).toBeInTheDocument();
    expect(within(steps).queryByText('Thinking…')).not.toBeInTheDocument();
    expect(screen.getByText('The assistant is reading the decision.')).toBeInTheDocument();
    stream.think();
    expect(await screen.findByText('Applicants of 21 to 65.')).toBeInTheDocument();
  });

  it('scrolls the conversation on its own, each question an anchor, with a way back to the newest', async () => {
    read.mockResolvedValue({ ok: true, data: [question, answer] });
    renderPanel();
    const log = await screen.findByRole('log', { name: 'Conversation' });
    const asked = (await within(log).findByText('Who is eligible?')).closest('[data-slot="message-scroller-item"]');
    expect(asked).toHaveAttribute('data-scroll-anchor', 'true');
    const answered = within(log).getByText('Applicants of 21 to 65.').closest('[data-slot="message-scroller-item"]');
    expect(answered).toHaveAttribute('data-scroll-anchor', 'false');
    expect(screen.getByRole('region', { name: 'Conversation' })).toContainElement(log);
  });

  it('brings back the questions asked, as in a terminal', async () => {
    streamExchange(exchange(), ['Applicants of 21 to 65.']);
    renderPanel();
    const box = await screen.findByLabelText('Your question');
    await userEvent.type(box, 'Who is eligible?{Enter}');
    await screen.findByRole('button', { name: /^send$/i });
    streamExchange(exchange(), ['Applicants of 21 to 65.']);
    await userEvent.type(box, 'And at 70?{Enter}');
    await waitFor(() => expect(box).toHaveValue(''));
    await screen.findByRole('button', { name: /^send$/i });

    await userEvent.type(box, '{ArrowUp}');
    expect(box).toHaveValue('And at 70?');
    await userEvent.type(box, '{ArrowUp}');
    expect(box).toHaveValue('Who is eligible?');
    await userEvent.type(box, '{ArrowUp}');
    expect(box).toHaveValue('Who is eligible?');
    await userEvent.type(box, '{ArrowDown}');
    expect(box).toHaveValue('And at 70?');
    await userEvent.type(box, '{ArrowDown}');
    expect(box).toHaveValue('');
    // A question being written is left alone.
    await userEvent.type(box, 'Why{ArrowUp}');
    expect(box).toHaveValue('Why');
  });

  it('stops an answer being written, and keeps the question', async () => {
    streamExchange(exchange(), ['Applicants ', 'of 21'], { hold: true });
    renderPanel();
    await userEvent.type(await screen.findByLabelText('Your question'), 'Who is eligible?{Enter}');
    await screen.findByText('Applicants of 21');
    read.mockResolvedValue({ ok: true, data: [question] });
    await userEvent.click(screen.getByRole('button', { name: 'Stop' }));
    expect(screen.queryByText('Applicants of 21')).not.toBeInTheDocument();
    expect(await screen.findByRole('button', { name: /^send$/i })).toBeInTheDocument();
    const log = screen.getByRole('log', { name: 'Conversation' });
    expect(await within(log).findByText('Who is eligible?')).toBeInTheDocument();
    expect(within(log).queryByText('Applicants of 21 to 65.')).not.toBeInTheDocument();
  });

  it('shows only the latest attempt when the model starts its answer again', async () => {
    const encoder = new TextEncoder();
    vi.stubGlobal(
      'fetch',
      vi.fn(async () => {
        const parts = [
          { type: 'start', messageId: 'a-1' },
          { type: 'data-question', data: question },
          { type: 'text-start', id: 't-0' },
          { type: 'text-delta', id: 't-0', delta: 'A first try' },
          { type: 'text-end', id: 't-0' },
          { type: 'data-restart', data: {}, transient: true },
          { type: 'text-start', id: 't-1' },
          { type: 'text-delta', id: 't-1', delta: 'The second try' },
        ];
        let go = () => {};
        const later = new Promise<void>((resolve) => (go = resolve));
        setTimeout(() => go(), 200);
        return new Response(
          new ReadableStream({
            async start(controller) {
              for (const part of parts) controller.enqueue(encoder.encode(`data: ${JSON.stringify(part)}\n\n`));
              await later;
              controller.enqueue(encoder.encode(`data: ${JSON.stringify({ type: 'text-end', id: 't-1' })}\n\n`));
              controller.enqueue(
                encoder.encode(`data: ${JSON.stringify({ type: 'data-exchange', data: exchange() })}\n\n`),
              );
              controller.enqueue(encoder.encode('data: {"type":"finish"}\n\ndata: [DONE]\n\n'));
              controller.close();
            },
          }),
          { headers: { 'content-type': 'text/event-stream' } },
        );
      }),
    );
    renderPanel();
    await userEvent.type(await screen.findByLabelText('Your question'), 'Who is eligible?{Enter}');
    expect(await screen.findByText('The second try')).toBeInTheDocument();
    expect(screen.queryByText('A first try')).not.toBeInTheDocument();
    expect(await screen.findByText('Applicants of 21 to 65.')).toBeInTheDocument();
  });
  it('shows the kept answer once, even before the stream ends', async () => {
    const encoder = new TextEncoder();
    let finish = () => {};
    vi.stubGlobal(
      'fetch',
      vi.fn(async () => {
        const parts = [
          { type: 'start', messageId: 'a-1' },
          { type: 'data-question', data: question },
          { type: 'text-start', id: 't-0' },
          { type: 'text-delta', id: 't-0', delta: 'Applicants of 21 to 65.' },
          { type: 'text-end', id: 't-0' },
          { type: 'data-exchange', data: exchange() },
        ];
        const ended = new Promise<void>((resolve) => (finish = resolve));
        return new Response(
          new ReadableStream({
            async start(controller) {
              for (const part of parts) controller.enqueue(encoder.encode(`data: ${JSON.stringify(part)}\n\n`));
              await ended;
              controller.enqueue(encoder.encode('data: {"type":"finish"}\n\ndata: [DONE]\n\n'));
              controller.close();
            },
          }),
          { headers: { 'content-type': 'text/event-stream' } },
        );
      }),
    );
    renderPanel();
    await userEvent.type(await screen.findByLabelText('Your question'), 'Who is eligible?{Enter}');
    const log = screen.getByRole('log', { name: 'Conversation' });
    expect(await within(log).findByRole('list', { name: 'Sources' })).toBeInTheDocument();
    expect(within(log).getAllByText('Applicants of 21 to 65.')).toHaveLength(1);
    expect(screen.queryByText('Writing the answer…')).not.toBeInTheDocument();
    finish();
    expect(await screen.findByRole('button', { name: /^send$/i })).toBeInTheDocument();
    expect(within(log).getAllByText('Applicants of 21 to 65.')).toHaveLength(1);
  });
});
