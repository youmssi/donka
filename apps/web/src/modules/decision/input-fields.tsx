'use client';

import { ListChecks, Pencil, Plus, ShieldAlert, Trash2 } from 'lucide-react';
import { useTranslations } from 'next-intl';
import { useId, useMemo, useState } from 'react';
import { z } from 'zod';

import { useAppForm, withForm } from '@/components/shared/form';
import { Alert, AlertDescription } from '@/components/ui/alert';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/components/ui/empty';
import { FieldGroup, FieldLabel } from '@/components/ui/field';
import { Sheet, SheetContent, SheetDescription, SheetHeader, SheetTitle, SheetTrigger } from '@/components/ui/sheet';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs';
import { Textarea } from '@/components/ui/textarea';

import {
  contractText,
  dependentsOf,
  emptyField,
  FIELD_TYPES,
  fieldsToSchema,
  hasInputNode,
  isValidPath,
  parseValues,
  readCatalogue,
  readInputSchema,
  readPresentation,
  renameInSteps,
  schemaText,
  schemaToFields,
  STRING_FORMATS,
  writeCatalogue,
  writeInputSchema,
  writePresentation,
  type Catalogue,
  type InputField,
} from './contract';
import { PresentationForm } from './form-presentation';
import { parseObject } from './schema';

interface InputFieldsProps {
  graph: unknown;
  onChange: (graph: unknown) => void;
  editable: boolean;
  open: boolean;
  onOpenChange: (open: boolean) => void;
}

/**
 * The decision's input contract (DNK-37): the fields a request must carry, edited as a table
 * or as JSON Schema. Both write the schema on the graph's input node, saved with the draft.
 */
