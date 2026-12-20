import { attempt, failure, http, success, type ActionResult } from '@/components/shared/api';

import type { AssignmentRule, Call, CallOutcome, QueueFilters, QueueItem, QueueList, RequestStatus } from './schema';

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

export function listRules(projectId: string): Promise<ActionResult<AssignmentRule[]>> {
  return attempt(async () => {
    const response = await http.get(`projects/${encodeURIComponent(projectId)}/assignment-rules`);
    return response.ok ? success(await response.json<AssignmentRule[]>()) : failure(response);
  });
}

export function getFollowUp(projectId: string, id: string): Promise<ActionResult<QueueItem>> {
  return attempt(async () => {
    const response = await http.get(`${requests(projectId)}/${encodeURIComponent(id)}/follow-up`);
    return response.ok ? success(await response.json<QueueItem>()) : failure(response);
  });
}
