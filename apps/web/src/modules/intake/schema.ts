import type { ApiSchemas } from '@/components/shared/api';

export type QueueItem = ApiSchemas['QueueItemResponse'];
export type QueueList = ApiSchemas['QueueResponse'];
export type RequestStatus = ApiSchemas['RequestStatus'];
export type RequestOutcome = ApiSchemas['RequestOutcome'];
export type CallOutcome = ApiSchemas['CallOutcomeName'];
export type Call = ApiSchemas['CallResponse'];
export type AssignmentRule = ApiSchemas['AssignmentRuleResponse'];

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