export function InputFieldsSheet({ graph, onChange, editable, open, onOpenChange }: InputFieldsProps) {
  const t = useTranslations('inputFields');
  const schema = readInputSchema(graph);
  const fields = schema === undefined ? null : schemaToFields(schema);
  // The contract lives on the Request node: without one there is nowhere to keep it.
  const canEdit = editable && hasInputNode(graph);
  const [editing, setEditing] = useState<{ index: number | null; field: InputField } | null>(null);

  function writeFields(next: InputField[], previous = schema ?? null) {
    onChange(writeInputSchema(graph, contractText(fieldsToSchema(next, previous))));
  }

  return (
    <Sheet open={open} onOpenChange={onOpenChange}>
      <SheetTrigger asChild>
        <Button variant="outline" size="sm">
          <ListChecks aria-hidden />
          {t('open')}
          {fields && fields.length > 0 ? <Badge variant="secondary">{fields.length}</Badge> : null}
        </Button>
      </SheetTrigger>
      <SheetContent className="w-full gap-0 sm:max-w-4xl">
        <SheetHeader>
          <SheetTitle>{t('title')}</SheetTitle>
          <SheetDescription>{t('description')}</SheetDescription>
        </SheetHeader>
        <Tabs defaultValue="fields" className="min-h-0 flex-1 gap-3 overflow-y-auto px-4 pb-4">
          <TabsList>
            <TabsTrigger value="fields">{t('fieldsTab')}</TabsTrigger>
            <TabsTrigger value="form">{t('formTab')}</TabsTrigger>
            <TabsTrigger value="portal">{t('portalTab')}</TabsTrigger>
            <TabsTrigger value="json">{t('jsonTab')}</TabsTrigger>
          </TabsList>
          <TabsContent value="fields" className="grid gap-3">
            {editable && !hasInputNode(graph) ? (
              <Alert>
                <ShieldAlert aria-hidden />
                <AlertDescription>{t('noInputNode')}</AlertDescription>
              </Alert>
            ) : null}
            {fields === null ? (
              <Alert>
                <ShieldAlert aria-hidden />
                <AlertDescription>{schema === undefined ? t('unreadable') : t('jsonOnly')}</AlertDescription>
              </Alert>
            ) : (
              <FieldsTable
                fields={fields}
                editable={canEdit}
                onEdit={(index) => setEditing({ index, field: fields[index] ?? emptyField() })}
                onRemove={(index) => writeFields(fields.filter((_, i) => i !== index))}
              />
            )}
            {canEdit && fields !== null ? (
              <div>
                <Button size="sm" onClick={() => setEditing({ index: null, field: emptyField() })}>
                  <Plus aria-hidden />
                  {t('add')}
                </Button>
              </div>
            ) : null}
          </TabsContent>
          <TabsContent value="form">
            {fields === null ? (
              <Alert>
                <ShieldAlert aria-hidden />
                <AlertDescription>{schema === undefined ? t('unreadable') : t('jsonOnly')}</AlertDescription>
              </Alert>
            ) : (
              <PresentationForm
                // A new form when the fields or the presentation change elsewhere.
                key={JSON.stringify([fields, readPresentation(schema, fields)])}
                fields={fields}
                initial={readPresentation(schema, fields)}
                editable={canEdit}
                onSave={(presentation) =>
                  onChange(writeInputSchema(graph, contractText(writePresentation(schema ?? null, presentation))))
                }
              />
            )}
          </TabsContent>
          <TabsContent value="portal">
            <CatalogueForm
              // A new form when the entry changes elsewhere (the JSON tab, another draft).
              key={JSON.stringify(schema === undefined ? null : readCatalogue(schema))}
              initial={schema === undefined ? null : readCatalogue(schema)}
              editable={canEdit && schema !== undefined}
              onSave={(catalogue) =>
                onChange(writeInputSchema(graph, contractText(writeCatalogue(schema ?? null, catalogue))))
              }
            />
          </TabsContent>
          <TabsContent value="json">
            <JsonEditor
              // A new text when the table changes the schema.
              key={JSON.stringify(schema ?? null)}
              initial={schema === undefined ? currentText(graph) : schemaText(schema)}
              editable={canEdit}
              onApply={(text) => onChange(writeInputSchema(graph, text))}
            />
          </TabsContent>
        </Tabs>
        {editing && fields ? (
          <FieldDialog
            initial={editing.field}
            taken={fields.filter((_, i) => i !== editing.index).map((f) => f.path)}
            // A question can depend only on one asked before it, which also rules out loops.
            earlier={editing.index === null ? fields : fields.slice(0, editing.index)}
            onCancel={() => setEditing(null)}
            onSave={(field) => {
              const renamed = (f: InputField) =>
                f.when?.field === editing.field.path && editing.index !== null
                  ? { ...f, when: { ...f.when, field: field.path } }
                  : f;
              const next =
                editing.index === null
                  ? [...fields, field]
                  : fields.map((f, i) => (i === editing.index ? field : renamed(f)));
              // A renamed question stays on its step.
              writeFields(next, renameInSteps(schema ?? null, editing.field.path, field.path));
              setEditing(null);
            }}
          />
        ) : null}
      </SheetContent>
    </Sheet>
  );
}

/** The schema text as stored, for a schema that does not parse. */
function currentText(graph: unknown): string {
  if (typeof graph !== 'object' || graph === null || !('nodes' in graph) || !Array.isArray(graph.nodes)) return '';
  const input = (graph.nodes as { type?: string; content?: { schema?: unknown } }[]).find(
    (n) => n.type === 'inputNode',
  );
  return typeof input?.content?.schema === 'string' ? input.content.schema : '';
}

