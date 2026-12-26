import { screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';

import { renderWithProviders } from '@/test/render';

import { AssignmentRulesButton } from './assignment-rules';
import { addRule, listRules, removeRule } from './intake.service';

vi.mock('./intake.service', async (original) => ({
  ...(await original<typeof import('./intake.service')>()),
  listRules: vi.fn(),
  addRule: vi.fn(),
  removeRule: vi.fn(),
}));

vi.mock('@/modules/project/project.service', () => ({
  listMembers: vi.fn(() =>
    Promise.resolve({
      ok: true,
      data: [
        { userId: 'u-grace', email: 'grace@bank.example', role: 'editor' },
        { userId: 'u-olu', email: 'olu@bank.example', role: 'owner' },
      ],
    }),
  ),
}));

vi.mock('@/modules/decision', async (original) => ({
  ...(await original<typeof import('@/modules/decision')>()),
  useDecisionList: () => ({ data: { ok: true, data: [{ key: 'salary-loan' }, { key: 'credit-application' }] } }),
}));

const project = {
  id: 'p-1',
  key: 'retail',
  name: 'Retail',
  description: '',
  createdAt: '2026-09-28T09:00:00Z',
  archivedAt: null,
  role: 'owner' as const,
};

const rule = {
  id: 'r-1',
  decisionKey: 'salary-loan',
  branch: 'Kaloum',
  assigneeId: 'u-grace',
  createdBy: 'u-olu',
  createdAt: '2026-12-20T09:00:00Z',
};

beforeEach(() => {
  vi.clearAllMocks();
  vi.mocked(listRules).mockResolvedValue({ ok: true, data: [rule] });
});

it('is not offered to editors', () => {
  renderWithProviders(<AssignmentRulesButton project={{ ...project, role: 'editor' }} />);
  expect(screen.queryByRole('button', { name: 'Assignment' })).not.toBeInTheDocument();
});

it('lists the rules with their member and removes one', async () => {
  vi.mocked(removeRule).mockResolvedValue({ ok: true, data: null });
  renderWithProviders(<AssignmentRulesButton project={project} />);
  await userEvent.click(screen.getByRole('button', { name: 'Assignment' }));

  const list = await screen.findByRole('list', { name: 'Assignment rules' });
  expect(await within(list).findByText('salary-loan · Kaloum → grace@bank.example')).toBeInTheDocument();

  await userEvent.click(within(list).getByRole('button', { name: 'Remove the rule for grace@bank.example' }));
  await waitFor(() => expect(removeRule).toHaveBeenCalledWith('p-1', 'r-1'));
});

it('adds a rule for any product in one branch', async () => {
  vi.mocked(listRules).mockResolvedValue({ ok: true, data: [] });
  vi.mocked(addRule).mockResolvedValue({ ok: true, data: { ...rule, id: 'r-2', decisionKey: null } });
  renderWithProviders(<AssignmentRulesButton project={project} />);
  await userEvent.click(screen.getByRole('button', { name: 'Assignment' }));

  expect(await screen.findByText(/No rule yet/)).toBeInTheDocument();
  const add = screen.getByRole('button', { name: 'Add the rule' });
  expect(add).toBeDisabled();

  await userEvent.type(screen.getByLabelText('Branch'), ' Matam ');
  await userEvent.click(screen.getByLabelText('Goes to'));
  await userEvent.click(await screen.findByRole('option', { name: 'olu@bank.example' }));
  await userEvent.click(add);

  await waitFor(() =>
    expect(addRule).toHaveBeenCalledWith('p-1', { decisionKey: null, branch: 'Matam', assigneeId: 'u-olu' }),
  );
});

it('says when a rule already covers the product and branch', async () => {
  vi.mocked(addRule).mockResolvedValue({
    ok: false,
    error: { code: 'RULE_TAKEN' },
  });
  renderWithProviders(<AssignmentRulesButton project={project} />);
  await userEvent.click(screen.getByRole('button', { name: 'Assignment' }));
  await userEvent.click(await screen.findByLabelText('Goes to'));
  await userEvent.click(await screen.findByRole('option', { name: 'grace@bank.example' }));
  await userEvent.click(screen.getByRole('button', { name: 'Add the rule' }));

  expect(await screen.findByText(/A rule already covers this product and branch/)).toBeInTheDocument();
});
