import { screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';

import type { LibraryDocument } from '@/modules/documents';
import type { Project } from '@/modules/project';
import { renderWithProviders } from '@/test/render';
import { streamExchange } from '@/test/ui-stream';

import { AssistantSheet } from './assistant-sheet';
import {
  acceptProposal,
  askForProposal,
  discardProposal,
  getProposal,
  listProposals,
  confirmFields,
  getReading,
  planDecisions,
  readConversation,
  startReading,
} from './authoring.service';
import type { Proposal, Reading } from './schema';

vi.mock('./authoring.service', () => ({
  listProposals: vi.fn(),
  askForProposal: vi.fn(),
  getProposal: vi.fn(),
  acceptProposal: vi.fn(),
  discardProposal: vi.fn(),
  readConversation: vi.fn(),
  // A decision that has been asked about has a thread: the panel opens the one last worked in.
  listConversations: vi.fn(() =>
    Promise.resolve({
      ok: true,
      data: [
        {
          id: 'c-1',
          decisionKey: 'credit/salary-loan',
          title: null,
          createdAt: '2026-12-21T09:00:00Z',
          archivedAt: null,
          messages: 0,
          lastAt: null,
        },
      ],
    }),
  ),
  startConversation: vi.fn(),
  renameConversation: vi.fn(),
  archiveConversation: vi.fn(),
  removeConversation: vi.fn(),
  startReading: vi.fn(),
  getReading: vi.fn(),
  confirmFields: vi.fn(),
  planDecisions: vi.fn(),
}));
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
const licensed = { authoring: true };
vi.mock('@/modules/licence', () => ({ useModule: () => licensed.authoring }));

const ask = vi.mocked(askForProposal);
const read = vi.mocked(getProposal);
const accept = vi.mocked(acceptProposal);
const discard = vi.mocked(discardProposal);

const project = (role: Project['role']): Project => ({
  id: 'p-1',
  key: 'credit',
  name: 'Credit',
  description: '',
  createdAt: '2026-09-28T09:00:00Z',
  archivedAt: null,
  role,
});

const graph = {
  nodes: [
    { id: 'in', type: 'inputNode', name: 'Request', content: { schema: '{"type":"object"}' } },
    { id: 'rules', type: 'decisionTableNode', name: 'Eligibility', content: { rules: [] } },
    { id: 'out', type: 'outputNode', name: 'Answer' },
  ],
  edges: [],
};

function proposal(overrides: Partial<Proposal> = {}): Proposal {
  return {
    id: 'pr-1',
    decisionKey: 'credit/salary-loan',
    decisionId: null,
    status: 'ready',
    requestedBy: { id: 'u-1', email: 'eddie@bank.example' },
    requestedAt: '2026-12-21T09:00:00Z',
    documents: [{ id: 'd-1', name: 'policy.md', version: 3 }],
    model: 'qwen3:8b',
    attempts: 1,
    passed: true,
    inputTokens: 900,
    outputTokens: 300,
    seconds: 41,
    error: null,
    taken: null,
    decidedBy: null,
    decidedAt: null,
    request: 'The salary loan eligibility.',
    proposal: {
      summary: 'Approves salaried applicants of 21 or more within the debt ratio.',
      graph,
      scenarios: [
        { name: 'Approved', input: { age: 30 }, expected: { decision: 'approve' } },
        { name: 'Too young', input: { age: 19 }, expected: { decision: 'decline' } },
      ],
      changes: [
        {
          target: 'Eligibility',
          description: 'Age 21 or more',
          sources: [{ reference: 'policy.md#4', heading: 'Eligibility' }],
          assumption: false,
        },
        { target: 'contract', description: 'Labels in English and French', sources: [], assumption: true },
      ],
      questions: [{ text: 'Which income counts for the self-employed?', sources: [] }],
      checks: {
        graph: null,
        scenarios: [
          { name: 'Approved', passed: true, problems: [] },
          { name: 'Too young', passed: true, problems: [] },
        ],
        unknownSources: [],
      },
      passedFirst: true,
    },
    ...overrides,
  };
}

afterEach(() => {
  vi.unstubAllGlobals();
});

beforeEach(() => {
  vi.clearAllMocks();
  licensed.authoring = true;
  vi.mocked(listProposals).mockResolvedValue({ ok: true, data: [] });
  ask.mockResolvedValue({ ok: true, data: proposal({ status: 'drafting', proposal: null, passed: null }) });
  read.mockResolvedValue({ ok: true, data: proposal() });
  vi.mocked(readConversation).mockResolvedValue({ ok: true, data: [] });
});

async function openSheet(name: RegExp) {
  await userEvent.click(screen.getByRole('button', { name }));
  return screen.findByRole('dialog');
}

/** Beside a decision the sheet opens on the conversation; this goes to the proposals. */
async function openProposals(name: RegExp) {
  const sheet = await openSheet(name);
  await userEvent.click(within(sheet).getByRole('tab', { name: 'Proposals' }));
  return sheet;
}

describe('AssistantSheet', () => {
  it('asks for a new decision from chosen documents and shows the proposal with its sources and checks', async () => {
    const onAccepted = vi.fn();
    renderWithProviders(<AssistantSheet project={project('editor')} editable onAccepted={onAccepted} />);
    const sheet = await openSheet(/draft from documents/i);

    await userEvent.type(within(sheet).getByLabelText('Decision key'), 'credit/salary-loan');
    await userEvent.click(await within(sheet).findByRole('checkbox'));
    await userEvent.type(within(sheet).getByLabelText(/what should the decision do/i), 'The salary loan eligibility.');
    expect(within(sheet).getByText(/sent to this installation's language model/i)).toBeInTheDocument();
    await userEvent.click(within(sheet).getByRole('button', { name: /ask for a proposal/i }));

    expect(ask).toHaveBeenCalledWith('p-1', {
      request: 'The salary loan eligibility.',
      decisionKey: 'credit/salary-loan',
      documents: ['d-1'],
    });
    expect(await within(sheet).findByText(/approves salaried applicants/i)).toBeInTheDocument();
    expect(within(sheet).getByText('The proposal passed every check')).toBeInTheDocument();
    expect(within(sheet).getByText('policy.md#4 · Eligibility')).toBeInTheDocument();
    expect(within(sheet).getByText('Assumption: no source')).toBeInTheDocument();
    expect(within(sheet).getByText(/which income counts/i)).toBeInTheDocument();
    // A new decision: every node is added.
    expect(within(sheet).getByText('Adds “Eligibility”')).toBeInTheDocument();

    accept.mockResolvedValue({ ok: true, data: proposal({ status: 'accepted', decisionId: 'dec-1' }) });
    await userEvent.click(within(sheet).getByRole('button', { name: /accept the selection/i }));
    expect(accept).toHaveBeenCalledWith('p-1', 'pr-1', { graph: true, scenarios: [0, 1], revision: undefined });
    expect(onAccepted).toHaveBeenCalledWith(expect.objectContaining({ status: 'accepted' }));
  });

  it('saves the editor’s edits first and sends the revision when a change takes the graph', async () => {
    read.mockResolvedValue({ ok: true, data: proposal({ decisionId: 'dec-1' }) });
    vi.mocked(listProposals).mockResolvedValue({ ok: true, data: [proposal({ decisionId: 'dec-1' })] });
    accept.mockResolvedValue({ ok: true, data: proposal({ status: 'accepted' }) });
    const prepare = vi.fn().mockResolvedValue(7);
    const current = { nodes: graph.nodes.filter((node) => node.id !== 'out') };
    renderWithProviders(
      <AssistantSheet
        project={project('editor')}
        decision={{ key: 'credit/salary-loan', graph: current }}
        editable
        prepare={prepare}
        onAccepted={vi.fn()}
      />,
    );
    const sheet = await openProposals(/^assistant$/i);
    await userEvent.click(await within(sheet).findByRole('button', { name: /ready, checks passed/i }));
    expect(await within(sheet).findByText('Adds “Answer”')).toBeInTheDocument();
    expect(within(sheet).queryByText('Adds “Eligibility”')).not.toBeInTheDocument();

    // Only the second scenario.
    await userEvent.click(within(sheet).getByRole('checkbox', { name: /scenario “approved”/i }));
    await userEvent.click(within(sheet).getByRole('button', { name: /accept the selection/i }));
    expect(prepare).toHaveBeenCalled();
    expect(accept).toHaveBeenCalledWith('p-1', 'pr-1', { graph: true, scenarios: [1], revision: 7 });
  });

  it('does not take the graph when the edits could not be saved', async () => {
    vi.mocked(listProposals).mockResolvedValue({ ok: true, data: [proposal()] });
    renderWithProviders(
      <AssistantSheet
        project={project('editor')}
        decision={{ key: 'credit/salary-loan', graph }}
        editable
        prepare={() => Promise.resolve(null)}
        onAccepted={vi.fn()}
      />,
    );
    const sheet = await openProposals(/^assistant$/i);
    await userEvent.click(await within(sheet).findByRole('button', { name: /ready, checks passed/i }));
    await userEvent.click(await within(sheet).findByRole('button', { name: /accept the selection/i }));
    expect(accept).not.toHaveBeenCalled();
    expect(within(sheet).getByText(/could not be saved/i)).toBeInTheDocument();
  });

  it('shows what still fails, and discards', async () => {
    const failing = proposal({
      passed: false,
      attempts: 3,
      proposal: {
        ...(proposal().proposal as NonNullable<Proposal['proposal']>),
        passedFirst: false,
        checks: {
          graph: 'The graph has no outputNode, so the decision answers nothing.',
          scenarios: [],
          unknownSources: ['policy.md#99'],
        },
      },
    });
    vi.mocked(listProposals).mockResolvedValue({ ok: true, data: [failing] });
    read.mockResolvedValue({ ok: true, data: failing });
    discard.mockResolvedValue({
      ok: true,
      data: { ...failing, status: 'discarded', decidedBy: { id: 'u-1', email: 'eddie@bank.example' } },
    });
    renderWithProviders(<AssistantSheet project={project('editor')} editable onAccepted={vi.fn()} />);
    const sheet = await openSheet(/draft from documents/i);
    await userEvent.click(await within(sheet).findByRole('button', { name: /ready, checks failed/i }));
    expect(await within(sheet).findByText('The proposal still fails after 3 attempts')).toBeInTheDocument();
    expect(within(sheet).getByText(/no outputNode/)).toBeInTheDocument();
    expect(within(sheet).getAllByText(/policy.md#99/).length).toBeGreaterThan(0);
    await userEvent.click(within(sheet).getByRole('button', { name: /^discard$/i }));
    expect(discard).toHaveBeenCalledWith('p-1', 'pr-1');
    expect(await within(sheet).findByText('Discarded by eddie@bank.example.')).toBeInTheDocument();
  });

  it('says when drafting is under way or failed', async () => {
    read.mockResolvedValueOnce({
      ok: true,
      data: proposal({ status: 'failed', proposal: null, error: 'the model did not answer' }),
    });
    vi.mocked(listProposals).mockResolvedValue({ ok: true, data: [proposal({ status: 'failed' })] });
    renderWithProviders(<AssistantSheet project={project('editor')} editable onAccepted={vi.fn()} />);
    const sheet = await openSheet(/draft from documents/i);
    await userEvent.click(await within(sheet).findByRole('button', { name: /failed/i }));
    expect(await within(sheet).findByText('No proposal came back')).toBeInTheDocument();
    expect(within(sheet).getByText('the model did not answer')).toBeInTheDocument();
  });

  it('lets a viewer read proposals without asking or deciding', async () => {
    vi.mocked(listProposals).mockResolvedValue({ ok: true, data: [proposal()] });
    renderWithProviders(
      <AssistantSheet
        project={project('viewer')}
        decision={{ key: 'credit/salary-loan', graph }}
        editable={false}
        onAccepted={vi.fn()}
      />,
    );
    const sheet = await openProposals(/^assistant$/i);
    expect(within(sheet).queryByRole('button', { name: /ask for a proposal/i })).not.toBeInTheDocument();
    await userEvent.click(await within(sheet).findByRole('button', { name: /ready, checks passed/i }));
    expect(await within(sheet).findByText(/approves salaried applicants/i)).toBeInTheDocument();
    expect(within(sheet).queryByRole('button', { name: /accept the selection/i })).not.toBeInTheDocument();
  });

  it('opens on the conversation beside a decision, and opens a proposal a change started', async () => {
    streamExchange(
      {
        question: {
          id: 'm-1',
          role: 'person',
          author: { id: 'u-1', email: 'eddie@bank.example' },
          createdAt: '2026-12-21T09:00:00Z',
          text: 'Apply the new minimum income',
          sources: [],
          documents: [{ id: 'd-1', name: 'policy.md', version: 3 }],
        },
        answer: {
          id: 'm-2',
          role: 'assistant',
          createdAt: '2026-12-21T09:00:01Z',
          text: 'I will propose the new minimum income.',
          sources: [{ reference: 'policy.md#4', heading: 'Eligibility' }],
          documents: [],
          proposalId: 'pr-1',
        },
      },
      ['I will propose ', 'the new minimum income.'],
    );
    renderWithProviders(
      <AssistantSheet
        project={project('editor')}
        decision={{ key: 'credit/salary-loan', graph }}
        editable
        onAccepted={vi.fn()}
      />,
    );
    const sheet = await openSheet(/^assistant$/i);
    expect(within(sheet).getByRole('tab', { name: 'Ask' })).toHaveAttribute('aria-selected', 'true');
    await userEvent.type(await within(sheet).findByLabelText('Your question'), 'Apply the new minimum income');
    await userEvent.click(within(sheet).getByRole('button', { name: /^send$/i }));
    await userEvent.click(await within(sheet).findByRole('button', { name: /open the proposal/i }));
    expect(read).toHaveBeenCalledWith('p-1', 'pr-1');
    expect(await within(sheet).findByText(/approves salaried applicants/i)).toBeInTheDocument();
  });

  it('reads the documents section by section, then drafts with the data the editor confirmed', async () => {
    const reading = (overrides: Partial<Reading> = {}): Reading => ({
      id: 'r-1',
      status: 'reading',
      documents: [{ id: 'd-1', name: 'policy.md', version: 3 }],
      requestedBy: { id: 'u-1', email: 'eddie@bank.example' },
      requestedAt: '2026-12-25T09:00:00Z',
      model: 'qwen3:8b',
      sectionsTotal: 3,
      sectionsRead: 1,
      rules: 0,
      fields: 0,
      calls: 1,
      inputTokens: 900,
      outputTokens: 100,
      seconds: 0,
      ...overrides,
    });
    const read = reading({
      status: 'ready',
      sectionsRead: 3,
      rules: 1,
      fields: 1,
      calls: 2,
      sections: [
        { reference: 'policy.md#1', heading: 'Credit policy', rules: [], data: [], skipped: true },
        {
          reference: 'policy.md#4',
          heading: 'Eligibility',
          rules: [{ condition: 'the applicant is under 21', action: 'decline' }],
          data: ['applicant.age'],
          skipped: false,
        },
        { reference: 'policy.md#5', heading: 'Contacts', rules: [], data: [], skipped: false },
      ],
      data: [
        {
          name: 'applicant.age',
          type: 'integer',
          unit: 'years',
          values: [],
          description: 'Age',
          sections: ['policy.md#4'],
        },
      ],
    });
    vi.mocked(startReading).mockResolvedValue({ ok: true, data: reading() });
    vi.mocked(getReading).mockResolvedValue({ ok: true, data: read });
    vi.mocked(confirmFields).mockImplementation((_p, _r, fields) =>
      Promise.resolve({ ok: true, data: { ...read, status: 'confirmed', confirmed: fields } }),
    );
    renderWithProviders(<AssistantSheet project={project('editor')} editable onAccepted={vi.fn()} />);
    const sheet = await openSheet(/draft from documents/i);
    await userEvent.type(within(sheet).getByLabelText('Decision key'), 'credit/salary-loan');
    await userEvent.click(await within(sheet).findByRole('checkbox'));
    await userEvent.type(within(sheet).getByLabelText(/what should the decision do/i), 'The salary loan eligibility.');
    await userEvent.click(within(sheet).getByRole('button', { name: /read the documents section by section first/i }));
    expect(startReading).toHaveBeenCalledWith('p-1', ['d-1']);

    // While it reads: how far it has gone, and what it cost so far.
    const panel = within(sheet).getByRole('region', { name: 'Section-by-section reading' });
    expect(within(panel).getByText(/1 of 3 sections · 1 call · 1,000 tokens/)).toBeInTheDocument();
    expect(within(panel).getByRole('progressbar')).toHaveAttribute('aria-valuenow', '1');
    expect(within(sheet).getByRole('button', { name: /confirm the data to ask for a proposal/i })).toBeDisabled();

    // Once read: the rules section by section, and the data to confirm.
    expect(
      await within(panel).findByText('When the applicant is under 21: decline', {}, { timeout: 4000 }),
    ).toBeInTheDocument();
    expect(within(panel).getByText(/1 rule found in 1 section/)).toBeInTheDocument();
    expect(within(panel).getByText('No rule in policy.md#5.')).toBeInTheDocument();
    expect(within(panel).getByLabelText('Field name')).toHaveValue('applicant.age');
    await userEvent.clear(within(panel).getByLabelText('Unit'));
    await userEvent.type(within(panel).getByLabelText('Unit'), 'full years');
    await userEvent.click(within(panel).getByRole('button', { name: 'Add a field' }));
    const names = within(panel).getAllByLabelText('Field name');
    await userEvent.type(names[1] as HTMLElement, 'applicant.monthlyIncome');
    await userEvent.click(within(panel).getByRole('button', { name: 'Confirm the data' }));
    expect(confirmFields).toHaveBeenCalledWith('p-1', 'r-1', [
      expect.objectContaining({ name: 'applicant.age', type: 'integer', unit: 'full years' }),
      expect.objectContaining({ name: 'applicant.monthlyIncome', type: 'string' }),
    ]);
    expect(await within(panel).findByRole('button', { name: 'Data confirmed' })).toBeDisabled();

    // Or the rules grouped into decisions, each drafted alone (DNK-123).
    vi.mocked(planDecisions).mockResolvedValue({
      ok: true,
      data: {
        ...read,
        status: 'confirmed',
        plan: {
          status: 'failed',
          requestedAt: '2026-12-25T10:00:00Z',
          drafts: 1,
          decisionsTotal: 0,
          decisionsDrafted: 0,
          inputTokens: 0,
          outputTokens: 0,
          seconds: 0,
          error: 'no rule to draft from',
        },
      },
    });
    await userEvent.click(within(sheet).getByRole('button', { name: /group into decisions and draft each/i }));
    expect(planDecisions).toHaveBeenCalledWith('p-1', 'r-1', {
      request: 'The salary loan eligibility.',
      decisionKey: 'credit/salary-loan',
    });
    expect(
      await within(sheet).findByRole('region', { name: 'Decisions found across the documents' }),
    ).toBeInTheDocument();

    await userEvent.click(within(sheet).getByRole('button', { name: /ask for a proposal/i }));
    expect(ask).toHaveBeenCalledWith('p-1', {
      request: 'The salary loan eligibility.',
      decisionKey: 'credit/salary-loan',
      documents: [],
      readingId: 'r-1',
    });
  }, 15_000);

  it('is hidden when authoring is off', () => {
    licensed.authoring = false;
    renderWithProviders(<AssistantSheet project={project('editor')} editable onAccepted={vi.fn()} />);
    expect(screen.queryByRole('button', { name: /draft from documents/i })).not.toBeInTheDocument();
  });
});
