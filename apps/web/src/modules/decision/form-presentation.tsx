'use client';

import { Plus, ShieldAlert, Trash2 } from 'lucide-react';
import { useTranslations } from 'next-intl';
import { z } from 'zod';

import { useAppForm } from '@/components/shared/form';
import { Alert, AlertDescription } from '@/components/ui/alert';
import { Button } from '@/components/ui/button';
import { FieldGroup, FieldLegend, FieldSet } from '@/components/ui/field';

import { isValidPath, OUTCOMES, type InputField, type Outcome, type Presentation } from './contract';

/** One labelled allowed value: a row of the answer labels. */
interface Choice {
  path: string;
  value: string;
}

function choicesOf(fields: InputField[]): Choice[] {
  return fields.flatMap((field) =>
    field.type === 'boolean' ? [] : field.values.map((value) => ({ path: field.path, value: String(value) })),
  );
}

const stepSchema = z.object({ titleEn: z.string(), titleFr: z.string() });
const resultSchema = z.object({
  value: z.string(),
  outcome: z.enum(OUTCOMES),
  textEn: z.string(),
  textFr: z.string(),
  documentsEn: z.string(),
  documentsFr: z.string(),
});

const presentationSchema = z
  .object({
    steps: z.array(stepSchema),
    /** The step of each field, in the field table's order: its index, or empty when not placed. */
    stepOf: z.array(z.string()),
    options: z.array(z.object({ en: z.string(), fr: z.string() })),
    resultField: z.string(),
    results: z.array(resultSchema),
  })
  .superRefine((value, ctx) => {
    value.steps.forEach((step, index) => {
      for (const key of ['titleEn', 'titleFr'] as const) {
        if (step[key].trim() === '') ctx.addIssue({ code: 'custom', path: ['steps', index, key], message: 'required' });
      }
      if (!value.stepOf.includes(String(index))) {
        ctx.addIssue({ code: 'custom', path: ['steps', index, 'titleEn'], message: 'stepEmpty' });
      }
    });
    const field = value.resultField.trim();
    if (field === '' && value.results.length === 0) return;
    if (!isValidPath(field)) ctx.addIssue({ code: 'custom', path: ['resultField'], message: 'fieldPath' });
    if (value.results.length === 0) ctx.addIssue({ code: 'custom', path: ['resultField'], message: 'resultValues' });
    const seen = new Set<string>();
    value.results.forEach((result, index) => {
      const key = result.value.trim();
      if (key === '') ctx.addIssue({ code: 'custom', path: ['results', index, 'value'], message: 'required' });
      else if (seen.has(key)) {
        ctx.addIssue({ code: 'custom', path: ['results', index, 'value'], message: 'resultValueTaken' });
      }
      seen.add(key);
      const en = lines(result.documentsEn);
      const fr = lines(result.documentsFr);
      if (en.length > 0 && fr.length > 0 && en.length !== fr.length) {
        ctx.addIssue({ code: 'custom', path: ['results', index, 'documentsFr'], message: 'documentLines' });
      }
    });
  });

type PresentationValues = z.infer<typeof presentationSchema>;

function lines(text: string): string[] {
  return text
    .split('\n')
    .map((line) => line.trim())
    .filter((line) => line !== '');
}

function toValues(presentation: Presentation, fields: InputField[]): PresentationValues {
  return {
    steps: presentation.steps.map((step) => ({ titleEn: step.title.en, titleFr: step.title.fr })),
    stepOf: fields.map((field) => {
      const index = presentation.steps.findIndex((step) => step.fields.includes(field.path));
      return index < 0 ? '' : String(index);
    }),
    options: choicesOf(fields).map(({ path, value }) => presentation.options[path]?.[value] ?? { en: '', fr: '' }),
    resultField: presentation.result?.field ?? '',
    results: (presentation.result?.values ?? []).map((entry) => ({
      value: entry.value,
      outcome: entry.outcome,
      textEn: entry.text.en,
      textFr: entry.text.fr,
      documentsEn: entry.documents.map((document) => document.en).join('\n'),
      documentsFr: entry.documents.map((document) => document.fr).join('\n'),
    })),
  };
}

