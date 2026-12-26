import type { ApiSchemas } from '@/components/shared/api';

export type QueueItem = ApiSchemas['QueueItemResponse'];
export type QueueList = ApiSchemas['QueueResponse'];
export type RequestStatus = ApiSchemas['RequestStatus'];
export type RequestOutcome = ApiSchemas['RequestOutcome'];
export type CallOutcome = ApiSchemas['CallOutcomeName'];
export type Call = ApiSchemas['CallResponse'];
export type AssignmentRule = ApiSchemas['AssignmentRuleResponse'];
export type AssignmentRuleChange = ApiSchemas['AssignmentRuleRequest'];

export const STATUSES: RequestStatus[] = [
  'pre_qualified',
  'contacted',
  'in_verification',
  'sent_on',
  'abandoned',
  'not_eligible',
];
export const OUTCOMES: RequestOutcome[] = ['favourable', 'review', 'unfavourable'];
export const CALL_OUTCOMES: CallOutcome[] = ['reached', 'no_answer', 'wrong_number', 'call_back_later'];

/** What the queue is narrowed to, as the page's address holds it. */
export interface QueueFilters {
  decisionKey?: string;
  branch?: string;
  outcome?: RequestOutcome;
  status?: RequestStatus;
  overdue?: boolean;
  mine?: boolean;
}

export function readFilters(params: URLSearchParams): QueueFilters {
  const outcome = params.get('outcome');
  const status = params.get('status');
  return {
    decisionKey: params.get('decisionKey') || undefined,
    branch: params.get('branch') || undefined,
    outcome: OUTCOMES.includes(outcome as RequestOutcome) ? (outcome as RequestOutcome) : undefined,
    status: STATUSES.includes(status as RequestStatus) ? (status as RequestStatus) : undefined,
    overdue: params.get('overdue') === 'true' || undefined,
    mine: params.get('mine') === 'true' || undefined,
  };
}

export type Verification = ApiSchemas['VerificationResponse'];
export type VerificationSettings = ApiSchemas['VerificationSettingsResponse'];
export type VerificationSettingsChange = ApiSchemas['VerificationSettingsRequest'];
export type VerificationState = ApiSchemas['VerificationStateName'];
export type ChecklistItem = ApiSchemas['ChecklistItemBody'];
export type DocumentCheck = ApiSchemas['DocumentCheckBody'];
export type Lookup = ApiSchemas['LookupResponse'];

/** A field of the request's answers, as a dotted path, with its value. */
export interface Field {
  path: string;
  value: unknown;
}

/** The scalar fields of `value`, as dotted paths; lists count as one field. */
export function fieldsOf(value: unknown, path = ''): Field[] {
  if (value !== null && typeof value === 'object' && !Array.isArray(value)) {
    return Object.entries(value as Record<string, unknown>).flatMap(([key, child]) =>
      fieldsOf(child, path ? `${path}.${key}` : key),
    );
  }
  return path ? [{ path, value }] : [];
}

/** The value at a dotted path, or `undefined`. */
export function valueAt(value: unknown, path: string): unknown {
  let current: unknown = value;
  for (const part of path.split('.')) {
    if (current === null || typeof current !== 'object' || Array.isArray(current)) return undefined;
    current = (current as Record<string, unknown>)[part];
  }
  return current;
}

/** Fields back into an object, nested by their dotted paths. */
export function objectOf(fields: Field[]): Record<string, unknown> {
  const root: Record<string, unknown> = {};
  for (const { path, value } of fields) {
    const parts = path.split('.');
    const last = parts.pop() ?? path;
    let node = root;
    for (const part of parts) {
      const next = node[part];
      if (next === null || typeof next !== 'object' || Array.isArray(next)) node[part] = {};
      node = node[part] as Record<string, unknown>;
    }
    node[last] = value;
  }
  return root;
}
