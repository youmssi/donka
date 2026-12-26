import { fireEvent, screen, waitFor } from '@testing-library/react';

import { renderWithProviders } from '@/test/render';

import { lookUpCustomer, overrideRequest, recordDocuments, verifyRequest } from './intake.service';
import { fieldsOf, objectOf, valueAt, type Verification as VerificationData } from './schema';
import { Verification } from './verification';

vi.mock('./intake.service', async (original) => ({
  ...(await original<typeof import('./intake.service')>()),
  lookUpCustomer: vi.fn(),
  recordDocuments: vi.fn(),
  verifyRequest: vi.fn(),
  overrideRequest: vi.fn(),
  confirmOverride: vi.fn(),
}));

vi.mock('@/modules/identity', () => ({
  useCurrentUser: () => ({ id: 'u-grace', email: 'grace@bank.example', isAdmin: false, locale: 'en' }),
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

const project = {
  id: 'p-1',
  key: 'retail',
  name: 'Retail',
  description: '',
  createdAt: '2026-09-28T09:00:00Z',
  archivedAt: null,
  role: 'editor' as const,
};

const answers = { applicant: { monthlyIncome: 450000, name: 'Ada' }, loan: { amount: 2500000 } };

function verification(change: Partial<VerificationData> = {}): VerificationData {
  return {
    documents: [],
    gaps: [],
    missingDocuments: [],
    settings: {
      decisionKey: 'credit-application',
      checklist: [
        { key: 'id', label: 'Identity card', required: true, expires: true },
        { key: 'payslip', label: 'Last three payslips', required: true, expires: false },
      ],
      gapPercent: 10,
      secondPerson: true,
      lookupDecision: 'customer-lookup',
      screeningDecision: 'screening',
    },
    ...change,
  };
}

beforeEach(() => vi.clearAllMocks());

it('reads and writes dotted fields', () => {
  expect(fieldsOf(answers)).toEqual([
    { path: 'applicant.monthlyIncome', value: 450000 },
    { path: 'applicant.name', value: 'Ada' },
    { path: 'loan.amount', value: 2500000 },
  ]);
  expect(valueAt(answers, 'applicant.name')).toBe('Ada');
  expect(valueAt(answers, 'applicant.age')).toBeUndefined();
  expect(objectOf(fieldsOf(answers))).toEqual(answers);
});

it('prefills from the core banking system, records documents and evaluates the verified values', async () => {
  vi.mocked(lookUpCustomer).mockResolvedValue({
    ok: true,
    data: { found: true, fields: { applicant: { monthlyIncome: 380000 } } },
  });
  vi.mocked(recordDocuments).mockResolvedValue({ ok: true, data: verification() });
  vi.mocked(verifyRequest).mockResolvedValue({ ok: true, data: verification({ state: 'review' }) });
  renderWithProviders(<Verification project={project} id="q-1" answers={answers} verification={verification()} />);

  fireEvent.change(screen.getByLabelText('Customer number'), { target: { value: 'C-1' } });
  fireEvent.click(screen.getByRole('button', { name: 'Find in core banking' }));
  await waitFor(() => expect(screen.getByLabelText('applicant.monthlyIncome')).toHaveValue('380000'));
  expect(lookUpCustomer).toHaveBeenCalledWith('p-1', 'q-1', 'C-1');

  fireEvent.click(screen.getByRole('checkbox', { name: /Identity card/ }));
  fireEvent.change(screen.getByLabelText('Expiry date of Identity card'), { target: { value: '2030-01-01' } });
  fireEvent.click(screen.getByRole('button', { name: 'Save documents' }));
  await waitFor(() =>
    expect(recordDocuments).toHaveBeenCalledWith('p-1', 'q-1', [
      { key: 'id', received: true, expiresOn: '2030-01-01' },
      { key: 'payslip', received: false, expiresOn: null },
    ]),
  );

  fireEvent.click(screen.getByRole('button', { name: 'Evaluate the verified values' }));
  await waitFor(() =>
    expect(verifyRequest).toHaveBeenCalledWith('p-1', 'q-1', {
      applicant: { monthlyIncome: 380000, name: 'Ada' },
      loan: { amount: 2500000 },
    }),
  );
});

it('shows the gaps, the missing documents and the result, and takes an override with its reason', async () => {
  vi.mocked(overrideRequest).mockResolvedValue({
    ok: true,
    data: verification({ state: 'pending_confirmation', overrideOutcome: 'favourable', overrideBy: 'u-grace' }),
  });
  renderWithProviders(
    <Verification
      project={project}
      id="q-1"
      answers={answers}
      verification={verification({
        state: 'review',
        verified: { applicant: { monthlyIncome: 380000, name: 'Ada' }, loan: { amount: 2500000 } },
        gaps: [
          {
            path: 'applicant.monthlyIncome',
            declared: 450000,
            verified: 380000,
            percent: 15.6,
            exceeds: true,
          },
        ],
        missingDocuments: ['payslip'],
        screening: { hit: false },
        result: { decision: 'review' },
        releaseId: 'release-7',
        verifiedBy: 'u-grace',
        verifiedAt: '2026-12-24T10:00:00Z',
      })}
    />,
  );
  expect(screen.getByText('To review', { selector: '[data-slot=badge]' })).toBeInTheDocument();
  expect(screen.getByText(/gap 15.6 %/)).toBeInTheDocument();
  expect(screen.getByText('Last three payslips', { selector: 'dd' })).toBeInTheDocument();
  expect(screen.getByText('No match')).toBeInTheDocument();
  expect(screen.getByText(/"decision": "review"/)).toBeInTheDocument();
  expect(screen.getByText(/Another member confirms it before it applies/)).toBeInTheDocument();

  const submit = screen.getByRole('button', { name: 'Override' });
  expect(submit).toBeDisabled();
  fireEvent.change(screen.getByLabelText('Reason'), { target: { value: 'Salary confirmed by the employer' } });
  fireEvent.click(submit);
  await waitFor(() =>
    expect(overrideRequest).toHaveBeenCalledWith('p-1', 'q-1', 'review', 'Salary confirmed by the employer'),
  );
});

it('waits for another member to confirm an override, and tells compliance cases apart', () => {
  const pending = verification({
    state: 'pending_confirmation',
    overrideOutcome: 'favourable',
    overrideReason: 'Salary confirmed',
    overrideBy: 'u-grace',
  });
  const { unmount } = renderWithProviders(
    <Verification project={project} id="q-1" answers={answers} verification={pending} />,
  );
  expect(screen.getByText('Overridden to: Favourable')).toBeInTheDocument();
  expect(screen.getByText('Another member confirms this override.')).toBeInTheDocument();
  expect(screen.queryByRole('button', { name: 'Confirm the override' })).not.toBeInTheDocument();
  unmount();

  renderWithProviders(
    <Verification project={project} id="q-1" answers={answers} verification={{ ...pending, overrideBy: 'u-olu' }} />,
  );
  expect(screen.getByRole('button', { name: 'Confirm the override' })).toBeInTheDocument();
});

it('keeps a screening match with compliance: an editor cannot override it', () => {
  renderWithProviders(
    <Verification
      project={project}
      id="q-1"
      answers={answers}
      verification={verification({ state: 'compliance', screening: { hit: true } })}
    />,
  );
  expect(screen.getByText(/the applicant is not told/)).toBeInTheDocument();
  expect(screen.queryByRole('button', { name: 'Override' })).not.toBeInTheDocument();
});
