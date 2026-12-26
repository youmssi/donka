import { screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';

import { getProjectByKey, listMembers } from '@/modules/project/project.service';
import { search } from '@/test/navigation-mock';
import { renderWithProviders } from '@/test/render';

import { FollowUp } from './follow-up';
import { assignRequest, getFollowUp, listCalls, listQueue, logCall, moveRequest } from './intake.service';
import { IntakePage } from './intake-page';
import type { QueueItem } from './schema';

vi.mock('./intake.service', async (original) => ({
  ...(await original<typeof import('./intake.service')>()),
  listQueue: vi.fn(),
  getFollowUp: vi.fn(),
  listCalls: vi.fn(),
  assignRequest: vi.fn(),
  moveRequest: vi.fn(),
  logCall: vi.fn(),
}));
vi.mock('@/modules/project/project.service', () => ({
  getProject: vi.fn(),
  getProjectByKey: vi.fn(),
  listMembers: vi.fn(),
  listProjects: vi.fn(),
}));
vi.mock('@/modules/identity', () => ({
  useCurrentUser: () => ({ id: 'u-eddie', email: 'eddie@bank.example', isAdmin: false, locale: 'en' }),
}));

const project = {
  id: 'p-1',
  key: 'retail',
  name: 'Retail',
  description: '',
  createdAt: '2026-09-28T09:00:00Z',
  archivedAt: null,
  role: 'editor' as const,
};

const item: QueueItem = {
  id: 'q-1',
  reference: 'FK-A',
  decisionKey: 'credit-application',
  branch: 'Kaloum',
  outcome: 'favourable',
  status: 'pre_qualified',
  assigneeId: 'u-eddie',
  receivedAt: '2026-12-10T09:00:00Z',
  contactedAt: null,
  callback: true,
  nextAppointment: null,
  calls: 0,
  overdue: true,
};

beforeEach(() => {
  vi.clearAllMocks();
  search.params = new URLSearchParams({ p: 'retail' });
  vi.mocked(getProjectByKey).mockResolvedValue({ ok: true, data: project });
  vi.mocked(listMembers).mockResolvedValue({
    ok: true,
    data: [{ userId: 'u-eddie', email: 'eddie@bank.example', role: 'editor', addedAt: '2026-12-01T09:00:00Z' }],
  });
  vi.mocked(listQueue).mockResolvedValue({ ok: true, data: { items: [item], total: 1, targetHours: 24 } });
  vi.mocked(getFollowUp).mockResolvedValue({ ok: true, data: item });
  vi.mocked(listCalls).mockResolvedValue({ ok: true, data: [] });
});

it('lists the requests with their result, status, owner and a flag when they wait too long', async () => {
  renderWithProviders(<IntakePage />);
  expect(await screen.findByRole('link', { name: /FK-A/ })).toHaveAttribute('href', '/projects/request?p=retail&r=q-1');
  expect(screen.getByText('Likely eligible')).toBeInTheDocument();
  expect(screen.getByText('Pre-qualified')).toBeInTheDocument();
  expect(screen.getAllByText('Waiting too long').length).toBeGreaterThan(0);
  expect(await screen.findByText('eddie@bank.example')).toBeInTheDocument();
  expect(screen.getByText(/not called within 24 hours/)).toBeInTheDocument();
  expect(listQueue).toHaveBeenCalledWith('p-1', expect.objectContaining({}), 'u-eddie', 0);
});

it('reads its filters from the address, including only my requests', async () => {
  search.params = new URLSearchParams({ p: 'retail', status: 'contacted', branch: 'Kaloum', mine: 'true' });
  renderWithProviders(<IntakePage />);
  await screen.findByRole('link', { name: /FK-A/ });
  expect(listQueue).toHaveBeenCalledWith(
    'p-1',
    expect.objectContaining({ status: 'contacted', branch: 'Kaloum', mine: true }),
    'u-eddie',
    0,
  );
});

it('logs a call with its next appointment and shows the calls', async () => {
  const user = userEvent.setup();
  vi.mocked(logCall).mockResolvedValue({
    ok: true,
    data: {
      id: 'c-1',
      calledAt: '2026-12-10T10:00:00Z',
      calledBy: 'u-eddie',
      outcome: 'no_answer',
      nextAppointment: null,
    },
  });
  renderWithProviders(<FollowUp project={project} id="q-1" />);
  expect(await screen.findByText('No call yet.')).toBeInTheDocument();
  await user.type(screen.getByLabelText('Next appointment'), '2026-12-11T10:00');
  await user.click(screen.getByRole('button', { name: 'Log the call' }));
  await waitFor(() => expect(logCall).toHaveBeenCalledTimes(1));
  const sent = vi.mocked(logCall).mock.calls.at(0);
  expect(sent?.[2]).toBe('reached');
  expect(sent?.[3]).toMatch(/^2026-12-11T/);
  expect(assignRequest).not.toHaveBeenCalled();
  expect(moveRequest).not.toHaveBeenCalled();
});

it('lets a viewer read the follow-up without changing it', async () => {
  vi.mocked(listCalls).mockResolvedValue({
    ok: true,
    data: [
      {
        id: 'c-1',
        calledAt: '2026-12-10T10:00:00Z',
        calledBy: 'u-eddie',
        outcome: 'call_back_later',
        nextAppointment: '2026-12-11T10:00:00Z',
      },
    ],
  });
  renderWithProviders(<FollowUp project={{ ...project, role: 'viewer' }} id="q-1" />);
  expect(await screen.findByText(/Call back later/)).toBeInTheDocument();
  expect(screen.queryByRole('button', { name: 'Log the call' })).not.toBeInTheDocument();
});