function FieldsTable({
  fields,
  editable,
  onEdit,
  onRemove,
}: {
  fields: InputField[];
  editable: boolean;
  onEdit: (index: number) => void;
  onRemove: (index: number) => void;
}) {
  const t = useTranslations('inputFields');
  if (fields.length === 0) {
    return (
      <Empty className="border border-dashed">
        <EmptyHeader>
          <EmptyMedia variant="icon">
            <ListChecks />
          </EmptyMedia>
          <EmptyTitle>{t('emptyTitle')}</EmptyTitle>
          <EmptyDescription>{t('emptyDescription')}</EmptyDescription>
        </EmptyHeader>
      </Empty>
    );
  }
  return (
    <div className="overflow-x-auto rounded-md border">
      <Table>
        <TableHeader>
          <TableRow>
            <TableHead>{t('field')}</TableHead>
            <TableHead className="hidden sm:table-cell">{t('type')}</TableHead>
            <TableHead>{t('rules')}</TableHead>
            <TableHead className="hidden sm:table-cell">{t('label')}</TableHead>
            {editable ? <TableHead className="w-0" /> : null}
          </TableRow>
        </TableHeader>
        <TableBody>
          {fields.map((field, index) => (
            <TableRow key={field.path}>
              <TableCell className="font-mono text-xs [overflow-wrap:anywhere] whitespace-normal sm:[overflow-wrap:normal] sm:whitespace-nowrap">
                {field.path}
                <span className="block font-sans text-sm sm:hidden">{t(`types.${field.type}`)}</span>
                <div className="mt-1 flex flex-wrap gap-1 font-sans">
                  {field.required ? <Badge variant="outline">{t('required')}</Badge> : null}
                  {field.when ? <Badge variant="outline">{t('conditional')}</Badge> : null}
                  {field.identifier ? <Badge variant="secondary">{t('identifier')}</Badge> : null}
                  {field.pii && !field.identifier ? <Badge variant="secondary">{t('pii')}</Badge> : null}
                  {field.protected ? <Badge variant="destructive">{t('protected')}</Badge> : null}
                </div>
              </TableCell>
              <TableCell className="hidden sm:table-cell">{t(`types.${field.type}`)}</TableCell>
              <TableCell className="min-w-28 text-sm whitespace-normal text-muted-foreground sm:min-w-40">
                <RulesSummary field={field} />
              </TableCell>
              <TableCell className="hidden min-w-36 text-sm whitespace-normal sm:table-cell">
                {field.label.en || field.label.fr ? (
                  <>
                    <span>{field.label.en}</span>
                    {field.label.fr ? <span className="block text-muted-foreground">{field.label.fr}</span> : null}
                  </>
                ) : (
                  <span className="text-muted-foreground">—</span>
                )}
              </TableCell>
              {editable ? (
                <TableCell>
                  <div className="flex flex-col gap-1 sm:flex-row">
                    <Button
                      variant="ghost"
                      size="icon"
                      onClick={() => onEdit(index)}
                      aria-label={t('edit', { path: field.path })}
                    >
                      <Pencil aria-hidden />
                    </Button>
                    <Button
                      variant="ghost"
                      size="icon"
                      onClick={() => onRemove(index)}
                      // A question others depend on stays until their condition changes.
                      disabled={dependentsOf(fields, field.path).length > 0}
                      title={
                        dependentsOf(fields, field.path).length > 0
                          ? t('removeDependents', {
                              fields: dependentsOf(fields, field.path)
                                .map((f) => f.path)
                                .join(', '),
                            })
                          : undefined
                      }
                      aria-label={t('remove', { path: field.path })}
                    >
                      <Trash2 aria-hidden />
                    </Button>
                  </div>
                </TableCell>
              ) : null}
            </TableRow>
          ))}
        </TableBody>
      </Table>
    </div>
  );
}

/** Limits, allowed values and format in a few words. */
function RulesSummary({ field }: { field: InputField }) {
  const t = useTranslations('inputFields');
  const parts: string[] = [];
  const range = (min?: number, max?: number) =>
    min !== undefined && max !== undefined
      ? t('between', { min, max })
      : min !== undefined
        ? t('atLeast', { min })
        : max !== undefined
          ? t('atMost', { max })
          : null;
  const numbers = range(field.minimum, field.maximum);
  const lengths = range(field.minLength, field.maxLength);
  if (numbers) parts.push(numbers);
  if (lengths) parts.push(t('characters', { range: lengths }));
  if (field.values.length > 0) parts.push(t('oneOf', { values: field.values.join(', ') }));
  if (field.format) parts.push(t(`formats.${field.format}`));
  if (field.when) parts.push(t('askedWhen', { field: field.when.field, values: field.when.values.join(', ') }));
  return parts.length > 0 ? parts.join(' · ') : <span>—</span>;
}

const optionalNumber = z.string().refine((text) => text.trim() === '' || Number.isFinite(Number(text)), 'number');

