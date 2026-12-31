import { attempt, failure, http, success, type ActionResult } from '@/components/shared/api';

import type {
  ConversationMessage,
  ConversationThread,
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
const threads = (projectId: string) => `projects/${encodeURIComponent(projectId)}/conversations`;
const thread = (projectId: string, id: string) => `${threads(projectId)}/${encodeURIComponent(id)}`;

/**
 * One thread of a decision's conversation, oldest message first. Without `conversationId` it is
 * the thread last worked in, and a decision nobody has asked about answers an empty conversation.
 */
export function readConversation(
  projectId: string,
  decisionKey: string,
  conversationId?: string,
): Promise<ActionResult<ConversationMessage[]>> {
  return attempt(async () => {
    const query = new URLSearchParams({ decisionKey });
    if (conversationId) query.set('conversationId', conversationId);
    const response = await http.get(`${conversation(projectId)}?${query}`);
    return response.ok ? success(await response.json<ConversationMessage[]>()) : failure(response);
  });
}

/** A decision's threads, the last one worked in first; the ones put aside are left out (DNK-126). */
export function listConversations(
  projectId: string,
  decisionKey: string,
  archived = false,
): Promise<ActionResult<ConversationThread[]>> {
  return attempt(async () => {
    const query = new URLSearchParams({ decisionKey, archived: String(archived) });
    const response = await http.get(`${threads(projectId)}?${query}`);
    return response.ok ? success(await response.json<ConversationThread[]>()) : failure(response);
  });
}

/** Starts another thread. Without a name, its first question names it. */
export function startConversation(
  projectId: string,
  decisionKey: string,
  title?: string,
): Promise<ActionResult<ConversationThread>> {
  return attempt(async () => {
    const response = await http.post(threads(projectId), { json: { decisionKey, title } });
    return response.ok ? success(await response.json<ConversationThread>()) : failure(response);
  });
}

/** Renames a thread (editors and owners). */
export function renameConversation(
  projectId: string,
  id: string,
  title: string,
): Promise<ActionResult<ConversationThread>> {
  return attempt(async () => {
    const response = await http.patch(thread(projectId, id), { json: { title } });
    return response.ok ? success(await response.json<ConversationThread>()) : failure(response);
  });
}

/** Puts a thread aside, or brings it back (editors and owners). Every message is kept. */
export function archiveConversation(
  projectId: string,
  id: string,
  archived: boolean,
): Promise<ActionResult<ConversationThread>> {
  return attempt(async () => {
    const response = await http.patch(thread(projectId, id), { json: { archived } });
    return response.ok ? success(await response.json<ConversationThread>()) : failure(response);
  });
}

/**
 * Removes a thread and its messages for good (owners). It is refused with `CONVERSATION_ACCEPTED`
 * while a proposal the thread asked for sits in the decision.
 */
export function removeConversation(projectId: string, id: string): Promise<ActionResult<null>> {
  return attempt(async () => {
    const response = await http.delete(thread(projectId, id));
    return response.ok ? success(null) : failure(response);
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
