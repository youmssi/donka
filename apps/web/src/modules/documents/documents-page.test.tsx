import { screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';

import { getProjectByKey } from '@/modules/project/project.service';
import type { Project } from '@/modules/project';
import { search } from '@/test/navigation-mock';
import { renderWithProviders } from '@/test/render';

import { DocumentsPage } from './documents-page';
import { deleteDocument, listDocuments, listVersions, readDocument, uploadDocument } from './documents.service';
import type { DocumentContent, LibraryDocument } from './schema';

vi.mock('@/modules/project/project.service', () => ({
  getProject: vi.fn(),
  getProjectByKey: vi.fn(),
}));
vi.mock('./documents.service', () => ({
  listDocuments: vi.fn(),
  uploadDocument: vi.fn(),
  readDocument: vi.fn(),
  listVersions: vi.fn(),
  deleteDocument: vi.fn(),
}));
vi.mock('sonner', () => ({ toast: { success: vi.fn(), error: vi.fn() } }));

const licensed = { authoring: true };
vi.mock('@/modules/licence', () => ({ useModule: () => licensed.authoring }));

const byKey = vi.mocked(getProjectByKey);
const list = vi.mocked(listDocuments);
const upload = vi.mocked(uploadDocument);
const read = vi.mocked(readDocument);
const versions = vi.mocked(listVersions);
const remove = vi.mocked(deleteDocument);

const project = (role: Project['role']): Project => ({
  id: 'p-1',
  key: 'retail',
  name: 'Retail scoring',
  description: '',
  createdAt: '2026-09-28T09:00:00Z',
  archivedAt: null,
  role,
});

const policy: LibraryDocument = {
  id: 'd-1',
  name: 'credit-policy.pdf',
  createdAt: '2026-12-01T09:00:00Z',
  versions: 2,
  latest: 2,
  format: 'pdf',
  sizeBytes: 40960,
  sections: 2,
  updatedAt: '2026-12-02T09:00:00Z',
  updatedBy: 'u-1',
  readBy: 'studio',
  flaggedPages: 0,
};

const version = (number: number) => ({
  id: `v-${number}`,
  number,
  format: 'pdf' as const,
  sizeBytes: 40960,
  sha256: 'ab',
  sections: 2,
  uploadedBy: 'u-1',
  uploadedAt: `2026-12-0${number}T09:00:00Z`,
  readBy: 'studio' as const,
  pages: [],
});

const content = (number: number, income: string): DocumentContent => ({
  documentId: 'd-1',
  name: 'credit-policy.pdf',
  version: version(number),
  sections: [
    { index: 1, heading: 'Article 1 - Income', page: 1, text: `The applicant earns at least ${income} GNF.` },
    { index: 2, heading: null, page: 2, text: 'Exceptions need an owner.' },
  ],
});

beforeEach(() => {
  vi.clearAllMocks();
  licensed.authoring = true;
  search.params = new URLSearchParams({ p: 'retail' });
  list.mockResolvedValue({ ok: true, data: [policy] });
  versions.mockResolvedValue({ ok: true, data: { name: policy.name, versions: [version(2), version(1)] } });
  read.mockImplementation((_p, _d, v) =>
    Promise.resolve({ ok: true, data: v === 1 ? content(1, '150 000') : content(2, '200 000') }),
  );
});

test('members open a document, read its sections and an earlier version', async () => {
  byKey.mockResolvedValue({ ok: true, data: project('viewer') });
  const user = userEvent.setup();
  renderWithProviders(<DocumentsPage />);

  const row = await screen.findByRole('button', { name: /credit-policy\.pdf/ });
  expect(screen.getByText('Viewers read the documents; editors and owners upload them.')).toBeInTheDocument();
  expect(screen.queryByRole('button', { name: 'Upload a document' })).not.toBeInTheDocument();
  await user.click(row);

  const sections = await screen.findByRole('list', { name: 'Sections' });
  expect(within(sections).getByText('§1 Article 1 - Income')).toBeInTheDocument();
  expect(within(sections).getByText('§2 (no heading)')).toBeInTheDocument();
  expect(within(sections).getByText(/200 000 GNF/)).toBeInTheDocument();

  await user.click(screen.getByRole('button', { name: /^v1/ }));
  expect(await screen.findByText(/150 000 GNF/)).toBeInTheDocument();
  expect(read).toHaveBeenLastCalledWith('p-1', 'd-1', 1);
  // Viewers cannot delete.
  expect(screen.queryByRole('button', { name: 'Delete the document' })).not.toBeInTheDocument();
});

test('editors upload a file and see why one could not be read', async () => {
  byKey.mockResolvedValue({ ok: true, data: project('editor') });
  upload.mockResolvedValueOnce({
    ok: false,
    error: { code: 'DOCUMENT_UNREADABLE', details: { reason: 'no_text' } },
  });
  upload.mockResolvedValueOnce({ ok: true, data: content(3, '250 000') });
  const user = userEvent.setup();
  renderWithProviders(<DocumentsPage />);

  const input = await screen.findByLabelText('Documents to upload');
  const scan = new File(['%PDF-1.7'], 'scan.pdf', { type: 'application/pdf' });
  await user.upload(input, scan);
  expect(upload).toHaveBeenCalledWith('p-1', scan);
  expect(await screen.findByText(/it looks like a scan or a picture/)).toBeInTheDocument();
  expect(screen.getByText(/1 file was not read: scan\.pdf/)).toBeInTheDocument();

  await user.upload(input, new File(['%PDF-1.7'], 'credit-policy.pdf', { type: 'application/pdf' }));
  expect(list).toHaveBeenCalledTimes(2);
  expect(screen.queryByText(/it looks like a scan/)).not.toBeInTheDocument();
  expect(screen.queryByText(/was not read/)).not.toBeInTheDocument();
});

test('a file the server refuses stops neither the files before it nor those after it', async () => {
  byKey.mockResolvedValue({ ok: true, data: project('editor') });
  upload.mockResolvedValueOnce({ ok: true, data: content(3, '250 000') });
  upload.mockResolvedValueOnce({
    ok: false,
    error: { code: 'DOCUMENT_UNREADABLE', details: { reason: 'no_text' } },
  });
  upload.mockResolvedValueOnce({ ok: true, data: content(4, '300 000') });
  const user = userEvent.setup();
  renderWithProviders(<DocumentsPage />);

  const input = await screen.findByLabelText('Documents to upload');
  await user.upload(input, [
    new File(['%PDF-1.7'], 'policy.pdf', { type: 'application/pdf' }),
    new File(['%PDF-1.7'], 'scan.pdf', { type: 'application/pdf' }),
    new File(['# Procedure'], 'procedure.md', { type: 'text/markdown' }),
  ]);

  // Every file is sent, including the two around the one the server refused.
  expect(upload).toHaveBeenCalledTimes(3);
  // The two that were read are added, and the one that was not is named.
  expect(await screen.findByText(/1 file was not read: scan\.pdf/)).toBeInTheDocument();
  expect(list).toHaveBeenCalledTimes(2);
});

test('owners delete a document after confirming', async () => {
  byKey.mockResolvedValue({ ok: true, data: project('owner') });
  remove.mockResolvedValue({ ok: true, data: null });
  const user = userEvent.setup();
  renderWithProviders(<DocumentsPage />);

  await user.click(await screen.findByRole('button', { name: /credit-policy\.pdf/ }));
  await user.click(await screen.findByRole('button', { name: 'Delete the document' }));
  const dialog = await screen.findByRole('alertdialog');
  list.mockResolvedValue({ ok: true, data: [] });
  await user.click(within(dialog).getByRole('button', { name: 'Delete the document' }));
  expect(remove).toHaveBeenCalledWith('p-1', 'd-1');
  expect(await screen.findByText('No documents yet')).toBeInTheDocument();
});

test('the page says how to turn authoring on when it is off', async () => {
  licensed.authoring = false;
  byKey.mockResolvedValue({ ok: true, data: project('owner') });
  renderWithProviders(<DocumentsPage />);
  expect(await screen.findByText(/it needs a language model/)).toBeInTheDocument();
  expect(list).not.toHaveBeenCalled();
});

test('a scan read by Docling says so and names the pages to check', async () => {
  byKey.mockResolvedValue({ ok: true, data: project('viewer') });
  const scanned: LibraryDocument = { ...policy, readBy: 'docling', flaggedPages: 2 };
  list.mockResolvedValue({ ok: true, data: [scanned] });
  read.mockResolvedValue({
    ok: true,
    data: {
      ...content(2, '200 000'),
      version: {
        ...version(2),
        readBy: 'docling',
        pages: [
          { page: 1, letters: 840, flagged: false },
          { page: 2, letters: 3, flagged: true },
          { page: 3, letters: 0, flagged: true },
        ],
      },
    },
  });
  const user = userEvent.setup();
  renderWithProviders(<DocumentsPage />);

  const row = await screen.findByRole('button', { name: /credit-policy\.pdf/ });
  expect(within(row).getByText('Read by Docling')).toBeInTheDocument();
  expect(within(row).getByText('2 pages to check')).toBeInTheDocument();
  await user.click(row);
  expect(await screen.findByText(/2 pages gave almost no text \(2 and 3\)/)).toBeInTheDocument();
});