function fieldFormSchema(taken: string[], earlier: InputField[]) {
  return z
    .object({
      path: z
        .string()
        .trim()
        .min(1, 'required')
        .refine(isValidPath, 'fieldPathSegments')
        .refine((path) => !taken.includes(path), 'fieldPathTaken'),
      type: z.enum(FIELD_TYPES),
      required: z.boolean(),
      minimum: optionalNumber,
      maximum: optionalNumber,
      minLength: optionalNumber,
      maxLength: optionalNumber,
      values: z.string(),
      format: z.enum(STRING_FORMATS),
      labelEn: z.string(),
      labelFr: z.string(),
      helpEn: z.string(),
      helpFr: z.string(),
      pii: z.boolean(),
      identifier: z.boolean(),
      protected: z.boolean(),
      whenField: z.string(),
      whenValues: z.string(),
    })
    .superRefine((value, ctx) => {
      const decides = earlier.find((f) => f.path === value.whenField);
      if (decides && conditionValues(value.whenValues, decides) === null) {
        ctx.addIssue({ code: 'custom', path: ['whenValues'], message: 'conditionValues' });
      }
      if (parseValues(value.values, value.type) === null) {
        ctx.addIssue({ code: 'custom', path: ['values'], message: 'allowedValues' });
      }
      for (const [min, max] of [
        ['minimum', 'maximum'],
        ['minLength', 'maxLength'],
      ] as const) {
        const low = toNumber(value[min]);
        const high = toNumber(value[max]);
        if (low !== undefined && high !== undefined && low > high) {
          ctx.addIssue({ code: 'custom', path: [max], message: 'minAboveMax' });
        }
      }
    });
}

type FieldValues = z.infer<ReturnType<typeof fieldFormSchema>>;

/**
 * The answers typed for a condition, checked against the field that decides: `true` or `false`
 * for a yes/no field, numbers for a number field, and only its allowed values when it has some.
 * `null` when one does not fit or none is given.
 */
export function conditionValues(text: string, decides: InputField): (string | number | boolean)[] | null {
  const parts = text
    .split(',')
    .map((part) => part.trim())
    .filter((part) => part !== '');
  if (parts.length === 0) return null;
  if (decides.type === 'boolean') {
    return parts.every((part) => part === 'true' || part === 'false') ? parts.map((part) => part === 'true') : null;
  }
  const values = parseValues(text, decides.type);
  if (values === null) return null;
  const allowed = decides.values;
  return allowed.length === 0 || values.every((v) => allowed.includes(v)) ? values : null;
}

function toNumber(text: string): number | undefined {
  return text.trim() === '' ? undefined : Number(text);
}

function toValues(field: InputField): FieldValues {
  const text = (n?: number) => (n === undefined ? '' : String(n));
  return {
    path: field.path,
    type: field.type,
    required: field.required,
    minimum: text(field.minimum),
    maximum: text(field.maximum),
    minLength: text(field.minLength),
    maxLength: text(field.maxLength),
    values: field.values.join(', '),
    format: field.format,
    labelEn: field.label.en,
    labelFr: field.label.fr,
    helpEn: field.help.en,
    helpFr: field.help.fr,
    pii: field.pii,
    identifier: field.identifier,
    protected: field.protected,
    whenField: field.when?.field ?? '',
    whenValues: field.when?.values.join(', ') ?? '',
  };
}

function toField(value: FieldValues, earlier: InputField[]): InputField {
  const decides = earlier.find((f) => f.path === value.whenField);
  const values = decides ? conditionValues(value.whenValues, decides) : null;
  const numeric = value.type === 'number' || value.type === 'integer';
  const text = value.type === 'string';
  return {
    path: value.path.trim(),
    type: value.type,
    required: value.required,
    minimum: numeric ? toNumber(value.minimum) : undefined,
    maximum: numeric ? toNumber(value.maximum) : undefined,
    minLength: text ? toNumber(value.minLength) : undefined,
    maxLength: text ? toNumber(value.maxLength) : undefined,
    values: value.type === 'boolean' ? [] : (parseValues(value.values, value.type) ?? []),
    format: text ? value.format : '',
    label: { en: value.labelEn.trim(), fr: value.labelFr.trim() },
    help: { en: value.helpEn.trim(), fr: value.helpFr.trim() },
    pii: value.pii || value.identifier,
    identifier: value.identifier,
    protected: value.protected,
    ...(decides && values ? { when: { field: decides.path, values } } : {}),
  };
}