function toPresentation(value: PresentationValues, fields: InputField[]): Presentation {
  const options: Presentation['options'] = {};
  choicesOf(fields).forEach(({ path, value: allowed }, index) => {
    const label = value.options[index] ?? { en: '', fr: '' };
    const trimmed = { en: label.en.trim(), fr: label.fr.trim() };
    if (trimmed.en || trimmed.fr) (options[path] ??= {})[allowed] = trimmed;
  });
  const field = value.resultField.trim();
  return {
    steps: value.steps.map((step, index) => ({
      title: { en: step.titleEn.trim(), fr: step.titleFr.trim() },
      fields: fields.filter((_, i) => value.stepOf[i] === String(index)).map((f) => f.path),
    })),
    options,
    result:
      field === '' && value.results.length === 0
        ? null
        : {
            field,
            values: value.results.map((result) => {
              const en = lines(result.documentsEn);
              const fr = lines(result.documentsFr);
              return {
                value: result.value.trim(),
                outcome: result.outcome,
                text: { en: result.textEn.trim(), fr: result.textFr.trim() },
                documents: Array.from({ length: Math.max(en.length, fr.length) }, (_, i) => ({
                  en: en[i] ?? '',
                  fr: fr[i] ?? '',
                })),
              };
            }),
          },
  };
}

/**
 * How Fieldkit presents the decision's form (DNK-93): its questions grouped into steps, a label
 * per allowed value and the wording of each result. Saved with the draft, so a rule change and its
 * form are published, approved and released together.
 */
