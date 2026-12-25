'use client';

import { PhoneCall } from 'lucide-react';
import { useSearchParams } from 'next/navigation';
import { useTranslations } from 'next-intl';

import { DataTable, type DataTableColumn } from '@/components/shared/data-table';
import { ErrorAlert } from '@/components/shared/error-alert';
import { When } from '@/components/shared/format';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Checkbox } from '@/components/ui/checkbox';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/components/ui/empty';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useCurrentUser } from '@/modules/identity';
import { Link, useRouter } from '@/i18n/navigation';
import { ProjectFrame, projectHref, requestHref, useMembers, type Project } from '@/modules/project';

import { PAGE_SIZE } from './intake.service';
import { AssignmentRulesButton } from './assignment-rules';
import { VerificationSettingsButton } from './verification-settings';
import { OUTCOMES, STATUSES, readFilters, type QueueFilters, type QueueItem, type RequestOutcome } from './schema';
import { useQueue } from './useIntake';

const ALL = 'all';

/** Requests sent from Fieldkit, as branch staff follow them up (DNK-81). */
export function IntakePage() {
  return (
    <ProjectFrame
      section="intake"
      actions={(project) => (
        <>
          <AssignmentRulesButton project={project} />
          <VerificationSettingsButton project={project} />
        </>
      )}
    >
      {(project) => <Queue project={project} />}
    </ProjectFrame>
  );
}

export function OutcomeBadge({ outcome }: { outcome: RequestOutcome | null | undefined }) {
  const t = useTranslations('intake');
  if (!outcome) return <span className="text-muted-foreground">—</span>;
  const variant = outcome === 'favourable' ? 'default' : outcome === 'review' ? 'secondary' : 'outline';
  return <Badge variant={variant}>{t(`outcomes.${outcome}`)}</Badge>;
}

