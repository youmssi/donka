'use client';

import { FileText, TriangleAlert, Trash2, Upload } from 'lucide-react';
import { useFormatter, useTranslations } from 'next-intl';
import { useCallback, useEffect, useRef, useState } from 'react';
import { toast } from 'sonner';

import type { ActionError } from '@/components/shared/api';
import { ErrorAlert } from '@/components/shared/error-alert';
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
  AlertDialogTrigger,
} from '@/components/ui/alert-dialog';
import { Alert, AlertDescription } from '@/components/ui/alert';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Empty, EmptyDescription, EmptyHeader, EmptyTitle } from '@/components/ui/empty';
import { Spinner } from '@/components/ui/spinner';
import { useModule } from '@/modules/licence';
import { ProjectFrame, type Project } from '@/modules/project';

import { deleteDocument, listDocuments, listVersions, readDocument, uploadDocument } from './documents.service';
import type { DocumentContent, DocumentVersion, LibraryDocument } from './schema';

/** The files the library reads; the server checks again. Pictures need a document reader. */
const ACCEPT =
  '.pdf,.docx,.md,.markdown,.txt,.png,.jpg,.jpeg,application/pdf,text/markdown,text/plain,image/png,image/jpeg';

export function DocumentsPage() {
  return <ProjectFrame section="documents">{(project) => <Documents project={project} />}</ProjectFrame>;
}

/** Why the server could not read a file, from the error's details. */
function unreadableReason(error: ActionError): string | undefined {
  const details = error.details;
  if (details && typeof details === 'object' && 'reason' in details && typeof details.reason === 'string') {
    return details.reason;
  }
  return undefined;
}

