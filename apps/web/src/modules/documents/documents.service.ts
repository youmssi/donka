import { attempt, failure, http, success, type ActionResult } from '@/components/shared/api';

import type { DocumentContent, DocumentVersions, LibraryDocument } from './schema';

const documents = (projectId: string) => `projects/${encodeURIComponent(projectId)}/documents`;
const one = (projectId: string, documentId: string) => `${documents(projectId)}/${encodeURIComponent(documentId)}`;

export function listDocuments(projectId: string): Promise<ActionResult<LibraryDocument[]>> {
  return attempt(async () => {
    const response = await http.get(documents(projectId));
    return response.ok ? success(await response.json<LibraryDocument[]>()) : failure(response);
  });
}

/** Sends the file as it is; a name already in the library makes a new version. */
export function uploadDocument(projectId: string, file: File): Promise<ActionResult<DocumentContent>> {
  return attempt(async () => {
    const response = await http.post(`${documents(projectId)}?name=${encodeURIComponent(file.name)}`, {
      body: file,
      headers: { 'content-type': 'application/octet-stream' },
    });
    return response.ok ? success(await response.json<DocumentContent>()) : failure(response);
  });
}

/** A version's sections, the latest unless `version` is given; the server audits each reading. */
export function readDocument(
  projectId: string,
  documentId: string,
  version?: number,
): Promise<ActionResult<DocumentContent>> {
  return attempt(async () => {
    const query = version === undefined ? '' : `?version=${version}`;
    const response = await http.get(`${one(projectId, documentId)}${query}`);
    return response.ok ? success(await response.json<DocumentContent>()) : failure(response);
  });
}

export function listVersions(projectId: string, documentId: string): Promise<ActionResult<DocumentVersions>> {
  return attempt(async () => {
    const response = await http.get(`${one(projectId, documentId)}/versions`);
    return response.ok ? success(await response.json<DocumentVersions>()) : failure(response);
  });
}

export function deleteDocument(projectId: string, documentId: string): Promise<ActionResult<null>> {
  return attempt(async () => {
    const response = await http.delete(one(projectId, documentId));
    return response.ok ? success(null) : failure(response);
  });
}