function Queue({ project }: { project: Project }) {
  const t = useTranslations('intake');
  const common = useTranslations('common');
  const router = useRouter();
  const me = useCurrentUser();
  const params = useSearchParams();
  const filters = readFilters(params);
  const offset = Number(params.get('offset')) || 0;
  const query = useQueue(project.id, filters, me.id, offset);
  const members = useMembers(project.id).data;
  const emailOf = (id: string | null | undefined) =>
    (members?.ok ? members.data.find((member) => member.userId === id)?.email : undefined) ?? '';
  const result = query.data;

  const href = (next: QueueFilters, at = 0) => {
    const extra: Record<string, string> = {};
    if (next.decisionKey) extra.decisionKey = next.decisionKey;
    if (next.branch) extra.branch = next.branch;
    if (next.outcome) extra.outcome = next.outcome;
    if (next.status) extra.status = next.status;
    if (next.overdue) extra.overdue = 'true';
    if (next.mine) extra.mine = 'true';
    if (at) extra.offset = String(at);
    return projectHref('intake', project.key, extra);
  };
  const apply = (change: Partial<QueueFilters>) => router.push(href({ ...filters, ...change }));
  const filtered = Object.values(filters).some(Boolean);

  const columns: DataTableColumn<QueueItem>[] = [
    {
      id: 'request',
      header: t('request'),
      cell: ({ row }) => (
        <Link href={requestHref(project.key, row.original.id)} className="grid gap-0.5 hover:underline">
          <span className="font-mono text-sm">{row.original.reference}</span>
          <span className="text-xs text-muted-foreground">
            {[row.original.decisionKey, row.original.branch].filter(Boolean).join(' · ')}
          </span>
        </Link>
      ),
    },
    { id: 'outcome', header: t('outcome'), cell: ({ row }) => <OutcomeBadge outcome={row.original.outcome} /> },
    {
      id: 'status',
      header: t('status'),
      cell: ({ row }) => (
        <span className="flex flex-wrap items-center gap-1">
          <Badge variant="secondary">{t(`statuses.${row.original.status}`)}</Badge>
          {row.original.overdue ? <Badge variant="destructive">{t('overdueBadge')}</Badge> : null}
        </span>
      ),
    },
    {
      id: 'owner',
      header: t('owner'),
      cell: ({ row }) =>
        row.original.assigneeId ? (
          <span className="break-all">{emailOf(row.original.assigneeId)}</span>
        ) : (
          <span className="text-muted-foreground">{t('nobody')}</span>
        ),
    },
    {
      id: 'received',
      header: t('received'),
      cell: ({ row }) => <When value={row.original.receivedAt} as="dateTime" />,
      meta: { className: 'text-muted-foreground' },
    },
    {
      id: 'next',
      header: t('nextAppointment'),
      cell: ({ row }) =>
        row.original.nextAppointment ? <When value={row.original.nextAppointment} as="dateTime" /> : '—',
      meta: { className: 'text-muted-foreground' },
    },
  ];

  return (
    <div className="grid min-w-0 gap-4">
      {/* The project frame already titles the page. */}
      <p className="text-sm text-muted-foreground">
        {t('description', { hours: result?.ok ? result.data.targetHours : 24 })}
      </p>
      <div className="flex flex-wrap items-end gap-2">
        <form
          key={params.toString()}
          className="flex flex-wrap items-end gap-2"
          onSubmit={(event) => {
            event.preventDefault();
            const data = new FormData(event.currentTarget);
            apply({
              decisionKey: String(data.get('decisionKey') ?? '').trim() || undefined,
              branch: String(data.get('branch') ?? '').trim() || undefined,
            });
          }}
        >
          <Input
            name="decisionKey"
            defaultValue={filters.decisionKey}
            placeholder={t('product')}
            aria-label={t('product')}
            className="h-8 w-40"
          />
          <Input
            name="branch"
            defaultValue={filters.branch}
            placeholder={t('branch')}
            aria-label={t('branch')}
            className="h-8 w-40"
          />
          <Button type="submit" size="sm" variant="outline">
            {t('apply')}
          </Button>
        </form>
        <Select
          value={filters.outcome ?? ALL}
          onValueChange={(next) => apply({ outcome: next === ALL ? undefined : (next as RequestOutcome) })}
        >
          <SelectTrigger size="sm" className="w-fit min-w-36" aria-label={t('outcome')}>
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            <SelectItem value={ALL}>{t('allOutcomes')}</SelectItem>
            {OUTCOMES.map((outcome) => (
              <SelectItem key={outcome} value={outcome}>
                {t(`outcomes.${outcome}`)}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
        <Select
          value={filters.status ?? ALL}
          onValueChange={(next) => apply({ status: next === ALL ? undefined : (next as QueueFilters['status']) })}
        >
          <SelectTrigger size="sm" className="w-fit min-w-36" aria-label={t('status')}>
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            <SelectItem value={ALL}>{t('allStatuses')}</SelectItem>
            {STATUSES.map((status) => (
              <SelectItem key={status} value={status}>
                {t(`statuses.${status}`)}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
        <Label className="flex items-center gap-2 text-sm font-normal">
          <Checkbox
            checked={filters.overdue ?? false}
            onCheckedChange={(on) => apply({ overdue: on === true || undefined })}
          />
          {t('overdueOnly')}
        </Label>
        <Label className="flex items-center gap-2 text-sm font-normal">
          <Checkbox
            checked={filters.mine ?? false}
            onCheckedChange={(on) => apply({ mine: on === true || undefined })}
          />
          {t('mineOnly')}
        </Label>
        {filtered ? (
          <Button asChild variant="ghost" size="sm">
            <Link href={href({})}>{t('clearFilters')}</Link>
          </Button>
        ) : null}
      </div>
      {result && !result.ok ? (
        <ErrorAlert
          error={result.error}
          action={
            <Button variant="outline" size="sm" className="mt-2" onClick={() => void query.refetch()}>
              {common('retry')}
            </Button>
          }
        />
      ) : (
        <DataTable
          label={t('title')}
          columns={columns}
          data={result?.data.items}
          getRowId={(item) => item.id}
          pagination={
            result
              ? { offset, pageSize: PAGE_SIZE, total: result.data.total, hrefFor: (next) => href(filters, next) }
              : undefined
          }
          empty={
            <Empty className="border border-dashed">
              <EmptyHeader>
                <EmptyMedia variant="icon">
                  <PhoneCall />
                </EmptyMedia>
                <EmptyTitle>{filtered ? t('emptyFilteredTitle') : t('emptyTitle')}</EmptyTitle>
                <EmptyDescription>{filtered ? t('emptyFiltered') : t('empty')}</EmptyDescription>
              </EmptyHeader>
            </Empty>
          }
        />
      )}
    </div>
  );
}