/** The rules that depend on the field's type: limits for numbers, lengths and format for text, allowed values. */
const TypeRules = withForm({
  defaultValues: toValues(emptyField()),
  render: function Render({ form }) {
    const t = useTranslations('inputFields');
    return (
      <form.Subscribe selector={(state) => state.values.type}>
        {(type) => (
          <>
            {type === 'number' || type === 'integer' ? (
              <div className="grid gap-4 sm:grid-cols-2">
                <form.AppField name="minimum">
                  {(field) => <field.TextField label={t('minimum')} inputMode="decimal" />}
                </form.AppField>
                <form.AppField name="maximum">
                  {(field) => <field.TextField label={t('maximum')} inputMode="decimal" />}
                </form.AppField>
              </div>
            ) : null}
            {type === 'string' ? (
              <div className="grid gap-4 sm:grid-cols-3">
                <form.AppField name="minLength">
                  {(field) => <field.TextField label={t('minLength')} inputMode="numeric" />}
                </form.AppField>
                <form.AppField name="maxLength">
                  {(field) => <field.TextField label={t('maxLength')} inputMode="numeric" />}
                </form.AppField>
                <form.AppField name="format">
                  {(field) => (
                    <field.SelectField
                      label={t('format')}
                      emptyValue="none"
                      options={[
                        { value: 'none', label: t('formats.none') },
                        { value: 'date', label: t('formats.date') },
                        { value: 'email', label: t('formats.email') },
                      ]}
                    />
                  )}
                </form.AppField>
              </div>
            ) : null}
            {type !== 'boolean' ? (
              <form.AppField name="values">
                {(field) => (
                  <field.TextField
                    label={t('values')}
                    hint={t('valuesHint')}
                    placeholder={type === 'string' ? 'public, private' : '12, 24, 36'}
                  />
                )}
              </form.AppField>
            ) : null}
          </>
        )}
      </form.Subscribe>
    );
  },
});

function FieldDialog({
  initial,
  taken,
  earlier,
  onCancel,
  onSave,
}: {
  initial: InputField;
  taken: string[];
  earlier: InputField[];
  onCancel: () => void;
  onSave: (field: InputField) => void;
}) {
  const t = useTranslations('inputFields');
  const common = useTranslations('common');
  const schema = useMemo(() => fieldFormSchema(taken, earlier), [taken, earlier]);
  const form = useAppForm({
    defaultValues: toValues(initial),
    validators: { onChange: schema, onSubmit: schema },
    onSubmit: ({ value }) => onSave(toField(value, earlier)),
  });

  return (
    <Dialog open onOpenChange={(open) => (open ? null : onCancel())}>
      <DialogContent className="max-h-[90dvh] overflow-y-auto sm:max-w-2xl">
        <DialogHeader>
          <DialogTitle>{initial.path ? t('editTitle', { path: initial.path }) : t('addTitle')}</DialogTitle>
          <DialogDescription>{t('dialogDescription')}</DialogDescription>
        </DialogHeader>
        <form.AppForm>
          <form.Form className="grid gap-4">
            <FieldGroup className="gap-4">
              <div className="grid gap-4 sm:grid-cols-[2fr_1fr]">
                <form.AppField name="path">
                  {(field) => (
                    <field.TextField
                      label={t('field')}
                      hint={t('pathHint')}
                      placeholder="customer.age"
                      className="font-mono"
                      autoFocus
                      required
                    />
                  )}
                </form.AppField>
                <form.AppField name="type">
                  {(field) => (
                    <field.SelectField
                      label={t('type')}
                      options={FIELD_TYPES.map((type) => ({ value: type, label: t(`types.${type}`) }))}
                    />
                  )}
                </form.AppField>
              </div>
              <div className="flex flex-wrap gap-6">
                <form.Subscribe selector={(state) => state.values.whenField}>
                  {(whenField) => (
                    <form.AppField name="required">
                      {(field) => (
                        // A conditional question is required whenever it is asked.
                        <field.CheckboxField
                          label={t('required')}
                          className="w-auto gap-2"
                          labelClassName="font-normal"
                          disabled={whenField !== ''}
                        />
                      )}
                    </form.AppField>
                  )}
                </form.Subscribe>
                <form.AppField name="pii">
                  {(field) => (
                    <field.CheckboxField label={t('piiLong')} className="w-auto gap-2" labelClassName="font-normal" />
                  )}
                </form.AppField>
                <form.AppField name="identifier">
                  {(field) => (
                    <field.CheckboxField
                      label={t('identifierLong')}
                      className="w-auto gap-2"
                      labelClassName="font-normal"
                    />
                  )}
                </form.AppField>
                <form.AppField name="protected">
                  {(field) => (
                    <field.CheckboxField
                      label={t('protectedLong')}
                      className="w-auto gap-2"
                      labelClassName="font-normal"
                    />
                  )}
                </form.AppField>
              </div>
              <TypeRules form={form} />
              {earlier.length > 0 ? (
                <div className="grid gap-4 sm:grid-cols-2">
                  <form.AppField name="whenField">
                    {(field) => (
                      <field.SelectField
                        label={t('askWhen')}
                        hint={t('askWhenHint')}
                        emptyValue="__always"
                        options={[
                          { value: '__always', label: t('always') },
                          ...earlier.map((f) => ({ value: f.path, label: f.path })),
                        ]}
                      />
                    )}
                  </form.AppField>
                  <form.Subscribe selector={(state) => state.values.whenField}>
                    {(whenField) => {
                      const decides = earlier.find((f) => f.path === whenField);
                      return decides ? (
                        <form.AppField name="whenValues">
                          {(field) => (
                            <field.TextField
                              label={t('whenValues')}
                              hint={
                                decides.type === 'boolean'
                                  ? t('whenValuesBoolean')
                                  : decides.values.length > 0
                                    ? t('whenValuesOneOf', { values: decides.values.join(', ') })
                                    : t('whenValuesHint')
                              }
                            />
                          )}
                        </form.AppField>
                      ) : null;
                    }}
                  </form.Subscribe>
                </div>
              ) : null}
              <div className="grid gap-4 sm:grid-cols-2">
                <form.AppField name="labelEn">{(field) => <field.TextField label={t('labelEn')} />}</form.AppField>
                <form.AppField name="labelFr">{(field) => <field.TextField label={t('labelFr')} />}</form.AppField>
                <form.AppField name="helpEn">{(field) => <field.TextField label={t('helpEn')} />}</form.AppField>
                <form.AppField name="helpFr">{(field) => <field.TextField label={t('helpFr')} />}</form.AppField>
              </div>
            </FieldGroup>
            <DialogFooter>
              <Button type="button" variant="outline" onClick={onCancel}>
                {common('cancel')}
              </Button>
              <Button type="submit">{t('saveField')}</Button>
            </DialogFooter>
          </form.Form>
        </form.AppForm>
      </DialogContent>
    </Dialog>
  );
}