function Documents({ project }: { project: Project }) {
  const t = useTranslations('documents');
  const licensed = useModule('authoring');
  const canUpload = project.role !== 'viewer' && project.archivedAt === null;
  const [documents, setDocuments] = useState<LibraryDocument[] | null>(null);
  const [open, setOpen] = useState<string | null>(null);
  const [error, setError] = useState<ActionError | null>(null);
  const [uploading, setUploading] = useState(false);
  /** How far a batch has got, so the button counts the files rather than going quiet. */
  const [progress, setProgress] = useState<{ done: number; total: number } | null>(null);
  /** The files of a batch the server could not read, named next to the reason it gave. */
  const [unread, setUnread] = useState<string[]>([]);
  const input = useRef<HTMLInputElement>(null);

  const refresh = useCallback(async () => {
    const result = await listDocuments(project.id);
    if (result.ok) setDocuments(result.data);
    else setError(result.error);
  }, [project.id]);

  useEffect(() => {
    if (!licensed) return;
    let cancelled = false;
    void listDocuments(project.id).then((result) => {
      if (cancelled) return;
      if (result.ok) setDocuments(result.data);
      else setError(result.error);
    });
    return () => {
      cancelled = true;
    };
  }, [licensed, project.id]);

  /**
   * Reads the chosen files one after another, so a file the server refuses (a scan, without a
   * document reader) stops neither the files before it nor the files after it: each is reported
   * by name at the end, with the reason the server gave for the first of them.
   */
  async function upload(files: File[]) {
    setUploading(true);
    setProgress({ done: 0, total: files.length });
    setError(null);
    setUnread([]);
    const added: { documentId: string; name: string; version: number; sections: number }[] = [];
    const refused: { name: string; error: ActionError }[] = [];
    for (const [index, file] of files.entries()) {
      const result = await uploadDocument(project.id, file);
      setProgress({ done: index + 1, total: files.length });
      if (result.ok) {
        added.push({
          documentId: result.data.documentId,
          name: result.data.name,
          version: result.data.version.number,
          sections: result.data.sections.length,
        });
      } else {
        refused.push({ name: file.name, error: result.error });
      }
    }
    setUploading(false);
    setProgress(null);
    if (input.current) input.current.value = '';
    const last = added.at(-1);
    if (added.length === 1 && last) {
      toast.success(t('uploaded', { name: last.name, version: last.version, sections: last.sections }));
    } else if (added.length > 1) {
      toast.success(t('uploadedMany', { count: added.length }));
    }
    if (last) setOpen(last.documentId);
    const first = refused.at(0);
    if (first) {
      setError(first.error);
      setUnread(refused.map((one) => one.name));
    }
    if (added.length > 0) await refresh();
  }

  if (!licensed) {
    return (
      <Alert>
        <AlertDescription>{t('off')}</AlertDescription>
      </Alert>
    );
  }

  const unreadable = error?.code === 'DOCUMENT_UNREADABLE' ? unreadableReason(error) : undefined;

  return (
    <div className="grid min-w-0 gap-4">
      <Card>
        <CardHeader>
          <CardTitle>{t('title')}</CardTitle>
          <CardDescription>{t('description')}</CardDescription>
        </CardHeader>
        <CardContent className="grid gap-3">
          {canUpload ? (
            <div className="flex flex-wrap items-center gap-2">
              <input
                ref={input}
                type="file"
                multiple
                accept={ACCEPT}
                className="sr-only"
                aria-label={t('chooseFile')}
                onChange={(event) => {
                  const files = Array.from(event.target.files ?? []);
                  if (files.length > 0) void upload(files);
                }}
              />
              <Button onClick={() => input.current?.click()} disabled={uploading}>
                {uploading ? <Spinner /> : <Upload aria-hidden />}
                {uploading
                  ? progress && progress.total > 1
                    ? t('uploadingCount', { done: progress.done, total: progress.total })
                    : t('uploading')
                  : t('upload')}
              </Button>
              <p className="text-sm text-muted-foreground">{t('formats')}</p>
            </div>
          ) : (
            <p className="text-sm text-muted-foreground">{t('readOnly')}</p>
          )}
          <p className="text-sm text-muted-foreground">{t('newVersion')}</p>
          {unread.length > 0 ? (
            <p className="text-sm text-muted-foreground">
              {t('notRead', { count: unread.length, names: unread.join(', ') })}
            </p>
          ) : null}
          {error ? (
            unreadable ? (
              <Alert variant="destructive">
                <AlertDescription>{t(`unreadable.${unreadable}` as 'unreadable.unreadable')}</AlertDescription>
              </Alert>
            ) : (
              <ErrorAlert error={error} />
            )
          ) : null}
        </CardContent>
      </Card>

      {documents === null ? (
        <Spinner />
      ) : documents.length === 0 ? (
        <Empty>
          <EmptyHeader>
            <EmptyTitle>{t('emptyTitle')}</EmptyTitle>
            <EmptyDescription>{t('emptyDescription')}</EmptyDescription>
          </EmptyHeader>
        </Empty>
      ) : (
        <ul className="grid gap-2" aria-label={t('listLabel')}>
          {documents.map((document) => (
            <li key={document.id}>
              <DocumentRow
                document={document}
                open={open === document.id}
                onToggle={() => setOpen(open === document.id ? null : document.id)}
              />
              {open === document.id ? (
                <DocumentViewer
                  project={project}
                  document={document}
                  onDeleted={async () => {
                    setOpen(null);
                    await refresh();
                  }}
                />
              ) : null}
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}

function DocumentRow({ document, open, onToggle }: { document: LibraryDocument; open: boolean; onToggle: () => void }) {
  const t = useTranslations('documents');
  const format = useFormatter();
  return (
    <button
      type="button"
      onClick={onToggle}
      aria-expanded={open}
      className="flex w-full min-w-0 items-start gap-3 rounded-lg border p-3 text-left hover:bg-muted/50"
    >
      <FileText aria-hidden className="mt-0.5 size-4 shrink-0 text-muted-foreground" />
      <span className="grid min-w-0 flex-1 gap-1">
        <span className="truncate font-medium">{document.name}</span>
        <span className="text-sm text-muted-foreground">
          {t('summary', {
            version: document.latest,
            sections: document.sections,
            size: format.number(document.sizeBytes / 1024, { maximumFractionDigits: 0 }),
            date: format.dateTime(new Date(document.updatedAt), { dateStyle: 'medium' }),
          })}
        </span>
      </span>
      <span className="flex shrink-0 flex-col items-end gap-1">
        <Badge variant="secondary" className="uppercase">
          {document.format}
        </Badge>
        {document.readBy !== 'studio' ? <Badge variant="outline">{t(`readBy.${document.readBy}`)}</Badge> : null}
        {document.flaggedPages > 0 ? (
          <Badge variant="destructive">
            <TriangleAlert aria-hidden />
            {t('flaggedPages', { count: document.flaggedPages })}
          </Badge>
        ) : null}
      </span>
    </button>
  );
}

function DocumentViewer({
  project,
  document,
  onDeleted,
}: {
  project: Project;
  document: LibraryDocument;
  onDeleted: () => Promise<void>;
}) {
  const t = useTranslations('documents');
  const common = useTranslations('common');
  const format = useFormatter();
  const [version, setVersion] = useState<number | undefined>(undefined);
  const [content, setContent] = useState<DocumentContent | null>(null);
  const [versions, setVersions] = useState<DocumentVersion[]>([]);
  const [error, setError] = useState<ActionError | null>(null);
  const [deleting, setDeleting] = useState(false);

  useEffect(() => {
    let cancelled = false;
    void readDocument(project.id, document.id, version).then((result) => {
      if (cancelled) return;
      if (result.ok) setContent(result.data);
      else setError(result.error);
    });
    return () => {
      cancelled = true;
    };
  }, [document.id, project.id, version, document.latest]);

  useEffect(() => {
    let cancelled = false;
    void listVersions(project.id, document.id).then((result) => {
      if (!cancelled && result.ok) setVersions(result.data.versions);
    });
    return () => {
      cancelled = true;
    };
  }, [document.id, project.id, document.latest]);

  async function remove() {
    setDeleting(true);
    const result = await deleteDocument(project.id, document.id);
    setDeleting(false);
    if (!result.ok) {
      setError(result.error);
      return;
    }
    toast.success(t('deleted', { name: document.name }));
    await onDeleted();
  }

  return (
    <div className="mt-2 grid min-w-0 gap-3 rounded-lg border bg-muted/20 p-3">
      <p className="text-sm text-muted-foreground">{t('auditedNote')}</p>
      {versions.length > 1 ? (
        <div className="flex flex-wrap gap-2" role="group" aria-label={t('versions')}>
          {versions.map((v) => {
            const current = (version ?? document.latest) === v.number;
            return (
              <Button
                key={v.id}
                size="sm"
                variant={current ? 'default' : 'outline'}
                aria-pressed={current}
                onClick={() => setVersion(v.number === document.latest ? undefined : v.number)}
              >
                {t('versionLabel', {
                  version: v.number,
                  date: format.dateTime(new Date(v.uploadedAt), { dateStyle: 'short' }),
                })}
              </Button>
            );
          })}
        </div>
      ) : null}
      {error ? <ErrorAlert error={error} /> : null}
      {content === null && !error ? <Spinner /> : null}
      {content ? <FlaggedPages version={content.version} /> : null}
      {content ? (
        <ol className="grid gap-3" aria-label={t('sections')}>
          {content.sections.map((section) => (
            <li key={section.index} className="grid min-w-0 gap-1">
              <p className="text-sm font-medium">
                {t('sectionHeading', {
                  index: section.index,
                  heading: section.heading ?? t('untitled'),
                })}
                {section.page ? (
                  <span className="font-normal text-muted-foreground"> · {t('page', { page: section.page })}</span>
                ) : null}
              </p>
              <p className="text-sm break-words whitespace-pre-wrap text-muted-foreground">{section.text}</p>
            </li>
          ))}
        </ol>
      ) : null}
      {project.role === 'owner' ? (
        <AlertDialog>
          <AlertDialogTrigger asChild>
            <Button variant="outline" className="w-fit" disabled={deleting}>
              {deleting ? <Spinner /> : <Trash2 aria-hidden />}
              {t('delete')}
            </Button>
          </AlertDialogTrigger>
          <AlertDialogContent>
            <AlertDialogHeader>
              <AlertDialogTitle>{t('deleteTitle', { name: document.name })}</AlertDialogTitle>
              <AlertDialogDescription>{t('deleteConfirm')}</AlertDialogDescription>
            </AlertDialogHeader>
            <AlertDialogFooter>
              <AlertDialogCancel>{common('cancel')}</AlertDialogCancel>
              <AlertDialogAction onClick={() => void remove()}>{t('delete')}</AlertDialogAction>
            </AlertDialogFooter>
          </AlertDialogContent>
        </AlertDialog>
      ) : null}
    </div>
  );
}

/** The pages that gave almost no text, for a person to check against the original (DNK-121). */
function FlaggedPages({ version }: { version: DocumentVersion }) {
  const t = useTranslations('documents');
  const format = useFormatter();
  const flagged = version.pages.filter((page) => page.flagged).map((page) => String(page.page));
  if (flagged.length === 0) return null;
  return (
    <Alert variant="destructive">
      <TriangleAlert aria-hidden />
      <AlertDescription>
        {t('flaggedNote', { count: flagged.length, pages: format.list(flagged, { type: 'conjunction' }) })}
      </AlertDescription>
    </Alert>
  );
}
