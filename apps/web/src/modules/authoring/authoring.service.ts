import { attempt, failure, http, success, type ActionResult } from '@/components/shared/api';

import type {
  ConversationExchange,
  ConversationMessage,
  Proposal,
  ProposalSummary,
  Reading,
  ReadingField,
} from './schema';

const proposals = (projectId: string) => `projects/${encodeURIComponent(projectId)}/proposals`;
const one = (projectId: string, id: string) => `${proposals(projectId)}/${encodeURIComponent(id)}`;

export function listProposals(projectId: string, decisionKey?: string): Promise<ActionResult<ProposalSummary[]>> {
  return attempt(async () => {
    const query = decisionKey ? `?decisionKey=${encodeURIComponent(decisionKey)}` : '';
    const response = await http.get(`${proposals(projectId)}${query}`);
    return response.ok ? success(await response.json<ProposalSummary[]>()) : failure(response);
  });
}

/** Starts drafting; the answer is the proposal, drafting. */
export function askForProposal(
  projectId: string,
  body: { request: string; decisionKey: string; documents: string[]; readingId?: string },
): Promise<ActionResult<Proposal>> {
  return attempt(async () => {
    const response = await http.post(proposals(projectId), { json: body });
    return response.ok ? success(await response.json<Proposal>()) : failure(response);
  });
}

export function getProposal(projectId: string, id: string): Promise<ActionResult<Proposal>> {
  return attempt(async () => {
    const response = await http.get(one(projectId, id));
    return response.ok ? success(await response.json<Proposal>()) : failure(response);
  });
}

export function acceptProposal(
  projectId: string,
  id: string,
  body: { graph: boolean; scenarios: number[]; revision?: number },
): Promise<ActionResult<Proposal>> {
  return attempt(async () => {
    const response = await http.post(`${one(projectId, id)}/accept`, { json: body });
    return response.ok ? success(await response.json<Proposal>()) : failure(response);
  });
}

export function discardProposal(projectId: string, id: string): Promise<ActionResult<Proposal>> {
  return attempt(async () => {
    const response = await http.post(`${one(projectId, id)}/discard`);
    return response.ok ? success(await response.json<Proposal>()) : failure(response);
  });
}

const conversation = (projectId: string) => `projects/${encodeURIComponent(projectId)}/conversation`;

/** A decision's conversation with the assistant, oldest first. */
export function readConversation(projectId: string, decisionKey: string): Promise<ActionResult<ConversationMessage[]>> {
  return attempt(async () => {
    const response = await http.get(`${conversation(projectId)}?decisionKey=${encodeURIComponent(decisionKey)}`);
    return response.ok ? success(await response.json<ConversationMessage[]>()) : failure(response);
  });
}

/** Asks the assistant; the answer comes with the question as it was kept. */
export function askAssistant(
  projectId: string,
  body: { decisionKey: string; question: string; documents: string[] },
): Promise<ActionResult<ConversationExchange>> {
  return attempt(async () => {
    const response = await http.post(conversation(projectId), { json: body });
    return response.ok ? success(await response.json<ConversationExchange>()) : failure(response);
  });
}

const readings = (projectId: string) => `projects/${encodeURIComponent(projectId)}/readings`;

/** Starts reading the documents section by section (DNK-122); the answer is the reading, reading. */
export function startReading(projectId: string, documents: string[]): Promise<ActionResult<Reading>> {
  return attempt(async () => {
    const response = await http.post(readings(projectId), { json: { documents } });
    return response.ok ? success(await response.json<Reading>()) : failure(response);
  });
}

export function getReading(projectId: string, id: string): Promise<ActionResult<Reading>> {
  return attempt(async () => {
    const response = await http.get(`${readings(projectId)}/${encodeURIComponent(id)}`);
    return response.ok ? success(await response.json<Reading>()) : failure(response);
  });
}

/**
 * Groups a confirmed reading's rules into decisions and drafts each into a proposal, with a
 * coverage report (DNK-123). The plan runs in the background: read the reading to follow it.
 */
export function planDecisions(
  projectId: string,
  id: string,
  body: { request: string; decisionKey: string },
): Promise<ActionResult<Reading>> {
  return attempt(async () => {
    const response = await http.post(`${readings(projectId)}/${encodeURIComponent(id)}/plan`, { json: body });
    return response.ok ? success(await response.json<Reading>()) : failure(response);
  });
}

/** Confirms the data as corrected: they become the input contract a proposal is drafted with. */
export function confirmFields(projectId: string, id: string, fields: ReadingField[]): Promise<ActionResult<Reading>> {
  return attempt(async () => {
    const response = await http.put(`${readings(projectId)}/${encodeURIComponent(id)}/fields`, { json: { fields } });
    return response.ok ? success(await response.json<Reading>()) : failure(response);
  });
}
