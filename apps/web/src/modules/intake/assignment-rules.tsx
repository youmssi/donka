'use client';

import { Trash2, UserRoundCog } from 'lucide-react';
import { useTranslations } from 'next-intl';
import { useState } from 'react';
import { toast } from 'sonner';

import type { ActionError } from '@/components/shared/api';
import { ErrorAlert } from '@/components/shared/error-alert';
import { Button } from '@/components/ui/button';
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useDecisionList } from '@/modules/decision';
import { useMembers, type Project } from '@/modules/project';

import { useAssignmentRuleChanges, useAssignmentRules } from './useIntake';

const ANY = '__any__';

/** Owners choose who new requests go to, by product and branch (DNK-81). */
export function AssignmentRulesButton({ project }: { project: Project }) {
  const t = useTranslations('assignmentRules');
  const [open, setOpen] = useState(false);
  if (project.role !== 'owner') return null;
  return (
    <>
      <Button variant="outline" onClick={() => setOpen(true)}>
        <UserRoundCog aria-hidden />
        {t('open')}
      </Button>
      {open ? <RulesDialog project={project} onClose={() => setOpen(false)} /> : null}
    </>
  );
}

function RulesDialog({ project, onClose }: { project: Project; onClose: () => void }) {
  const t = useTranslations('assignmentRules');
  const common = useTranslations('common');
  const rules = useAssignmentRules(project.id).data;
  const members = useMembers(project.id).data;
  const decisions = useDecisionList(project.id).data;
  const { add, remove } = useAssignmentRuleChanges(project.id);
  const keys = decisions?.ok ? decisions.data.map((decision) => decision.key).sort() : [];
  const people = members?.ok ? members.data : [];
  const emailOf = (id: string) => people.find((member) => member.userId === id)?.email ?? t('formerMember');
  const [product, setProduct] = useState(ANY);
  const [branch, setBranch] = useState('');
  const [assignee, setAssignee] = useState('');
  const [error, setError] = useState<ActionError | null>(null);

  const submit = async () => {
    setError(null);
    const result = await add.mutateAsync({
      decisionKey: product === ANY ? null : product,
      branch: branch.trim() || null,
      assigneeId: assignee,
    });
    if (!result.ok) {
      setError(result.error);
      return;
    }
    toast.success(t('added', { email: emailOf(assignee) }));
    setProduct(ANY);
    setBranch('');
    setAssignee('');
  };

  const removeRule = async (id: string) => {
    setError(null);
    const result = await remove.mutateAsync(id);
    if (!result.ok) setError(result.error);
    else toast.success(t('removed'));
  };

  const list = rules?.ok ? rules.data : [];

  return (
    <Dialog open onOpenChange={(open) => (open ? null : onClose())}>
      <DialogContent className="max-h-[90vh] overflow-y-auto sm:max-w-2xl">
        <DialogHeader>
          <DialogTitle>{t('title')}</DialogTitle>
          <DialogDescription>{t('description')}</DialogDescription>
        </DialogHeader>
        {error ? <ErrorAlert error={error} /> : null}
        <div className="grid gap-4 text-sm">
          {rules && !rules.ok ? <ErrorAlert error={rules.error} /> : null}
          {rules?.ok && list.length === 0 ? <p className="text-muted-foreground">{t('empty')}</p> : null}
          {list.length > 0 ? (
            <ul aria-label={t('listLabel')} className="grid gap-2">
              {list.map((rule) => (
                <li key={rule.id} className="flex items-center justify-between gap-3 rounded-md border px-3 py-2">
                  <span>
                    {t('rule', {
                      product: rule.decisionKey ?? t('anyProduct'),
                      branch: rule.branch ?? t('anyBranch'),
                      email: emailOf(rule.assigneeId),
                    })}
                  </span>
                  <Button
                    variant="ghost"
                    size="icon"
                    aria-label={t('remove', { email: emailOf(rule.assigneeId) })}
                    disabled={remove.isPending}
                    onClick={() => void removeRule(rule.id)}
                  >
                    <Trash2 aria-hidden />
                  </Button>
                </li>
              ))}
            </ul>
          ) : null}
          <fieldset className="grid gap-3 rounded-md border p-3">
            <legend className="px-1 font-medium">{t('addTitle')}</legend>
            <div className="grid gap-3 sm:grid-cols-3">
              <div className="grid gap-1">
                <Label htmlFor="rule-product">{t('product')}</Label>
                <Select value={product} onValueChange={setProduct}>
                  <SelectTrigger id="rule-product" className="w-full">
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent>
                    <SelectItem value={ANY}>{t('anyProduct')}</SelectItem>
                    {keys.map((key) => (
                      <SelectItem key={key} value={key}>
                        {key}
                      </SelectItem>
                    ))}
                  </SelectContent>
                </Select>
              </div>
              <div className="grid gap-1">
                <Label htmlFor="rule-branch">{t('branch')}</Label>
                <Input
                  id="rule-branch"
                  value={branch}
                  maxLength={200}
                  placeholder={t('anyBranch')}
                  onChange={(event) => setBranch(event.target.value)}
                />
              </div>
              <div className="grid gap-1">
                <Label htmlFor="rule-assignee">{t('assignee')}</Label>
                <Select value={assignee} onValueChange={setAssignee}>
                  <SelectTrigger id="rule-assignee" className="w-full">
                    <SelectValue placeholder={t('chooseMember')} />
                  </SelectTrigger>
                  <SelectContent>
                    {people.map((member) => (
                      <SelectItem key={member.userId} value={member.userId}>
                        {member.email}
                      </SelectItem>
                    ))}
                  </SelectContent>
                </Select>
              </div>
            </div>
            <p className="text-xs text-muted-foreground">{t('specific')}</p>
            <div>
              <Button onClick={() => void submit()} disabled={!assignee || add.isPending}>
                {t('add')}
              </Button>
            </div>
          </fieldset>
        </div>
        <DialogFooter>
          <Button variant="outline" onClick={onClose}>
            {common('close')}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
