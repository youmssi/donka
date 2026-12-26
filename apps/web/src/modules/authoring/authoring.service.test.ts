import { stubBrowserFetch } from '@/test/browser-fetch';

import { acceptProposal, askForProposal, discardProposal, getProposal, listProposals } from './authoring.service';

const fetchMock = vi.fn<typeof fetch>();
let requests: Request[];
beforeEach(() => {
  fetchMock.mockReset();
  requests = stubBrowserFetch(fetchMock);
});
afterEach(() => vi.unstubAllGlobals());

function reply(body: unknown, status = 200) {
  fetchMock.mockResolvedValueOnce(
    new Response(JSON.stringify(body), { status, headers: { 'content-type': 'application/json' } }),
  );
}

function sent() {
  const request = requests.at(-1);
  if (!request) throw new Error('Expected a request');
  return request;
}

it('lists one decision key’s proposals', async () => {
  reply([]);
  expect(await listProposals('p 1', 'credit/salary-loan')).toEqual({ ok: true, data: [] });
  const url = new URL(sent().url);
  expect(url.pathname).toBe('/api/v1/projects/p%201/proposals');
  expect(url.searchParams.get('decisionKey')).toBe('credit/salary-loan');
});

it('asks with the request, the key and the documents', async () => {
  reply({ id: 'pr-1', status: 'drafting' }, 202);
  const asked = await askForProposal('p', { request: 'Eligibility', decisionKey: 'credit/x', documents: ['d-1'] });
  expect(asked).toMatchObject({ ok: true, data: { status: 'drafting' } });
  expect(sent().method).toBe('POST');
  expect(await sent().json()).toEqual({ request: 'Eligibility', decisionKey: 'credit/x', documents: ['d-1'] });
});

it('reads, accepts and discards one proposal', async () => {
  reply({ id: 'pr-1', status: 'ready' });
  expect(await getProposal('p', 'pr-1')).toMatchObject({ ok: true });
  expect(new URL(sent().url).pathname).toBe('/api/v1/projects/p/proposals/pr-1');

  reply({ id: 'pr-1', status: 'accepted' });
  await acceptProposal('p', 'pr-1', { graph: true, scenarios: [1], revision: 4 });
  expect(new URL(sent().url).pathname).toBe('/api/v1/projects/p/proposals/pr-1/accept');
  expect(await sent().json()).toEqual({ graph: true, scenarios: [1], revision: 4 });

  reply({ code: 'PROPOSAL_NOT_READY', details: { status: 'accepted' } }, 409);
  expect(await discardProposal('p', 'pr-1')).toMatchObject({ ok: false, error: { code: 'PROPOSAL_NOT_READY' } });
  expect(new URL(sent().url).pathname).toBe('/api/v1/projects/p/proposals/pr-1/discard');
});
