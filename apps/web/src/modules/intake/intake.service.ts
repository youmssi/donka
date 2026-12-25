import { attempt, failure, http, success, type ActionResult } from '@/components/shared/api';

import type {
  AssignmentRule,
  AssignmentRuleChange,
  Call,
  CallOutcome,
  DocumentCheck,
  Lookup,
  QueueFilters,
  QueueItem,
  QueueList,
  RequestOutcome,
  RequestStatus,
  Verification,
  VerificationSettings,
  VerificationSettingsChange,
} from './schema';

export const PAGE_SIZE = 50;

const requests = (projectId: string) => `projects/${encodeURIComponent(projectId)}/requests`;

export function listQueue(
  projectId: string,
  filters: QueueFilters,
  me: string,
  offset: number,
): Promise<ActionResult<QueueList>> {
  return attempt(async () => {
    const params = new URLSearchParams();
    if (filters.decisionKey) params.set('decisionKey', filters.decisionKey);
    if (filters.branch) params.set('branch', filters.branch);
    if (filters.outcome) params.set('outcome', filters.outcome);
    if (filters.status) params.set('status', filters.status);
    if (filters.overdue) params.set('overdue', 'true');
    if (filters.mine) params.set('assigneeId', me);
    params.set('limit', String(PAGE_SIZE));
    params.set('offset', String(offset));
    const response = await http.get(requests(projectId), { searchParams: params });
    return response.ok ? success(await response.json<QueueList>()) : failure(response);
  });
}

export function assignRequest(
  projectId: string,
  id: string,
  assigneeId: string | null,
): Promise<ActionResult<QueueItem>> {
  return attempt(async () => {
    const response = await http.put(`${requests(projectId)}/${encodeURIComponent(id)}/assignee`, {
      json: { assigneeId },
    });
    return response.ok ? success(await response.json<QueueItem>()) : failure(response);
  });
}

export function moveRequest(projectId: string, id: string, status: RequestStatus): Promise<ActionResult<QueueItem>> {
  return attempt(async () => {
    const response = await http.put(`${requests(projectId)}/${encodeURIComponent(id)}/status`, { json: { status } });
    return response.ok ? success(await response.json<QueueItem>()) : failure(response);
  });
}

export function listCalls(projectId: string, id: string): Promise<ActionResult<Call[]>> {
  return attempt(async () => {
    const response = await http.get(`${requests(projectId)}/${encodeURIComponent(id)}/calls`);
    return response.ok ? success(await response.json<Call[]>()) : failure(response);
  });
}

export function logCall(
  projectId: string,
  id: string,
  outcome: CallOutcome,
  nextAppointment: string | null,
): Promise<ActionResult<Call>> {
  return attempt(async () => {
    const response = await http.post(`${requests(projectId)}/${encodeURIComponent(id)}/calls`, {
      json: { outcome, nextAppointment },
    });
    return response.ok ? success(await response.json<Call>()) : failure(response);
  });
}

const assignmentRules = (projectId: string) => `projects/${encodeURIComponent(projectId)}/assignment-rules`;

export function listRules(projectId: string): Promise<ActionResult<AssignmentRule[]>> {
  return attempt(async () => {
    const response = await http.get(assignmentRules(projectId));
    return response.ok ? success(await response.json<AssignmentRule[]>()) : failure(response);
  });
}

/** Owners: new requests for a product and branch go to a member; the most specific rule wins. */
export function addRule(projectId: string, rule: AssignmentRuleChange): Promise<ActionResult<AssignmentRule>> {
  return attempt(async () => {
    const response = await http.post(assignmentRules(projectId), { json: rule });
    return response.ok ? success(await response.json<AssignmentRule>()) : failure(response);
  });
}

/** Owners: requests already given keep their owner. */
export function removeRule(projectId: string, id: string): Promise<ActionResult<null>> {
  return attempt(async () => {
    const response = await http.delete(`${assignmentRules(projectId)}/${encodeURIComponent(id)}`);
    return response.ok ? success(null) : failure(response);
  });
}

export function getFollowUp(projectId: string, id: string): Promise<ActionResult<QueueItem>> {
  return attempt(async () => {
    const response = await http.get(`${requests(projectId)}/${encodeURIComponent(id)}/follow-up`);
    return response.ok ? success(await response.json<QueueItem>()) : failure(response);
  });
}

const verification = (projectId: string, id: string) => `${requests(projectId)}/${encodeURIComponent(id)}/verification`;

export function listVerificationSettings(projectId: string): Promise<ActionResult<VerificationSettings[]>> {
  return attempt(async () => {
    const response = await http.get(`projects/${encodeURIComponent(projectId)}/verification-settings`);
    return response.ok ? success(await response.json<VerificationSettings[]>()) : failure(response);
  });
}

export function saveVerificationSettings(
  projectId: string,
  change: VerificationSettingsChange,
): Promise<ActionResult<VerificationSettings>> {
  return attempt(async () => {
    const response = await http.put(`projects/${encodeURIComponent(projectId)}/verification-settings`, {
      json: change,
    });
    return response.ok ? success(await response.json<VerificationSettings>()) : failure(response);
  });
}

export function lookUpCustomer(projectId: string, id: string, customerNumber: string): Promise<ActionResult<Lookup>> {
  return attempt(async () => {
    const response = await http.post(`${verification(projectId, id)}/lookup`, { json: { customerNumber } });
    return response.ok ? success(await response.json<Lookup>()) : failure(response);
  });
}

export function recordDocuments(
  projectId: string,
  id: string,
  documents: DocumentCheck[],
): Promise<ActionResult<Verification>> {
  return attempt(async () => {
    const response = await http.put(`${verification(projectId, id)}/documents`, { json: documents });
    return response.ok ? success(await response.json<Verification>()) : failure(response);
  });
}

export function verifyRequest(projectId: string, id: string, verified: unknown): Promise<ActionResult<Verification>> {
  return attempt(async () => {
    const response = await http.post(verification(projectId, id), { json: { verified }, timeout: 60_000 });
    return response.ok ? success(await response.json<Verification>()) : failure(response);
  });
}

export function overrideRequest(
  projectId: string,
  id: string,
  outcome: RequestOutcome,
  reason: string,
): Promise<ActionResult<Verification>> {
  return attempt(async () => {
    const response = await http.post(`${verification(projectId, id)}/override`, { json: { outcome, reason } });
    return response.ok ? success(await response.json<Verification>()) : failure(response);
  });
}

export function confirmOverride(projectId: string, id: string): Promise<ActionResult<Verification>> {
  return attempt(async () => {
    const response = await http.post(`${verification(projectId, id)}/confirm`);
    return response.ok ? success(await response.json<Verification>()) : failure(response);
  });
}

export interface SheetFile {
  blob: Blob;
  name: string;
}

/** The request's pre-assessment sheet, as a PDF. */
export function preAssessmentSheet(
  projectId: string,
  id: string,
  language: 'en' | 'fr',
): Promise<ActionResult<SheetFile>> {
  return attempt(async () => {
    const response = await http.get(`${verification(projectId, id)}/sheet`, { searchParams: { language } });
    if (!response.ok) return failure(response);
    const name = response.headers.get('content-disposition')?.match(/filename="([^"]+)"/)?.[1];
    return success({ blob: await response.blob(), name: name ?? 'pre-assessment.pdf' });
  });
}
