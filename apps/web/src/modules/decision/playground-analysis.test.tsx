import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { NextIntlClientProvider } from 'next-intl';

import fr from '@/messages/fr.json';
import type { Project } from '@/modules/project';
import { getAnalysis, startDraftAnalysis, type AnalysisJob } from '@/modules/release';
import { renderWithProviders } from '@/test/render';

import { PlaygroundAnalysis } from './playground-analysis';

// The service file itself: the release module's index imports the decision module back, so a
// mock of the index would load before it can take effect.
vi.mock('@/modules/release/release.service', async (original) => ({
  ...(await original<typeof import('@/modules/release/release.service')>()),
  startDraftAnalysis: vi.fn(),
  getAnalysis: vi.fn(),
  cancelAnalysis: vi.fn(),
}));
const licence = { analysis: true };
vi.mock('@/modules/licence', () => ({ useModule: () => licence.analysis }));

const start = vi.mocked(startDraftAnalysis);
const read = vi.mocked(getAnalysis);

const owner: Project = {
  id: 'p-1',
  key: 'credit',
  name: 'Credit',
  description: '',
  createdAt: '2026-09-28T09:00:00Z',
  archivedAt: null,
  role: 'owner',
};

const draft = { nodes: [{ id: 'draft' }], edges: [] };
const proposal = { nodes: [{ id: 'proposal' }], edges: [] };

const finished: AnalysisJob = {
  id: 'job-1',
  status: 'succeeded',
  recordsRead: 3,
  result: {
    recordsRead: 3,
    recordsAvailable: 3,
    recordsCompared: 3,
    truncated: false,
    before: { '0': 1, '10': 2 },
    after: { '0': 1, '20': 2 },
    transitions: [
      { before: '10', after: '20', count: 2, records: ['r-1', 'r-2'] },
      { before: '0', after: '0', count: 1, records: [] },
    ],
    uncomparable: {},
  },
};

beforeEach(() => {
  licence.analysis = true;
  start.mockReset();
  read.mockReset();
});

it('runs the draft against what production decided and shows who it moves, as the approval does', async () => {
  start.mockResolvedValue({ ok: true, data: { id: 'job-1', status: 'queued', recordsRead: 0, result: null } });
  read.mockResolvedValue({ ok: true, data: finished });
  renderWithProviders(<PlaygroundAnalysis project={owner} decisionKey="limit" draft={draft} proposal={null} />);

  expect(screen.getByRole('heading', { name: 'Past decisions' })).toBeVisible();
  // The same limits as the approval's analysis: volume and mix, not risk.
  expect(screen.getByText(/it does not measure risk/)).toBeVisible();
  // With no proposal there is nothing to choose between.
  expect(screen.queryByLabelText('Version to run')).toBeNull();

  await userEvent.click(screen.getByRole('button', { name: 'Run analysis' }));
  expect(start).toHaveBeenCalledWith(
    'p-1',
    expect.objectContaining({ decisionKey: 'limit', content: draft, from: expect.stringMatching(/T00:00:00/) }),
  );
  expect(await screen.findByText('Complete', {}, { timeout: 3000 })).toBeVisible();
  expect(screen.getByText('3 decisions compared')).toBeVisible();
  expect(screen.getByRole('list', { name: 'Proposed outcome mix' })).toHaveTextContent('20');
  expect(screen.getByText('r-1')).toBeVisible();
});

it('runs the proposal beside the draft when it is chosen', async () => {
  start.mockResolvedValue({ ok: true, data: finished });
  renderWithProviders(<PlaygroundAnalysis project={owner} decisionKey="limit" draft={draft} proposal={proposal} />);
  await userEvent.selectOptions(screen.getByLabelText('Version to run'), 'proposal');
  await userEvent.click(screen.getByRole('button', { name: 'Run analysis' }));
  expect(start).toHaveBeenCalledWith('p-1', expect.objectContaining({ content: proposal }));
});

it('is shown to owners of a licensed installation only', () => {
  const editor = renderWithProviders(
    <PlaygroundAnalysis project={{ ...owner, role: 'editor' }} decisionKey="limit" draft={draft} proposal={null} />,
  );
  expect(editor.container).toBeEmptyDOMElement();
  editor.unmount();
  licence.analysis = false;
  const unlicensed = renderWithProviders(
    <PlaygroundAnalysis project={owner} decisionKey="limit" draft={draft} proposal={null} />,
  );
  expect(unlicensed.container).toBeEmptyDOMElement();
});

it('speaks French', () => {
  render(
    <NextIntlClientProvider locale="fr" messages={fr}>
      <PlaygroundAnalysis project={owner} decisionKey="limit" draft={draft} proposal={proposal} />
    </NextIntlClientProvider>,
  );
  expect(screen.getByRole('heading', { name: 'Décisions passées' })).toBeVisible();
  expect(screen.getByLabelText('Version à faire tourner')).toBeVisible();
  expect(screen.getByRole('button', { name: 'Lancer l’analyse' })).toBeVisible();
});