/** The schema as JSON, for what the table cannot express (arrays, patterns, `anyOf`…). */
function JsonEditor({
  initial,
  editable,
  onApply,
}: {
  initial: string;
  editable: boolean;
  onApply: (text: string) => void;
}) {
  const t = useTranslations('inputFields');
  const validation = useTranslations('validation');
  const id = useId();
  const [text, setText] = useState(initial);
  const [invalid, setInvalid] = useState(false);
  return (
    <div className="grid gap-2">
      <FieldLabel htmlFor={id}>{t('jsonLabel')}</FieldLabel>
      <Textarea
        id={id}
        value={text}
        onChange={(event) => {
          setText(event.target.value);
          setInvalid(false);
        }}
        readOnly={!editable}
        rows={18}
        spellCheck={false}
        className="font-mono text-xs"
        aria-invalid={invalid || undefined}
        aria-describedby={`${id}-hint`}
      />
      <p id={`${id}-hint`} className="text-sm text-muted-foreground">
        {invalid ? <span className="text-destructive">{validation('jsonObject')}</span> : t('jsonHint')}
      </p>
      {editable ? (
        <div>
          <Button
            size="sm"
            disabled={text === initial}
            onClick={() => {
              if (text.trim() !== '' && parseObject(text) === null) {
                setInvalid(true);
                return;
              }
              onApply(text.trim());
            }}
          >
            {t('applyJson')}
          </Button>
        </div>
      ) : null}
    </div>
  );
}

