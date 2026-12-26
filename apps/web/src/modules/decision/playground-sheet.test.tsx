import { screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';

import { getProposal, listProposals, type Proposal } from '@/modules/authoring';
import type { Project } from '@/modules/project';
import { renderWithProviders } from '@/test/render';

import { simulateDecision } from './decision.service';
import { PlaygroundSheet } from './playground-sheet';

vi.mock('./decision.service', () => ({ simulateDecision: vi.fn() }));
vi.mock('@/modules/authoring', () => ({ listProposals: vi.fn(), getProposal: vi.fn() }));
const licensed = { authoring: true };
vi.mock('@/modules/licence', () => ({ useModule: () => licensed.authoring }));

const simulate = vi.mocked(simulateDecision);

const project: Project = {
  id: 'p-1',
  key: 'credit',
  name: 'Credit',
  description: '',
  createdAt: '2026-09-28T09:00:00Z',
  archivedAt: null,
  role: 'editor',
};

const schema = {
  type: 'object',
  required: ['age'],
  properties: {
    age: { type: 'integer', 'x-donka': { label: { en: 'Age', fr: 'Âge' } } },
    employment: {
      type: 'string',
      enum: ['salaried', 'self-employed'],
      'x-donka': {
        label: { en: 'Employment', fr: 'Emploi' },
        options: {
          salaried: { en: 'Salaried', fr: 'Salarié' },
          'self-employed': { en: 'Self-employed', fr: 'Indépendant' },
        },
      },
    },
    years: {
      type: 'integer',
      'x-donka': {
        label: { en: 'Years in business', fr: 'Années d’activité' },
        when: { field: 'employment', equals: 'self-employed' },
      },
    },
  },
  // The rule the field table writes for a conditional field.
  allOf: [
    {
      if: { required: ['employment'], properties: { employment: { const: 'self-employed' } } },
      then: { required: ['years'] },
    },
  ],
  'x-donka': {
    form: {
      steps: [{ title: { en: 'About you', fr: 'Vous' }, fields: ['age', 'employment', 'years'] }],
      result: {
        field: 'decision',
        values: {
          approve: { outcome: 'favourable', text: { en: 'You look eligible.', fr: 'Vous semblez éligible.' } },
        },
      },
    },
  },
};

const graph = {
  nodes: [
    { id: 'in', type: 'inputNode', name: 'Request', content: { schema: JSON.stringify(schema) } },
    {
      id: 'bureau',
      type: 'customNode',
      name: 'Bureau',
      content: { kind: 'donka.connector', config: { outputKey: 'bureau', mock: { score: 700 } } },
    },
    { id: 'out', type: 'outputNode', name: 'Answer' },
  ],
  edges: [],
};

const ran = (decision: string): ReturnType<typeof simulateDecision> =>
  Promise.resolve({
    ok: true as const,
    data: {
      result: { decision },
      trace: {
        in: { name: 'Request', order: 0, performance: '0.1ms' },
        out: { name: 'Answer', order: 1, performance: '0.2ms' },
      },
      performance: '1ms',
    } as never,
  });

beforeEach(() => {
  vi.clearAllMocks();
  licensed.authoring = true;
  vi.mocked(listProposals).mockResolvedValue({ ok: true, data: [] });
  simulate.mockImplementation(() => ran('approve'));
});

async function open(props: { graph: unknown }) {
  renderWithProviders(
    <PlaygroundSheet project={project} decision={{ id: 'd-1', key: 'credit/loan' }} graph={props.graph} />,
  );
  await userEvent.click(screen.getByRole('button', { name: 'Playground' }));
  return screen.findByRole('dialog');
}

describe('PlaygroundSheet', () => {
  it('takes the input through the form, asking a conditional question when it applies', async () => {
    const sheet = await open({ graph });
    expect(within(sheet).getByText('About you')).toBeInTheDocument();
    await userEvent.type(within(sheet).getByLabelText(/^Age/), '34');
    expect(within(sheet).queryByLabelText('Years in business')).not.toBeInTheDocument();
    await userEvent.selectOptions(within(sheet).getByLabelText('Employment'), 'self-employed');
    expect(within(sheet).getByRole('option', { name: 'Self-employed' })).toBeInTheDocument();
    await userEvent.type(within(sheet).getByLabelText('Years in business'), '3');
    await userEvent.click(within(sheet).getByRole('button', { name: 'Run' }));

    expect(simulate).toHaveBeenCalledWith(
      'p-1',
      'd-1',
      graph,
      { age: 34, employment: 'self-employed', years: 3 },
      undefined,
    );
    const draft = await within(sheet).findByRole('region', { name: 'Current draft' });
    expect(within(draft).getByText('You look eligible.')).toBeInTheDocument();
    expect(within(draft).getByText('Favourable')).toBeInTheDocument();
    expect(within(draft).getByText('Trace (2 nodes)')).toBeInTheDocument();
  });

  it('sends a connector answer set by hand, and refuses one that is not JSON', async () => {
    const sheet = await open({ graph });
    await userEvent.click(within(sheet).getByRole('checkbox', { name: /set bureau's answer by hand/i }));
    const answer = within(sheet).getByLabelText("Bureau's answer");
    expect(answer).toHaveValue(JSON.stringify({ score: 700 }, null, 2));
    await userEvent.clear(answer);
    await userEvent.type(answer, '{{"score": 420}');
    await userEvent.click(within(sheet).getByRole('button', { name: 'Run' }));
    expect(simulate).toHaveBeenCalledWith('p-1', 'd-1', graph, {}, { bureau: { score: 420 } });

    simulate.mockClear();
    await userEvent.type(answer, 'oops');
    await userEvent.click(within(sheet).getByRole('button', { name: 'Run' }));
    expect(simulate).not.toHaveBeenCalled();
    expect(within(sheet).getByRole('alert')).toHaveTextContent('Bureau is not valid JSON.');
  });

  it('runs a proposal beside the draft on the same input, with the sources it cites', async () => {
    const proposed = { ...graph, nodes: graph.nodes.map((node) => ({ ...node, name: `${node.name}!` })) };
    const proposal = {
      id: 'pr-1',
      status: 'ready',
      requestedBy: { id: 'u-1', email: 'eddie@bank.example' },
      requestedAt: '2026-12-21T09:00:00Z',
      proposal: {
        graph: proposed,
        changes: [
          {
            target: 'Rules',
            description: 'Age 21',
            sources: [{ reference: 'policy.md#4', heading: 'Eligibility' }],
            assumption: false,
          },
        ],
      },
    } as unknown as Proposal;
    vi.mocked(listProposals).mockResolvedValue({ ok: true, data: [proposal] });
    vi.mocked(getProposal).mockResolvedValue({ ok: true, data: proposal });
    simulate.mockImplementation((_p, _d, content) => ran(content === proposed ? 'decline' : 'approve'));

    const sheet = await open({ graph });
    await userEvent.selectOptions(await within(sheet).findByLabelText('Run a proposal beside the draft'), 'pr-1');
    await userEvent.type(within(sheet).getByLabelText(/^Age/), '19');
    await userEvent.click(within(sheet).getByRole('button', { name: 'Run' }));

    expect(simulate).toHaveBeenCalledTimes(2);
    expect(simulate).toHaveBeenCalledWith('p-1', 'd-1', proposed, { age: 19 }, undefined);
    const other = await within(sheet).findByRole('region', { name: 'Proposal' });
    expect(within(other).getByText(/"decline"/)).toBeInTheDocument();
    expect(within(other).getByText('policy.md#4 · Eligibility')).toBeInTheDocument();
    expect(within(sheet).getByRole('region', { name: 'Current draft' })).toHaveTextContent('approve');
  });

  it('takes JSON when the decision has no contract', async () => {
    const sheet = await open({ graph: { nodes: [{ id: 'in', type: 'inputNode' }], edges: [] } });
    const input = within(sheet).getByRole('textbox', { name: 'Input' });
    await userEvent.clear(input);
    await userEvent.type(input, '{{"x": 1}');
    await userEvent.click(within(sheet).getByRole('button', { name: 'Run' }));
    expect(simulate).toHaveBeenCalledWith('p-1', 'd-1', expect.anything(), { x: 1 }, undefined);
  });
});
