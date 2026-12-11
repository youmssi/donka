import { screen } from '@testing-library/react';

import { getProjectByKey } from '@/modules/project/project.service';
import { search } from '@/test/navigation-mock';
import { renderWithProviders } from '@/test/render';

import { getRequest } from './decision-log.service';
import { RequestPage } from './request-page';
import type { IntakeRequest } from './schema';

vi.mock('./decision-log.service', async (original) => ({
  ...(await original<typeof import('./decision-log.service')>()),
  getRequest: vi.fn(),
}));
const getMock = vi.mocked(getRequest);

vi.mock('@/modules/project/project.service', () => ({
  getProject: vi.fn(),
  getProjectByKey: vi.fn(),
  listMembers: vi.fn(),
  listProjects: vi.fn(),
}));

const request: IntakeRequest = {
  id: 'q-1',
  releaseId: 'rel-1',
  environment: 'production',
  decisionKey: 'credit-pme',
  decisionId: 'r-7',
  reference: 'FK-7Q2M',
  mode: 'assisted',
  receivedAt: '2026-12-10T09:00:01Z',
  answers: { amount: 1500000, sector: 'retail' },
  result: { decision: 'pre-qualified' },
  consent: { at: '2026-12-10T09:00:00Z', text: { en: 'We use your answers to study your request.', fr: 'x' } },
  agent: { name: 'Awa Branch', email: 'awa@bank.example' },
};

beforeEach(() => {
  vi.clearAllMocks();
  search.params = new URLSearchParams({ p: 'retail', r: 'q-1' });
  vi.mocked(getProjectByKey).mockResolvedValue({
    ok: true,
    data: {
      id: 'p-1',
      key: 'retail',
      name: 'Retail',
      description: '',
      createdAt: '2026-09-28T09:00:00Z',
      archivedAt: null,
      role: 'viewer',
    },
  });
  getMock.mockResolvedValue({ ok: true, data: request });
});

it('shows the answers, who filled them, the consent and the decision, and that opening is audited', async () => {
  renderWithProviders(<RequestPage />);
  expect(await screen.findByRole('heading', { name: 'FK-7Q2M' })).toBeInTheDocument();
  expect(screen.getByText('Assisted')).toBeInTheDocument();
  expect(screen.getByText('Awa Branch · awa@bank.example')).toBeInTheDocument();
  expect(screen.getByText('“We use your answers to study your request.”')).toBeInTheDocument();
  expect(screen.getByText(/1500000/)).toBeInTheDocument();
  expect(screen.getByText(/pre-qualified/)).toBeInTheDocument();
  expect(screen.getByText(/recorded in the project's audit log/)).toBeInTheDocument();
  expect(screen.getByRole('link', { name: 'Open the decision' })).toHaveAttribute(
    'href',
    '/projects/decision-record?p=retail&r=r-7',
  );
  expect(getMock).toHaveBeenCalledTimes(1);
  expect(getMock).toHaveBeenCalledWith('p-1', 'q-1');
});

it('says an applicant filled it alone, and when no consent was asked', async () => {
  getMock.mockResolvedValue({
    ok: true,
    data: { ...request, mode: 'self_service', agent: null, consent: null, decisionId: null },
  });
  renderWithProviders(<RequestPage />);
  await screen.findByRole('heading', { name: 'FK-7Q2M' });
  expect(screen.getAllByText('Self-service')).toHaveLength(2);
  expect(screen.getByText('None asked')).toBeInTheDocument();
  expect(screen.queryByRole('link', { name: 'Open the decision' })).not.toBeInTheDocument();
});

it('says when the request does not exist', async () => {
  getMock.mockResolvedValue({ ok: false, error: { code: 'REQUEST_NOT_FOUND' } });
  renderWithProviders(<RequestPage />);
  expect(await screen.findByText('Request not found')).toBeInTheDocument();
  expect(screen.getByRole('link', { name: 'Back to the decision log' })).toHaveAttribute(
    'href',
    '/projects/decision-log?p=retail',
  );
});
