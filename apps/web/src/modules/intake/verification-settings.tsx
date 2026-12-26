'use client';

import { Plus, Settings2, Trash2 } from 'lucide-react';
import { useTranslations } from 'next-intl';
import { useState } from 'react';
import { toast } from 'sonner';

import type { ActionError } from '@/components/shared/api';
import { ErrorAlert } from '@/components/shared/error-alert';
import { Button } from '@/components/ui/button';
import { Checkbox } from '@/components/ui/checkbox';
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
import type { Project } from '@/modules/project';

import type { ChecklistItem, VerificationSettings } from './schema';
import { useSaveVerificationSettings, useVerificationSettings } from './useIntake';

const NONE = '__none__';

/** Owners set how each product's requests are verified at the branch (DNK-82). */
export function VerificationSettingsButton({ project }: { project: Project }) {
  const t = useTranslations('verification');
  const [open, setOpen] = useState(false);
  if (project.role !== 'owner') return null;
  return (
    <>
      <Button variant="outline" onClick={() => setOpen(true)}>
        <Settings2 aria-hidden />
        {t('settings')}
      </Button>
      {open ? <SettingsDialog project={project} onClose={() => setOpen(false)} /> : null}
    </>
  );
}

function SettingsDialog({ project, onClose }: { project: Project; onClose: () => void }) {
  const t = useTranslations('verification');
  const common = useTranslations('common');
  const decisions = useDecisionList(project.id).data;
  const saved = useVerificationSettings(project.id).data;
  const save = useSaveVerificationSettings(project.id);
  const keys = decisions?.ok ? decisions.data.map((decision) => decision.key).sort() : [];
  const [product, setProduct] = useState('');
  const [form, setForm] = useState<VerificationSettings | null>(null);
  const [error, setError] = useState<ActionError | null>(null);

  const choose = (key: string) => {
    setProduct(key);
    setError(null);
    const existing = saved?.ok ? saved.data.find((settings) => settings.decisionKey === key) : undefined;
    setForm(
      existing ?? {
        decisionKey: key,
        checklist: [],
        gapPercent: 10,
        secondPerson: false,
        lookupDecision: null,
        screeningDecision: null,
      },
    );
  };

  const update = (change: Partial<VerificationSettings>) =>
    setForm((current) => (current ? { ...current, ...change } : current));
  const updateItem = (index: number, change: Partial<ChecklistItem>) =>
    update({ checklist: form?.checklist.map((item, i) => (i === index ? { ...item, ...change } : item)) ?? [] });

  const submit = async () => {
    if (!form) return;
    const result = await save.mutateAsync({
      decisionKey: form.decisionKey,
      checklist: form.checklist,
      gapPercent: form.gapPercent,
      secondPerson: form.secondPerson,
      lookupDecision: form.lookupDecision ?? null,
      screeningDecision: form.screeningDecision ?? null,
    });
    if (!result.ok) {
      setError(result.error);
      return;
    }
    toast.success(t('settingsSaved'));
    onClose();
  };

  const decisionSelect = (
    id: string,
    label: string,
    value: string | null | undefined,
    onChange: (v: string | null) => void,
  ) => (
    <div className="grid gap-1">
      <Label htmlFor={id}>{label}</Label>
      <Select value={value ?? NONE} onValueChange={(next) => onChange(next === NONE ? null : next)}>
        <SelectTrigger id={id} className="w-full">
          <SelectValue />
        </SelectTrigger>
        <SelectContent>
          <SelectItem value={NONE}>{t('none')}</SelectItem>
          {keys.map((key) => (
            <SelectItem key={key} value={key}>
              {key}
            </SelectItem>
          ))}
        </SelectContent>
      </Select>
    </div>
  );

  return (
    <Dialog open onOpenChange={(open) => (open ? null : onClose())}>
      <DialogContent className="max-h-[90vh] overflow-y-auto sm:max-w-2xl">
        <DialogHeader>
          <DialogTitle>{t('settings')}</DialogTitle>
          <DialogDescription>{t('settingsDescription')}</DialogDescription>
        </DialogHeader>
        {error ? <ErrorAlert error={error} /> : null}
        <div className="grid gap-4 text-sm">
          <div className="grid gap-1">
            <Label htmlFor="verification-product">{t('product')}</Label>
            <Select value={product} onValueChange={choose}>
              <SelectTrigger id="verification-product" className="w-full">
                <SelectValue placeholder={t('productNew')} />
              </SelectTrigger>
              <SelectContent>
                {keys.map((key) => (
                  <SelectItem key={key} value={key}>
                    {key}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          </div>
          {form ? (
            <>
              <div className="grid gap-4 sm:grid-cols-2">
                {decisionSelect('verification-lookup', t('lookupDecision'), form.lookupDecision, (v) =>
                  update({ lookupDecision: v }),
                )}
                {decisionSelect('verification-screening', t('screeningDecision'), form.screeningDecision, (v) =>
                  update({ screeningDecision: v }),
                )}
                <div className="grid gap-1">
                  <Label htmlFor="verification-gap">{t('gapPercent')}</Label>
                  <Input
                    id="verification-gap"
                    type="number"
                    min={0}
                    max={1000}
                    value={form.gapPercent}
                    onChange={(event) => update({ gapPercent: Number(event.target.value) })}
                  />
                </div>
                <div className="flex items-center gap-2 self-end pb-2">
                  <Checkbox
                    id="verification-second"
                    checked={form.secondPerson}
                    onCheckedChange={(checked) => update({ secondPerson: checked === true })}
                  />
                  <Label htmlFor="verification-second" className="font-normal">
                    {t('secondPerson')}
                  </Label>
                </div>
              </div>
              <fieldset className="grid gap-2">
                <legend className="mb-2 font-medium">{t('checklist')}</legend>
                {form.checklist.map((item, index) => (
                  <div key={index} className="grid gap-2 rounded-md border p-2 sm:grid-cols-[8rem_1fr_auto]">
                    <Input
                      aria-label={t('documentKey')}
                      placeholder={t('documentKey')}
                      value={item.key}
                      maxLength={120}
                      onChange={(event) => updateItem(index, { key: event.target.value })}
                    />
                    <Input
                      aria-label={t('documentLabel')}
                      placeholder={t('documentLabel')}
                      value={item.label}
                      maxLength={120}
                      onChange={(event) => updateItem(index, { label: event.target.value })}
                    />
                    <Button
                      type="button"
                      variant="ghost"
                      size="icon"
                      aria-label={t('removeDocument', { document: item.label || item.key })}
                      onClick={() => update({ checklist: form.checklist.filter((_, i) => i !== index) })}
                    >
                      <Trash2 aria-hidden />
                    </Button>
                    <div className="flex flex-wrap gap-4 sm:col-span-3">
                      <span className="flex items-center gap-2">
                        <Checkbox
                          id={`required-${index}`}
                          checked={item.required ?? false}
                          onCheckedChange={(checked) => updateItem(index, { required: checked === true })}
                        />
                        <Label htmlFor={`required-${index}`} className="font-normal">
                          {t('documentRequired')}
                        </Label>
                      </span>
                      <span className="flex items-center gap-2">
                        <Checkbox
                          id={`expires-${index}`}
                          checked={item.expires ?? false}
                          onCheckedChange={(checked) => updateItem(index, { expires: checked === true })}
                        />
                        <Label htmlFor={`expires-${index}`} className="font-normal">
                          {t('documentExpires')}
                        </Label>
                      </span>
                    </div>
                  </div>
                ))}
                <Button
                  type="button"
                  variant="outline"
                  size="sm"
                  className="w-fit"
                  disabled={form.checklist.length >= 30}
                  onClick={() =>
                    update({ checklist: [...form.checklist, { key: '', label: '', required: true, expires: false }] })
                  }
                >
                  <Plus aria-hidden />
                  {t('addDocument')}
                </Button>
              </fieldset>
            </>
          ) : null}
        </div>
        <DialogFooter>
          <Button variant="outline" onClick={onClose}>
            {common('cancel')}
          </Button>
          <Button disabled={!form || save.isPending} onClick={() => void submit()}>
            {t('saveSettings')}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
