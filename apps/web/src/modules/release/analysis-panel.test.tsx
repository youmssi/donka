import { render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { NextIntlClientProvider } from 'next-intl';

import fr from '@/messages/fr.json';
import { renderWithProviders } from '@/test/render';

import { AnalysisPanel } from './analysis-panel';
import { cancelAnalysis, getAnalysis, latestAnalysis, startAnalysis } from './release.service';
import type { AnalysisJob, ApprovalReview } from './schema';

vi.mock('./release.service', () => ({
  cancelAnalysis: vi.fn(),
  getAnalysis: vi.fn(),
  latestAnalysis: vi.fn(),
  startAnalysis: vi.fn(),
}));
vi.mock('@/modules/licence', () => ({ useModule: () => true }));

const project = {
  id: 'p-1',
  key: 'credit-pme',
  name: 'Crédit PME',
  description: '',
  createdAt: '2026-09-28T09:00:00Z',
  archivedAt: null,
  role: 'owner' as const,
};
const review = {
  id: 'a-1',
  status: 'pending',
  changes: [{ key: 'limit', change: 'changed', fromVersion: 1, toVersion: 2 }],
} as unknown as ApprovalReview;

const running: AnalysisJob = { id: 'j-1', status: 'running', recordsRead: 1, result: null };
const finished: AnalysisJob = {
  id: 'j-1',
  status: 'succeeded',
  recordsRead: 3,
  result: {
    recordsRead: 3,
    recordsAvailable: 5,
    recordsCompared: 1,
    truncated: true,
    before: { '10': 1 },
    after: { '20': 1 },
    transitions: [{ before: '10', after: '20', count: 1, records: ['rec-1'] }],
    uncomparable: { contractRejected: 1, connectorNotPreviouslyCalled: 1 },
  },
} as AnalysisJob;

beforeEach(() => {
  vi.clearAllMocks();
  vi.mocked(latestAnalysis).mockResolvedValue({ ok: true, data: null } as never);
});

it('runs an analysis, shows its progress and cancels it', async () => {
  vi.mocked(startAnalysis).mockResolvedValue({ ok: true, data: running } as never);
  vi.mocked(getAnalysis).mockResolvedValue({ ok: true, data: running } as never);
  vi.mocked(cancelAnalysis).mockResolvedValue({
    ok: true,
    data: { ...running, status: 'cancelled' },
  } as never);
  renderWithProviders(<AnalysisPanel project={project} review={review} />);

  await userEvent.click(await screen.findByRole('button', { name: 'Run analysis' }));
  expect(startAnalysis).toHaveBeenCalledWith('p-1', 'a-1', expect.objectContaining({ decisionKey: 'limit' }));
  const result = screen.getByRole('region', { name: 'Analysis result' });
  expect(within(result).getByText('Running')).toBeInTheDocument();
  expect(within(result).getByText('1 production records read')).toBeInTheDocument();
  // While it runs, another cannot be started from the panel.
  expect(screen.getByRole('button', { name: 'Run analysis' })).toBeDisabled();

  await userEvent.click(screen.getByRole('button', { name: 'Cancel analysis' }));
  expect(cancelAnalysis).toHaveBeenCalledWith('p-1', 'j-1');
  expect(await within(result).findByText('Cancelled')).toBeInTheDocument();
  expect(screen.queryByRole('button', { name: 'Cancel analysis' })).not.toBeInTheDocument();
});

it('counts the records it could not compare by reason, and says when the limit cut the run', async () => {
  vi.mocked(latestAnalysis).mockResolvedValue({ ok: true, data: finished } as never);
  renderWithProviders(<AnalysisPanel project={project} review={review} />);

  const result = await screen.findByRole('region', { name: 'Analysis result' });
  expect(within(result).getByText('The configured record limit was reached; results are partial.')).toBeInTheDocument();
  expect(within(result).getByText('Could not compare')).toBeInTheDocument();
  expect(within(result).getByText('The proposed release rejected the recorded input contract.')).toBeInTheDocument();
  expect(
    within(result).getByText('The proposed release needs a connector that was not called in the recorded decision.'),
  ).toBeInTheDocument();
  // The table scrolls inside its own focusable area, so a phone's page never scrolls sideways.
  const area = within(result).getByLabelText('Outcome transitions');
  expect(area).toHaveClass('overflow-auto', 'max-w-full');
  expect(area).toHaveAttribute('tabindex', '0');
  expect(within(area).getByRole('table')).toBeInTheDocument();
  expect(within(area).getByText('rec-1')).toBeInTheDocument();
});

it('speaks French', async () => {
  vi.mocked(latestAnalysis).mockResolvedValue({ ok: true, data: finished } as never);
  render(
    <NextIntlClientProvider locale="fr" messages={fr}>
      <AnalysisPanel project={project} review={review} />
    </NextIntlClientProvider>,
  );
  const result = await screen.findByRole('region', { name: 'Résultat de l’analyse' });
  expect(within(result).getByText('Terminée')).toBeInTheDocument();
  expect(within(result).getByText('Comparaisons impossibles')).toBeInTheDocument();
  expect(screen.getByRole('button', { name: 'Lancer l’analyse' })).toBeInTheDocument();
});

it('shows nothing to someone who is not an owner', () => {
  const { container } = renderWithProviders(<AnalysisPanel project={{ ...project, role: 'editor' }} review={review} />);
  expect(container).toBeEmptyDOMElement();
  expect(latestAnalysis).not.toHaveBeenCalled();
});