const catalogueSchema = z
  .object({
    listed: z.boolean(),
    sectionEn: z.string(),
    sectionFr: z.string(),
    order: z.string(),
    summaryEn: z.string(),
    summaryFr: z.string(),
    minutes: z.string(),
  })
  .superRefine((value, ctx) => {
    if (!value.listed) return;
    for (const key of ['sectionEn', 'sectionFr'] as const) {
      if (value[key].trim() === '') ctx.addIssue({ code: 'custom', path: [key], message: 'required' });
    }
    if (value.order.trim() !== '' && !Number.isInteger(Number(value.order))) {
      ctx.addIssue({ code: 'custom', path: ['order'], message: 'wholeNumber' });
    }
    const minutes = Number(value.minutes);
    if (value.minutes.trim() !== '' && (!Number.isInteger(minutes) || minutes < 1)) {
      ctx.addIssue({ code: 'custom', path: ['minutes'], message: 'wholeNumber' });
    }
  });

type CatalogueValues = z.infer<typeof catalogueSchema>;

function catalogueValues(entry: Catalogue | null): CatalogueValues {
  return {
    listed: entry !== null,
    sectionEn: entry?.section.en ?? '',
    sectionFr: entry?.section.fr ?? '',
    order: entry ? String(entry.order) : '',
    summaryEn: entry?.summary.en ?? '',
    summaryFr: entry?.summary.fr ?? '',
    minutes: entry?.minutes === undefined ? '' : String(entry.minutes),
  };
}

function toCatalogue(value: CatalogueValues): Catalogue | null {
  if (!value.listed) return null;
  const minutes = toNumber(value.minutes);
  return {
    section: { en: value.sectionEn.trim(), fr: value.sectionFr.trim() },
    order: toNumber(value.order) ?? 0,
    summary: { en: value.summaryEn.trim(), fr: value.summaryFr.trim() },
    ...(minutes === undefined ? {} : { minutes }),
  };
}

/**
 * The decision's entry in the organisation's portal (DNK-103): whether Fieldkit lists it, under
 * which section and in which order, with a summary and how long it takes. Saved with the draft,
 * so it is published with the release and covered by its approval.
 */
function CatalogueForm({
  initial,
  editable,
  onSave,
}: {
  initial: Catalogue | null;
  editable: boolean;
  onSave: (catalogue: Catalogue | null) => void;
}) {
  const t = useTranslations('inputFields');
  const form = useAppForm({
    defaultValues: catalogueValues(initial),
    validators: { onChange: catalogueSchema, onSubmit: catalogueSchema },
    onSubmit: ({ value }) => onSave(toCatalogue(value)),
  });

  return (
    <form.AppForm>
      <form.Form className="grid gap-4">
        <p className="text-sm text-muted-foreground">{t('portalDescription')}</p>
        <fieldset disabled={!editable} className="grid gap-4">
          <FieldGroup className="gap-4">
            <form.AppField name="listed">
              {(field) => (
                <field.CheckboxField label={t('listed')} className="w-auto gap-2" labelClassName="font-normal" />
              )}
            </form.AppField>
            <form.Subscribe selector={(state) => state.values.listed}>
              {(listed) =>
                listed ? (
                  <>
                    <div className="grid gap-4 sm:grid-cols-2">
                      <form.AppField name="sectionEn">
                        {(field) => <field.TextField label={t('sectionEn')} placeholder="Individuals" required />}
                      </form.AppField>
                      <form.AppField name="sectionFr">
                        {(field) => <field.TextField label={t('sectionFr')} placeholder="Particuliers" required />}
                      </form.AppField>
                      <form.AppField name="summaryEn">
                        {(field) => <field.TextField label={t('summaryEn')} multiline rows={2} />}
                      </form.AppField>
                      <form.AppField name="summaryFr">
                        {(field) => <field.TextField label={t('summaryFr')} multiline rows={2} />}
                      </form.AppField>
                      <form.AppField name="order">
                        {(field) => <field.TextField label={t('order')} hint={t('orderHint')} inputMode="numeric" />}
                      </form.AppField>
                      <form.AppField name="minutes">
                        {(field) => (
                          <field.TextField label={t('minutes')} hint={t('minutesHint')} inputMode="numeric" />
                        )}
                      </form.AppField>
                    </div>
                  </>
                ) : null
              }
            </form.Subscribe>
          </FieldGroup>
        </fieldset>
        {editable ? (
          <div>
            <Button type="submit" size="sm">
              {t('saveCatalogue')}
            </Button>
          </div>
        ) : null}
      </form.Form>
    </form.AppForm>
  );
}
