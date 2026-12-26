import { attempt, failure, http, success, type ActionResult } from '@/components/shared/api';

import type {
  Approval,
  CiToken,
  IssuedCiToken,
  ApprovalList,
  ApprovalReview,
  AnalysisJob,
  Deployment,
  EnvironmentName,
  EnvironmentState,
  IssuedToken,
  Release,
  ReleaseList,
  ReleasePreview,
  ReleaseSummary,
  ReleaseValues,
  RuntimeToken,
} from './schema';

const project = (projectId: string) => `projects/${encodeURIComponent(projectId)}`;
const environment = (projectId: string, env: EnvironmentName) => `${project(projectId)}/environments/${env}`;

export const RELEASES_PAGE_SIZE = 50;
export const APPROVALS_PAGE_SIZE = 50;

export function listReleases(projectId: string, offset: number): Promise<ActionResult<ReleaseList>> {
  return attempt(async () => {
    const response = await http.get(`${project(projectId)}/releases`, {
      searchParams: { limit: RELEASES_PAGE_SIZE, offset },
    });
    return response.ok ? success(await response.json<ReleaseList>()) : failure(response);
  });
}

export function getRelease(projectId: string, id: string): Promise<ActionResult<Release>> {
  return attempt(async () => {
    const response = await http.get(`${project(projectId)}/releases/${encodeURIComponent(id)}`);
    return response.ok ? success(await response.json<Release>()) : failure(response);
  });
}

export function previewRelease(projectId: string): Promise<ActionResult<ReleasePreview>> {
  return attempt(async () => {
    const response = await http.get(`${project(projectId)}/releases/preview`);
    return response.ok ? success(await response.json<ReleasePreview>()) : failure(response);
  });
}

export function createRelease(projectId: string, values: ReleaseValues): Promise<ActionResult<Release>> {
  return attempt(async () => {
    const response = await http.post(`${project(projectId)}/releases`, { json: values });
    return response.ok ? success(await response.json<Release>()) : failure(response);
  });
}

export function listEnvironments(projectId: string): Promise<ActionResult<EnvironmentState[]>> {
  return attempt(async () => {
    const response = await http.get(`${project(projectId)}/environments`);
    return response.ok ? success((await response.json<{ items: EnvironmentState[] }>()).items) : failure(response);
  });
}

/** Queues the release for the environment; the artifact is written shortly after. */
export function deployRelease(
  projectId: string,
  env: EnvironmentName,
  releaseId: string,
): Promise<ActionResult<Deployment>> {
  return attempt(async () => {
    const response = await http.post(`${environment(projectId, env)}/deployments`, { json: { releaseId } });
    return response.ok ? success(await response.json<Deployment>()) : failure(response);
  });
}

export function retryDeployment(
  projectId: string,
  env: EnvironmentName,
  id: string,
): Promise<ActionResult<Deployment>> {
  return attempt(async () => {
    const response = await http.post(`${environment(projectId, env)}/deployments/${encodeURIComponent(id)}/retry`);
    return response.ok ? success(await response.json<Deployment>()) : failure(response);
  });
}

export function listTokens(projectId: string, env: EnvironmentName): Promise<ActionResult<RuntimeToken[]>> {
  return attempt(async () => {
    const response = await http.get(`${environment(projectId, env)}/tokens`);
    return response.ok ? success((await response.json<{ items: RuntimeToken[] }>()).items) : failure(response);
  });
}

export function issueToken(projectId: string, env: EnvironmentName, name: string): Promise<ActionResult<IssuedToken>> {
  return attempt(async () => {
    const response = await http.post(`${environment(projectId, env)}/tokens`, { json: { name } });
    return response.ok ? success(await response.json<IssuedToken>()) : failure(response);
  });
}

export function revokeToken(projectId: string, env: EnvironmentName, id: string): Promise<ActionResult<null>> {
  return attempt(async () => {
    const response = await http.delete(`${environment(projectId, env)}/tokens/${encodeURIComponent(id)}`);
    return response.ok ? success(null) : failure(response);
  });
}

/** Read-only tokens CI pipelines pull the project's artifacts with (`POST /rules-sync`). */
export function listCiTokens(projectId: string): Promise<ActionResult<CiToken[]>> {
  return attempt(async () => {
    const response = await http.get(`${project(projectId)}/ci-tokens`);
    return response.ok ? success((await response.json<{ items: CiToken[] }>()).items) : failure(response);
  });
}

export function issueCiToken(projectId: string, name: string): Promise<ActionResult<IssuedCiToken>> {
  return attempt(async () => {
    const response = await http.post(`${project(projectId)}/ci-tokens`, { json: { name } });
    return response.ok ? success(await response.json<IssuedCiToken>()) : failure(response);
  });
}

export function revokeCiToken(projectId: string, id: string): Promise<ActionResult<null>> {
  return attempt(async () => {
    const response = await http.delete(`${project(projectId)}/ci-tokens/${encodeURIComponent(id)}`);
    return response.ok ? success(null) : failure(response);
  });
}

const approvals = (projectId: string) => `${project(projectId)}/approvals`;
const approval = (projectId: string, id: string) => `${approvals(projectId)}/${encodeURIComponent(id)}`;

export function listApprovals(projectId: string, offset: number): Promise<ActionResult<ApprovalList>> {
  return attempt(async () => {
    const response = await http.get(approvals(projectId), { searchParams: { limit: APPROVALS_PAGE_SIZE, offset } });
    return response.ok ? success(await response.json<ApprovalList>()) : failure(response);
  });
}

