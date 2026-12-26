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

vi.mock('@/modules/intake/intake.service', async (original) => ({
  ...(await original<typeof import('@/modules/intake/intake.service')>()),
  getFollowUp: vi.fn(() =>
    Promise.resolve({
      ok: true,
      data: {
        id: 'q-1',
        reference: 'FK-7Q2M',
        decisionKey: 'credit-pme',
        status: 'pre_qualified',
        receivedAt: '2026-12-10T09:00:01Z',
        callback: false,
        calls: 0,
        overdue: false,
      },
    }),
  ),
  listCalls: vi.fn(() => Promise.resolve({ ok: true, data: [] })),
}));

vi.mock('@/modules/identity', () => ({
  useCurrentUser: () => ({ id: 'u-vera', email: 'vera@bank.example', isAdmin: false, locale: 'en' }),
}));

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
  verification: {
    documents: [],
    gaps: [],
    missingDocuments: [],
    settings: { decisionKey: 'credit-pme', checklist: [], gapPercent: 10, secondPerson: false },
  },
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
  // The answers, and the declared value under its verified field.
  expect(screen.getAllByText(/1500000/).length).toBeGreaterThan(0);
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

it('shows the call-back number, the consent given for it and when it is erased', async () => {
  getMock.mockResolvedValue({
    ok: true,
    data: {
      ...request,
      callback: {
        phone: '+224 620 12 34 56',
        consent: { at: '2026-12-10T09:05:00Z', text: { en: 'Call me back on this number', fr: 'x' } },
      },
      callbackAt: '2026-12-10T09:05:01Z',
      callbackEraseAt: '2027-01-09T09:05:01Z',
      callbackErasedAt: null,
    },
  });
  renderWithProviders(<RequestPage />);
  await screen.findByRole('heading', { name: 'FK-7Q2M' });
  expect(screen.getByRole('link', { name: '+224 620 12 34 56' })).toHaveAttribute('href', 'tel:+224620123456');
  expect(screen.getByText('“Call me back on this number”')).toBeInTheDocument();
  expect(screen.getByText(/Erased, unless a file is opened, on/)).toBeInTheDocument();
});

it('says when the call-back number was erased, or that none was left', async () => {
  getMock.mockResolvedValue({
    ok: true,
    data: { ...request, callback: null, callbackAt: '2026-12-10T09:05:01Z', callbackErasedAt: '2027-01-09T10:00:00Z' },
  });
  const { unmount } = renderWithProviders(<RequestPage />);
  await screen.findByRole('heading', { name: 'FK-7Q2M' });
  expect(screen.getByText(/Number erased on/)).toBeInTheDocument();
  unmount();

  getMock.mockResolvedValue({ ok: true, data: request });
  renderWithProviders(<RequestPage />);
  await screen.findByRole('heading', { name: 'FK-7Q2M' });
  expect(screen.getByText('No number left')).toBeInTheDocument();
});

it('says when the request does not exist', async () => {
  getMock.mockResolvedValue({ ok: false, error: { code: 'REQUEST_NOT_FOUND' } });
  renderWithProviders(<RequestPage />);
  expect(await screen.findByText('Request not found')).toBeInTheDocument();
  expect(screen.getByRole('link', { name: 'Back to the requests' })).toHaveAttribute(
    'href',
    '/projects/intake?p=retail',
  );
});
