'use client';

import { useTranslations } from 'next-intl';
import { useState } from 'react';
import { toast } from 'sonner';

import { ErrorAlert } from '@/components/shared/error-alert';
import { When } from '@/components/shared/format';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useMembers, type Project } from '@/modules/project';

import { CALL_OUTCOMES, STATUSES, type CallOutcome, type RequestStatus } from './schema';
import { useCalls, useFollowUp, useFollowUpState } from './useIntake';

const NOBODY = 'nobody';

/** Who follows a request up, where it stands and each call to the applicant (DNK-81). */
export function FollowUp({ project, id }: { project: Project; id: string }) {
  const t = useTranslations('intake');
  const state = useFollowUpState(project.id, id).data;
  const calls = useCalls(project.id, id).data;
  const members = useMembers(project.id).data;
  const actions = useFollowUp(project.id, id);
  const [outcome, setOutcome] = useState<CallOutcome>('reached');
  const [next, setNext] = useState('');
  const canAct = project.role !== 'viewer';
  const emailOf = (userId: string | null | undefined) =>
    (members?.ok ? members.data.find((member) => member.userId === userId)?.email : undefined) ?? '';

  if (state && !state.ok) return <ErrorAlert error={state.error} />;
  const item = state?.data;

  const report = (ok: boolean, error?: unknown) => {
    if (ok) toast.success(t('saved'));
    else toast.error(t('notSaved'), { description: error instanceof Error ? error.message : undefined });
  };

  return (
    <Card>
      <CardHeader>
        <CardTitle>{t('followUp')}</CardTitle>
        <CardDescription>
          {item?.overdue ? <Badge variant="destructive">{t('overdueBadge')}</Badge> : t('followUpDescription')}
        </CardDescription>
      </CardHeader>
      <CardContent className="grid gap-4 text-sm">
        <div className="grid gap-2">
          <Label htmlFor="follow-up-status">{t('status')}</Label>
          <Select
            value={item?.status}
            disabled={!canAct || !item}
            onValueChange={(status) =>
              void actions.move.mutateAsync(status as RequestStatus).then((result) => report(result.ok))
            }
          >
            <SelectTrigger id="follow-up-status" className="w-full">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              {STATUSES.map((status) => (
                <SelectItem key={status} value={status}>
                  {t(`statuses.${status}`)}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        </div>
        <div className="grid gap-2">
          <Label htmlFor="follow-up-owner">{t('owner')}</Label>
          <Select
            value={item?.assigneeId ?? NOBODY}
            disabled={!canAct || !item}
            onValueChange={(owner) =>
              void actions.assign.mutateAsync(owner === NOBODY ? null : owner).then((result) => report(result.ok))
            }
          >
            <SelectTrigger id="follow-up-owner" className="w-full">
              <SelectValue>{item?.assigneeId ? emailOf(item.assigneeId) : t('nobody')}</SelectValue>
            </SelectTrigger>
            <SelectContent>
              <SelectItem value={NOBODY}>{t('nobody')}</SelectItem>
              {(members?.ok ? members.data : []).map((member) => (
                <SelectItem key={member.userId} value={member.userId}>
                  {member.email}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        </div>

        {canAct ? (
          <form
            className="grid gap-2 rounded-md border p-3"
            onSubmit={(event) => {
              event.preventDefault();
              const at = next ? new Date(next).toISOString() : null;
              void actions.call.mutateAsync({ outcome, nextAppointment: at }).then((result) => {
                report(result.ok);
                if (result.ok) setNext('');
              });
            }}
          >
            <span className="font-medium">{t('logCall')}</span>
            <Select value={outcome} onValueChange={(value) => setOutcome(value as CallOutcome)}>
              <SelectTrigger className="w-full" aria-label={t('callOutcome')}>
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                {CALL_OUTCOMES.map((value) => (
                  <SelectItem key={value} value={value}>
                    {t(`callOutcomes.${value}`)}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
            <Label htmlFor="follow-up-next" className="font-normal">
              {t('nextAppointment')}
            </Label>
            <Input
              id="follow-up-next"
              type="datetime-local"
              value={next}
              onChange={(event) => setNext(event.target.value)}
            />
            <Button type="submit" size="sm" className="w-fit" disabled={actions.call.isPending}>
              {t('saveCall')}
            </Button>
          </form>
        ) : null}

        <div className="grid gap-2">
          <span className="font-medium">{t('calls')}</span>
          {calls?.ok && calls.data.length > 0 ? (
            <ul className="grid gap-2">
              {calls.data.map((call) => (
                <li key={call.id} className="grid gap-0.5 rounded-md bg-muted/50 p-2">
                  <span>
                    {t(`callOutcomes.${call.outcome}`)} · <When value={call.calledAt} as="dateTime" />
                  </span>
                  <span className="text-xs break-all text-muted-foreground">{emailOf(call.calledBy)}</span>
                  {call.nextAppointment ? (
                    <span className="flex flex-wrap gap-1 text-xs">
                      <span>{t('nextAppointment')}</span>
                      <When value={call.nextAppointment} as="dateTime" />
                    </span>
                  ) : null}
                </li>
              ))}
            </ul>
          ) : (
            <span className="text-muted-foreground">{t('noCalls')}</span>
          )}
        </div>
      </CardContent>
    </Card>
  );
}
