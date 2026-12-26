import { screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { useState } from 'react';

import type { Project } from '@/modules/project';
import { renderWithProviders } from '@/test/render';

import { getReading } from './authoring.service';
import { PlanPanel } from './plan-panel';
import type { Plan, Reading } from './schema';

vi.mock('./authoring.service', () => ({ getReading: vi.fn() }));

const project: Project = {
  id: 'p-1',
  key: 'credit',
  name: 'Credit',
  description: '',
  createdAt: '2026-09-28T09:00:00Z',
  archivedAt: null,
  role: 'editor',
};

const reading: Reading = {
  id: 'r-1',
  status: 'confirmed',
  documents: [{ id: 'd-1', name: 'policy.md', version: 3 }],
  requestedBy: { id: 'u-1', email: 'eddie@bank.example' },
  requestedAt: '2026-12-25T09:00:00Z',
  model: 'qwen3:8b',
  sectionsTotal: 3,
  sectionsRead: 3,
  rules: 3,
  fields: 2,
  calls: 3,
  inputTokens: 900,
  outputTokens: 100,
  seconds: 4,
};

const base: Plan = {
  status: 'drafting',
  requestedBy: { id: 'u-1', email: 'eddie@bank.example' },
  requestedAt: '2026-12-25T10:00:00Z',
  drafts: 3,
  decisionsTotal: 2,
  decisionsDrafted: 1,
  inputTokens: 0,
  outputTokens: 0,
  seconds: 0,
};

const ready: Plan = {
  ...base,
  status: 'ready',
  decisionsDrafted: 2,
  inputTokens: 9000,
  outputTokens: 3000,
  seconds: 42,
  request: 'The salary loan.',
  decisionKey: 'credit/salary-loan',
  decisions: [
    {
      key: 'credit/salary-loan-eligibility',
      name: 'Eligibility',
      rules: [0, 1],
      proposalId: 'pr-1',
      scores: [
        { passed: 4, total: 9, valid: false },
        { passed: 8, total: 9, valid: true },
        { passed: 6, total: 9, valid: false },
      ],
      kept: 1,
      findings: [{ kind: 'gap', text: 'Eligibility: no row answers Age >= 21, Income < 1500000' }],
    },
    {
      key: 'credit/salary-loan-term',
      name: 'Term',
      rules: [2],
      scores: [],
      kept: 0,
      findings: [],
      error: 'the model is unreachable',
    },
  ],
  conflicts: [{ text: 'Two sections set the minimum age', rules: [0, 1] }],
  gaps: [],
  unassigned: [],
  coverage: {
    sections: [
      {
        reference: 'policy.md#4',
        heading: 'Eligibility',
        rules: [
          {
            condition: 'the applicant is under 21',
            action: 'decline',
            decision: 'credit/salary-loan-eligibility',
            cited: true,
          },
          {
            condition: 'the income is under 1 500 000 GNF',
            action: 'decline',
            decision: 'credit/salary-loan-eligibility',
            cited: true,
          },
        ],
      },
      {
        reference: 'policy.md#5',
        heading: 'Amount and term',
        rules: [
          {
            condition: 'the term is over 36 months',
            action: 'decline',
            decision: 'credit/salary-loan-term',
            cited: false,
          },
        ],
      },
      { reference: 'policy.md#1', heading: 'Purpose', rules: [] },
    ],
    withoutRules: ['policy.md#1'],
    questions: [
      { kind: 'conflict', text: 'Two sections set the minimum age', sources: ['policy.md#4'] },
      {
        kind: 'question',
        text: 'How are self-employed applicants treated?',
        decision: 'credit/salary-loan-eligibility',
        sources: [],
      },
      { kind: 'gap', text: 'Eligibility: no row answers', decision: 'credit/salary-loan-eligibility', sources: [] },
    ],
    withRules: 2,
    covered: 1,
  },
};

describe('PlanPanel', () => {
  it('follows the drafting, then lists the decisions, their best draft and the coverage', async () => {
    const onChange = vi.fn();
    const onOpenProposal = vi.fn();
    vi.mocked(getReading).mockResolvedValue({ ok: true, data: { ...reading, plan: ready } });
    function Followed() {
      const [current, setCurrent] = useState<Reading>({ ...reading, plan: base });
      return (
        <PlanPanel
          project={project}
          reading={current}
          plan={current.plan as Plan}
          onChange={(next) => {
            onChange(next);
            setCurrent(next);
          }}
          onOpenProposal={onOpenProposal}
        />
      );
    }
    renderWithProviders(<Followed />);
    const panel = screen.getByRole('region', { name: 'Decisions found across the documents' });
    expect(within(panel).getByText(/1 of 2 decisions drafted/)).toBeInTheDocument();
    expect(within(panel).getByRole('progressbar')).toHaveAttribute('aria-valuenow', '1');
    await vi.waitFor(() => expect(onChange).toHaveBeenCalled(), { timeout: 4000 });
    expect(getReading).toHaveBeenCalledWith('p-1', 'r-1');

    expect(await within(panel).findByText('Drafted')).toBeInTheDocument();
    expect(within(panel).getByText(/3 drafts per decision · 12,000 tokens · 42 s/)).toBeInTheDocument();
    const decisions = within(panel).getByRole('list', { name: 'Decisions' });
    expect(within(decisions).getByText('Eligibility')).toBeInTheDocument();
    expect(within(decisions).getByText(/2 rules · best of 3 drafts passes 8 of 9 scenarios/)).toBeInTheDocument();
    expect(within(decisions).getByText(/no row answers Age >= 21/)).toBeInTheDocument();
    expect(within(decisions).getByText('Not drafted: the model is unreachable')).toBeInTheDocument();
    await userEvent.click(within(decisions).getByRole('button', { name: 'Open the proposal' }));
    expect(onOpenProposal).toHaveBeenCalledWith('pr-1');

    // Which sections became which rules and decisions, and what is still open.
    expect(within(panel).getByText('1 of 2 sections with a rule are cited by a draft.')).toBeInTheDocument();
    const coverage = within(panel).getByRole('list', { name: 'Sections and the decisions their rules went to' });
    expect(within(coverage).getByText('When the term is over 36 months: decline')).toBeInTheDocument();
    expect(within(coverage).getByText('Term · not cited')).toBeInTheDocument();
    expect(within(panel).getByText('No rule in policy.md#1.')).toBeInTheDocument();
    const questions = within(panel).getByRole('list', { name: 'Open questions' });
    expect(within(questions).getByText('How are self-employed applicants treated?')).toBeInTheDocument();
    expect(within(questions).getByText('Two sections set the minimum age')).toBeInTheDocument();
    // A table check's finding stays with its decision.
    expect(within(questions).queryByText('Eligibility: no row answers')).not.toBeInTheDocument();
  });

  it('says why a plan failed', () => {
    renderWithProviders(
      <PlanPanel
        project={project}
        reading={reading}
        plan={{ ...base, status: 'failed', error: 'no rule to draft from' }}
        onChange={vi.fn()}
        onOpenProposal={vi.fn()}
      />,
    );
    expect(screen.getByText('The plan stopped: no rule to draft from')).toBeInTheDocument();
    expect(screen.queryByRole('progressbar')).not.toBeInTheDocument();
  });
});