export function PresentationForm({
  fields,
  initial,
  editable,
  onSave,
}: {
  fields: InputField[];
  initial: Presentation;
  editable: boolean;
  onSave: (presentation: Presentation) => void;
}) {
  const t = useTranslations('inputFields');
  const choices = choicesOf(fields);
  const form = useAppForm({
    defaultValues: toValues(initial, fields),
    validators: { onChange: presentationSchema, onSubmit: presentationSchema },
    onSubmit: ({ value }) => onSave(toPresentation(value, fields)),
  });

  if (fields.length === 0) {
    return (
      <Alert>
        <ShieldAlert aria-hidden />
        <AlertDescription>{t('presentationNoFields')}</AlertDescription>
      </Alert>
    );
  }

  /** Removes a step; the questions on it are no longer placed, later steps move up. */
  function removeStep(index: number) {
    form.setFieldValue(
      'stepOf',
      form.state.values.stepOf.map((step) => {
        if (step === '') return step;
        const n = Number(step);
        return n === index ? '' : n > index ? String(n - 1) : step;
      }),
    );
    void form.removeFieldValue('steps', index);
  }

  return (
    <form.AppForm>
      <form.Form className="grid gap-6">
        <p className="text-sm text-muted-foreground">{t('presentationDescription')}</p>
        <fieldset disabled={!editable} className="grid gap-6">
          <FieldSet>
            <FieldLegend>{t('steps')}</FieldLegend>
            <p className="text-sm text-muted-foreground">{t('stepsDescription')}</p>
            <form.Field name="steps" mode="array">
              {(steps) => (
                <FieldGroup className="gap-4">
                  {steps.state.value.map((_, index) => (
                    <div key={index} className="grid gap-4 rounded-md border p-3 sm:grid-cols-[1fr_1fr_auto]">
                      <form.AppField name={`steps[${index}].titleEn`}>
                        {(field) => <field.TextField label={t('stepTitleEn', { n: index + 1 })} required />}
                      </form.AppField>
                      <form.AppField name={`steps[${index}].titleFr`}>
                        {(field) => <field.TextField label={t('stepTitleFr', { n: index + 1 })} required />}
                      </form.AppField>
                      {editable ? (
                        <Button
                          type="button"
                          variant="ghost"
                          size="icon"
                          className="self-end"
                          onClick={() => removeStep(index)}
                          aria-label={t('removeStep', { n: index + 1 })}
                        >
                          <Trash2 aria-hidden />
                        </Button>
                      ) : null}
                    </div>
                  ))}
                  {editable ? (
                    <div>
                      <Button
                        type="button"
                        variant="outline"
                        size="sm"
                        onClick={() => steps.pushValue({ titleEn: '', titleFr: '' })}
                      >
                        <Plus aria-hidden />
                        {t('addStep')}
                      </Button>
                    </div>
                  ) : null}
                  {/* The array field renders when steps are added or removed; the titles are read as they change. */}
                  <form.Subscribe selector={(state) => state.values.steps}>
                    {(titles) =>
                      titles.length > 0 ? (
                        <div className="grid gap-4 sm:grid-cols-2">
                          {fields.map((field, index) => (
                            <form.AppField key={field.path} name={`stepOf[${index}]`}>
                              {(control) => (
                                <control.SelectField
                                  label={field.path}
                                  triggerClassName="w-full"
                                  emptyValue="__none"
                                  options={[
                                    { value: '__none', label: t('noStep') },
                                    ...titles.map((step, n) => ({
                                      value: String(n),
                                      label: step.titleEn || step.titleFr || t('stepNumber', { n: n + 1 }),
                                    })),
                                  ]}
                                />
                              )}
                            </form.AppField>
                          ))}
                        </div>
                      ) : null
                    }
                  </form.Subscribe>
                </FieldGroup>
              )}
            </form.Field>
          </FieldSet>

          {choices.length > 0 ? (
            <FieldSet>
              <FieldLegend>{t('answerLabels')}</FieldLegend>
              <p className="text-sm text-muted-foreground">{t('answerLabelsDescription')}</p>
              <FieldGroup className="gap-4">
                {choices.map((choice, index) => (
                  <div key={`${choice.path}=${choice.value}`} className="grid gap-4 sm:grid-cols-2">
                    <form.AppField name={`options[${index}].en`}>
                      {(field) => (
                        <field.TextField label={t('optionLabelEn', { path: choice.path, value: choice.value })} />
                      )}
                    </form.AppField>
                    <form.AppField name={`options[${index}].fr`}>
                      {(field) => (
                        <field.TextField label={t('optionLabelFr', { path: choice.path, value: choice.value })} />
                      )}
                    </form.AppField>
                  </div>
                ))}
              </FieldGroup>
            </FieldSet>
          ) : null}

          <FieldSet>
            <FieldLegend>{t('result')}</FieldLegend>
            <p className="text-sm text-muted-foreground">{t('resultDescription')}</p>
            <FieldGroup className="gap-4">
              <form.AppField name="resultField">
                {(field) => (
                  <field.TextField
                    label={t('resultField')}
                    hint={t('resultFieldHint')}
                    placeholder="decision.outcome"
                    className="font-mono"
                  />
                )}
              </form.AppField>
              <form.Field name="results" mode="array">
                {(results) => (
                  <>
                    {results.state.value.map((_, index) => (
                      <div key={index} className="grid gap-4 rounded-md border p-3">
                        <div className="grid gap-4 sm:grid-cols-[1fr_1fr_auto]">
                          <form.AppField name={`results[${index}].value`}>
                            {(field) => (
                              <field.TextField label={t('resultValue')} placeholder="approve" className="font-mono" />
                            )}
                          </form.AppField>
                          <form.AppField name={`results[${index}].outcome`}>
                            {(field) => (
                              <field.SelectField
                                label={t('outcome')}
                                triggerClassName="w-full"
                                options={OUTCOMES.map((outcome: Outcome) => ({
                                  value: outcome,
                                  label: t(`outcomes.${outcome}`),
                                }))}
                              />
                            )}
                          </form.AppField>
                          {editable ? (
                            <Button
                              type="button"
                              variant="ghost"
                              size="icon"
                              className="self-end"
                              onClick={() => void results.removeValue(index)}
                              aria-label={t('removeResult', { n: index + 1 })}
                            >
                              <Trash2 aria-hidden />
                            </Button>
                          ) : null}
                        </div>
                        <div className="grid gap-4 sm:grid-cols-2">
                          <form.AppField name={`results[${index}].textEn`}>
                            {(field) => <field.TextField label={t('resultTextEn')} multiline rows={2} />}
                          </form.AppField>
                          <form.AppField name={`results[${index}].textFr`}>
                            {(field) => <field.TextField label={t('resultTextFr')} multiline rows={2} />}
                          </form.AppField>
                          <form.AppField name={`results[${index}].documentsEn`}>
                            {(field) => (
                              <field.TextField label={t('documentsEn')} hint={t('documentsHint')} multiline rows={3} />
                            )}
                          </form.AppField>
                          <form.AppField name={`results[${index}].documentsFr`}>
                            {(field) => <field.TextField label={t('documentsFr')} multiline rows={3} />}
                          </form.AppField>
                        </div>
                      </div>
                    ))}
                    {editable ? (
                      <div>
                        <Button
                          type="button"
                          variant="outline"
                          size="sm"
                          onClick={() =>
                            results.pushValue({
                              value: '',
                              outcome: 'favourable',
                              textEn: '',
                              textFr: '',
                              documentsEn: '',
                              documentsFr: '',
                            })
                          }
                        >
                          <Plus aria-hidden />
                          {t('addResult')}
                        </Button>
                      </div>
                    ) : null}
                  </>
                )}
              </form.Field>
            </FieldGroup>
          </FieldSet>
        </fieldset>
        {editable ? (
          <div>
            <Button type="submit" size="sm">
              {t('savePresentation')}
            </Button>
          </div>
        ) : null}
      </form.Form>
    </form.AppForm>
  );
}
