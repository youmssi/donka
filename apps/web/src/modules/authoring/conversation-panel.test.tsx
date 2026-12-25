import { screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';

import type { LibraryDocument } from '@/modules/documents';
import type { Project } from '@/modules/project';
import { renderWithProviders } from '@/test/render';

import { askAssistant, readConversation } from './authoring.service';
import { ConversationPanel } from './conversation-panel';
import type { ConversationExchange, ConversationMessage } from './schema';

vi.mock('./authoring.service', () => ({ readConversation: vi.fn(), askAssistant: vi.fn() }));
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
const ask = vi.mocked(askAssistant);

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
  read.mockResolvedValue({ ok: true, data: [] });
  ask.mockResolvedValue({ ok: true, data: exchange() });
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

    expect(ask).toHaveBeenCalledWith('p-1', {
      decisionKey: 'credit/salary-loan',
      question: 'Who is eligible?',
      documents: ['d-1'],
    });
    expect(await screen.findByText('Applicants of 21 to 65.')).toBeInTheDocument();
    expect(screen.getByLabelText('Your question')).toHaveValue('');
  });

  it('removes an attached document before sending', async () => {
    renderPanel();
    await userEvent.click(await screen.findByRole('button', { name: /attach documents/i }));
    await userEvent.click(await screen.findByRole('checkbox'));
    await userEvent.click(screen.getByRole('button', { name: 'Remove policy.md' }));
    await userEvent.type(screen.getByLabelText('Your question'), 'Why?');
    await userEvent.click(screen.getByRole('button', { name: /^send$/i }));
    expect(ask).toHaveBeenCalledWith('p-1', expect.objectContaining({ documents: [] }));
  });

  it('opens the proposal a change started', async () => {
    ask.mockResolvedValue({ ok: true, data: exchange({ answer: { ...answer, proposalId: 'pr-9' } }) });
    const open = renderPanel(true);
    await userEvent.type(await screen.findByLabelText('Your question'), 'Raise the age limit');
    await userEvent.click(screen.getByRole('button', { name: /^send$/i }));
    await userEvent.click(await screen.findByRole('button', { name: /open the proposal/i }));
    expect(open).toHaveBeenCalledWith('pr-9');
  });

  it('says why a change was not drafted', async () => {
    ask.mockResolvedValue({ ok: true, data: exchange({ changeNotStarted: 'viewer' }) });
    renderPanel();
    await userEvent.type(await screen.findByLabelText('Your question'), 'Raise the age limit');
    await userEvent.click(screen.getByRole('button', { name: /^send$/i }));
    expect(await screen.findByText(/an editor of the project can ask for it/i)).toBeInTheDocument();

    ask.mockResolvedValue({ ok: true, data: exchange({ changeNotStarted: 'no_documents' }) });
    await userEvent.type(screen.getByLabelText('Your question'), 'Raise the age limit');
    await userEvent.click(screen.getByRole('button', { name: /^send$/i }));
    expect(await screen.findByText(/attach the documents it rests on/i)).toBeInTheDocument();
  });

  it('keeps the question when the assistant does not answer', async () => {
    ask.mockResolvedValue({ ok: false, error: { code: 'ASSISTANT_UNAVAILABLE' } });
    renderPanel();
    await userEvent.type(await screen.findByLabelText('Your question'), 'Who is eligible?');
    read.mockResolvedValue({ ok: true, data: [question] });
    await userEvent.click(screen.getByRole('button', { name: /^send$/i }));
    expect(await screen.findByText(/the assistant did not answer/i)).toBeInTheDocument();
    const log = screen.getByRole('log', { name: 'Conversation' });
    expect(await within(log).findByText('Who is eligible?')).toBeInTheDocument();
    expect(read).toHaveBeenCalledTimes(2);
  });
});
