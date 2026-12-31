import { readErrorBody } from './client';

/**
 * Error codes the web app has a translated message for (`errors.<code>` in the
 * catalogs). NETWORK and UNEXPECTED are the web app's own.
 */
export const KNOWN_ERROR_CODES = [
  'INVALID_CREDENTIALS',
  'INVALID_SETUP_LINK',
  'UNAUTHENTICATED',
  'FORBIDDEN',
  'EMAIL_TAKEN',
  'SIGN_IN_EXPIRED',
  'INVALID_CODE',
  'SECOND_STEP_ALREADY_ON',
  'SECOND_STEP_OFF',
  'SECOND_STEP_REQUIRED',
  'DATABASE_UNAVAILABLE',
  'INVALID_REQUEST',
  'PROJECT_NOT_FOUND',
  'PROJECT_KEY_TAKEN',
  'PROJECT_ARCHIVED',
  'ALREADY_MEMBER',
  'MEMBER_NOT_FOUND',
  'LAST_OWNER',
  'NO_SUCH_USER',
  'DECISION_NOT_FOUND',
  'DECISION_KEY_TAKEN',
  'DECISION_CONFLICT',
  'INVALID_DECISION',
  'EVALUATION_FAILED',
  'VERSION_NOT_FOUND',
  'VERSION_UNCHANGED',
  'SCENARIO_NOT_FOUND',
  'SCENARIO_NAME_TAKEN',
  'RELEASE_NOT_FOUND',
  'RELEASE_CONFLICT',
  'UNVERSIONED_DECISIONS',
  'NOTHING_TO_RELEASE',
  'APPROVAL_REQUIRED',
  'NOT_RETRYABLE',
  'DEPLOYMENT_NOT_FOUND',
  'ENVIRONMENT_NOT_FOUND',
  'TOKEN_NOT_FOUND',
  'APPROVAL_NOT_FOUND',
  'ANALYSIS_DISABLED',
  'ANALYSIS_OUTCOME_UNCONFIGURED',
  'NOT_ON_STAGING',
  'NO_APPROVER',
  'PROTECTED_FIELD_JUSTIFICATION_REQUIRED',
  'APPROVAL_PENDING',
  'SELF_APPROVAL',
  'APPROVAL_DECIDED',
  'NOT_REQUESTER',
  'NEVER_APPROVED',
  'ALREADY_LIVE',
  'RECORD_NOT_FOUND',
  'REQUEST_NOT_FOUND',
  'RULE_TAKEN',
  'ASSIGNMENT_RULE_NOT_FOUND',
  'REFERENCE_TAKEN',
  'RELEASE_NOT_PUBLISHED',
  'RETENTION_RULE_RUNS',
  'RETENTION_RULE_NOT_FOUND',
  'CONTEST_NOT_FOUND',
  'CONTEST_OPEN',
  'CONTEST_REVIEWED',
  'EXPLAIN_DECLINED',
  'EXPLAIN_UNAVAILABLE',
  'LICENCE_INACTIVE',
  'ALREADY_SET_UP',
  'NOT_SET_UP',
  'PRODUCTION_NEEDS_LICENCE',
  'MODULE_NOT_LICENSED',
  'MODULE_OFF',
  'RATE_LIMITED',
  'INVALID_CONTRACT',
  'INVALID_PACK',
  'PACK_TOO_LARGE',
  'PACK_NOT_FOUND',
  'DOCUMENT_NOT_FOUND',
  'DOCUMENT_VERSION_NOT_FOUND',
  'RUNTIME_NOT_CONFIGURED',
  'VERIFICATION_TOKEN_MISSING',
  'VERIFICATION_TOKEN_REFUSED',
  'DECISION_NOT_SERVED',
  'RUNTIME_UNAVAILABLE',
  'EVALUATION_REFUSED',
  'LOOKUP_NOT_CONFIGURED',
  'NOT_OVERRIDABLE',
  'NOTHING_TO_CONFIRM',
  'SECOND_PERSON_NEEDED',
  'DOCUMENT_TOO_LARGE',
  'DOCUMENT_UNREADABLE',
  'PROPOSAL_NOT_FOUND',
  'PROPOSAL_NOT_READY',
  'READING_NOT_FOUND',
  'READING_NOT_READY',
  'CONVERSATION_NOT_FOUND',
  'CONVERSATION_ACCEPTED',
  'ASSISTANT_UNAVAILABLE',
  'NETWORK',
  'UNEXPECTED',
] as const;

export type ErrorCode = (typeof KNOWN_ERROR_CODES)[number];

export interface ActionError {
  /** Key of the message to show, under `errors` in the catalogs. */
  code: ErrorCode;
  /** Quote it when reporting a problem; absent when the server was not reached. */
  requestId?: string;
  /** Fields the server refused, by field name. */
  fieldErrors?: Record<string, string>;
  /** Machine-readable context of some errors (who saved first, the engine's error…). */
  details?: unknown;
}

/** What every service call returns: expected failures are values, never exceptions. */
export type ActionResult<T> = { ok: true; data: T } | { ok: false; error: ActionError };

export const success = <T>(data: T): ActionResult<T> => ({ ok: true, data });

function isKnown(code: string): code is ErrorCode {
  return (KNOWN_ERROR_CODES as readonly string[]).includes(code);
}

/** Turns a failed response into an ActionError the UI can translate. */
export async function failure(response: Response): Promise<{ ok: false; error: ActionError }> {
  const body = await readErrorBody(response);
  const code = body && isKnown(body.code) ? body.code : 'UNEXPECTED';
  return {
    ok: false,
    error: {
      code,
      requestId: body?.requestId ?? response.headers.get('x-request-id') ?? undefined,
      fieldErrors: body?.fields ?? undefined,
      details: body?.details ?? undefined,
    },
  };
}

/** Runs a request, mapping "server unreachable" (network error, timeout) to NETWORK. */
export async function attempt<T>(run: () => Promise<ActionResult<T>>): Promise<ActionResult<T>> {
  try {
    return await run();
  } catch {
    return { ok: false, error: { code: 'NETWORK' } };
  }
}

/**
 * The error an API error body's text names, as the streamed routes send it (an `error` part's
 * text, or the body of a refused request): UNEXPECTED when the text is not one.
 */
export function errorFromText(text: string): ActionError {
  try {
    const body: unknown = JSON.parse(text);
    if (body && typeof body === 'object' && 'code' in body && typeof body.code === 'string') {
      const known = body as { code: string; requestId?: string; fields?: Record<string, string>; details?: unknown };
      return {
        code: isKnown(known.code) ? known.code : 'UNEXPECTED',
        requestId: known.requestId ?? undefined,
        fieldErrors: known.fields ?? undefined,
        details: known.details ?? undefined,
      };
    }
  } catch {
    // Not an error body: a network failure or a proxy's page.
  }
  return { code: text.toLowerCase().includes('fetch') ? 'NETWORK' : 'UNEXPECTED' };
}