export function getApproval(projectId: string, id: string): Promise<ActionResult<ApprovalReview>> {
  return attempt(async () => {
    const response = await http.get(approval(projectId, id));
    return response.ok ? success(await response.json<ApprovalReview>()) : failure(response);
  });
}

export function startAnalysis(
  projectId: string,
  approvalId: string,
  body: { decisionKey: string; from: string; until: string },
): Promise<ActionResult<AnalysisJob>> {
  return attempt(async () => {
    const response = await http.post(`${approval(projectId, approvalId)}/analysis`, { json: body });
    return response.ok ? success(await response.json<AnalysisJob>()) : failure(response);
  });
}

/** A draft from the playground against what production decided (DNK-58); nothing is saved. */
export function startDraftAnalysis(
  projectId: string,
  body: { decisionKey: string; content: unknown; from: string; until: string },
): Promise<ActionResult<AnalysisJob>> {
  return attempt(async () => {
    const response = await http.post(`${project(projectId)}/analysis`, { json: body });
    return response.ok ? success(await response.json<AnalysisJob>()) : failure(response);
  });
}

export function latestAnalysis(projectId: string, approvalId: string): Promise<ActionResult<AnalysisJob | null>> {
  return attempt(async () => {
    const response = await http.get(`${approval(projectId, approvalId)}/analysis`);
    return response.ok ? success(await response.json<AnalysisJob | null>()) : failure(response);
  });
}

export function getAnalysis(projectId: string, jobId: string): Promise<ActionResult<AnalysisJob>> {
  return attempt(async () => {
    const response = await http.get(`${project(projectId)}/analysis/${encodeURIComponent(jobId)}`);
    return response.ok ? success(await response.json<AnalysisJob>()) : failure(response);
  });
}

export function cancelAnalysis(projectId: string, jobId: string): Promise<ActionResult<AnalysisJob>> {
  return attempt(async () => {
    const response = await http.post(`${project(projectId)}/analysis/${encodeURIComponent(jobId)}/cancel`);
    return response.ok ? success(await response.json<AnalysisJob>()) : failure(response);
  });
}

/**
 * Asks for the release live on staging to go to production; owners are emailed.
 *
 * `effectiveAt` publishes the release to take effect at that instant instead of as soon as it
 * is approved: the second owner approves the release and its date together (DNK-78). The zone
 * travels with it for the reader; the instant is what decides.
 */
export function requestApproval(
  projectId: string,
  releaseId: string,
  justification?: string,
  schedule?: { effectiveAt: string; timeZone: string },
): Promise<ActionResult<Approval>> {
  return attempt(async () => {
    const response = await http.post(approvals(projectId), {
      json: { releaseId, justification, ...schedule },
    });
    return response.ok ? success(await response.json<Approval>()) : failure(response);
  });
}

/** Cancels a production release waiting for its date; what is in force is published again. */
export function cancelSchedule(projectId: string): Promise<ActionResult<Deployment | null>> {
  return attempt(async () => {
    const response = await http.post(`${project(projectId)}/environments/production/schedule/cancel`);
    return response.ok ? success(await response.json<Deployment | null>()) : failure(response);
  });
}

export function approve(projectId: string, id: string): Promise<ActionResult<Approval>> {
  return attempt(async () => {
    const response = await http.post(`${approval(projectId, id)}/approve`);
    return response.ok ? success(await response.json<Approval>()) : failure(response);
  });
}

export function reject(projectId: string, id: string, reason: string): Promise<ActionResult<Approval>> {
  return attempt(async () => {
    const response = await http.post(`${approval(projectId, id)}/reject`, { json: { reason } });
    return response.ok ? success(await response.json<Approval>()) : failure(response);
  });
}

export function withdraw(projectId: string, id: string): Promise<ActionResult<Approval>> {
  return attempt(async () => {
    const response = await http.post(`${approval(projectId, id)}/withdraw`);
    return response.ok ? success(await response.json<Approval>()) : failure(response);
  });
}

/** The releases production can go back to: approved once, not live now. */
export function listRollbackTargets(projectId: string): Promise<ActionResult<ReleaseSummary[]>> {
  return attempt(async () => {
    const response = await http.get(`${project(projectId)}/rollback-targets`);
    return response.ok ? success((await response.json<{ items: ReleaseSummary[] }>()).items) : failure(response);
  });
}

/** Puts an approved release back in production, with a reason and without a new approval. */
export function rollback(projectId: string, releaseId: string, reason: string): Promise<ActionResult<Deployment>> {
  return attempt(async () => {
    const response = await http.post(`${project(projectId)}/rollbacks`, { json: { releaseId, reason } });
    return response.ok ? success(await response.json<Deployment>()) : failure(response);
  });
}

export interface DocumentFile {
  blob: Blob;
  name: string;
}

/**
 * The release as a policy document, for auditors. The language is the one the reader is
 * reading Studio in right now, which is not always the one their account was created with.
 */
export function releaseDocument(
  projectId: string,
  releaseId: string,
  language: string,
): Promise<ActionResult<DocumentFile>> {
  return attempt(async () => {
    const path = `${project(projectId)}/releases/${encodeURIComponent(releaseId)}/document`;
    const response = await http.get(`${path}?language=${encodeURIComponent(language)}`, {
      timeout: 120_000,
    });
    if (!response.ok) return failure(response);
    const name = response.headers.get('content-disposition')?.match(/filename="([^"]+)"/)?.[1];
    return success({ blob: await response.blob(), name: name ?? 'policy.pdf' });
  });
}
