/**
 * The input contract of a decision (DNK-37): the JSON Schema on its input node, as the engine
 * reads it (draft-07, stored as a JSON string). The table edits flat fields (`customer.age`);
 * these functions turn one into the other. Presentation hints live under `x-donka`.
 */

export const FIELD_TYPES = ['string', 'number', 'integer', 'boolean'] as const;
export type FieldType = (typeof FIELD_TYPES)[number];

export const STRING_FORMATS = ['', 'date', 'email'] as const;
export type StringFormat = (typeof STRING_FORMATS)[number];

export interface Texts {
  en: string;
  fr: string;
}

/** One request field as the table shows it. */
export interface InputField {
  /** Dotted path from the request's root (`customer.age`). */
  path: string;
  type: FieldType;
  required: boolean;
  minimum?: number;
  maximum?: number;
  minLength?: number;
  maxLength?: number;
  /** Allowed values; empty means any. */
  values: (string | number)[];
  format: StringFormat;
  label: Texts;
  help: Texts;
  /** Personal data: never sent to be explained, removed when a record is anonymised. */
  pii: boolean;
  /** Identifies the person (national ID, phone): their records are found by it. Always personal data. */
  identifier: boolean;
  /** Marked by the project owner for decision governance. */
  protected: boolean;
  /** Asked only when an earlier answer calls for it, and then required (DNK-102). */
  when?: Condition;
}

/** A field's condition: the answer at `field` is one of `values`. */
export interface Condition {
  /** Dotted path of the field whose answer decides. */
  field: string;
  values: (string | number | boolean)[];
}

type Json = Record<string, unknown>;

const SCHEMA_ID = 'http://json-schema.org/draft-07/schema#';
const HINTS = 'x-donka';
/** Keywords the table edits; any other one means the schema is edited as JSON only. */
const LEAF_KEYS = new Set([
  'type',
  'minimum',
  'maximum',
  'minLength',
  'maxLength',
  'enum',
  'format',
  'title',
  'description',
  HINTS,
]);
const OBJECT_KEYS = new Set(['type', 'properties', 'required', '$schema', 'title', 'description', HINTS]);
/** The root may also carry the conditions the table writes itself (`allOf` of `if`/`then`). */
const ROOT_KEYS = new Set([...OBJECT_KEYS, 'allOf']);

function isObject(value: unknown): value is Json {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

/** A path segment: what a decision table or expression can read without quoting. */
export const SEGMENT = /^[A-Za-z_][A-Za-z0-9_]*$/;

export function isValidPath(path: string): boolean {
  return path.split('.').every((segment) => SEGMENT.test(segment));
}

export function emptyField(path = ''): InputField {
  return {
    path,
    type: 'string',
    required: true,
    values: [],
    format: '',
    label: { en: '', fr: '' },
    help: { en: '', fr: '' },
    pii: false,
    identifier: false,
    protected: false,
  };
}

/** The input node of a graph, if any. */
function inputNode(graph: unknown): Json | undefined {
  if (!isObject(graph) || !Array.isArray(graph.nodes)) return undefined;
  return graph.nodes.find((node): node is Json => isObject(node) && node.type === 'inputNode');
}

/** The schema on the graph's input node: `null` when there is none, `undefined` when it does not parse. */
export function readInputSchema(graph: unknown): Json | null | undefined {
  const raw = inputNode(graph)?.content;
  const schema = isObject(raw) ? raw.schema : undefined;
  if (schema === undefined || schema === null || (typeof schema === 'string' && schema.trim() === '')) return null;
  if (isObject(schema)) return schema;
  if (typeof schema !== 'string') return undefined;
  try {
    const parsed: unknown = JSON.parse(schema);
    return isObject(parsed) ? parsed : undefined;
  } catch {
    return undefined;
  }
}

/** The graph with `schemaText` on its input node (the editor's storage: a JSON string). */
export function writeInputSchema(graph: unknown, schemaText: string): unknown {
  if (!isObject(graph) || !Array.isArray(graph.nodes)) return graph;
  return {
    ...graph,
    nodes: graph.nodes.map((node: unknown) =>
      isObject(node) && node.type === 'inputNode'
        ? { ...node, content: { ...(isObject(node.content) ? node.content : {}), schema: schemaText } }
        : node,
    ),
  };
}

export function hasInputNode(graph: unknown): boolean {
  return inputNode(graph) !== undefined;
}

function texts(value: unknown): Texts {
  return {
    en: isObject(value) && typeof value.en === 'string' ? value.en : '',
    fr: isObject(value) && typeof value.fr === 'string' ? value.fr : '',
  };
}

/**
 * The fields of a schema, in its order, or `null` when it uses something the table cannot
 * show faithfully (arrays, `anyOf`, a pattern…): it is then edited as JSON.
 */
export function schemaToFields(schema: Json | null): InputField[] | null {
  if (schema === null) return [];
  const fields: InputField[] = [];
  const walk = (node: Json, prefix: string, parentRequired: boolean): boolean => {
    const keys = prefix ? OBJECT_KEYS : ROOT_KEYS;
    if (Object.keys(node).some((key) => !keys.has(key))) return false;
    if (node.type !== 'object' || (node.properties !== undefined && !isObject(node.properties))) return false;
    const required = new Set(Array.isArray(node.required) ? node.required.filter((r) => typeof r === 'string') : []);
    for (const [name, property] of Object.entries(isObject(node.properties) ? node.properties : {})) {
      if (!isObject(property) || !SEGMENT.test(name)) return false;
      const path = prefix ? `${prefix}.${name}` : name;
      const isRequired = parentRequired && required.has(name);
      if (property.type === 'object') {
        if (!walk(property, path, isRequired)) return false;
        continue;
      }
      if (Object.keys(property).some((key) => !LEAF_KEYS.has(key))) return false;
      if (!FIELD_TYPES.includes(property.type as FieldType)) return false;
      const format = typeof property.format === 'string' ? property.format : '';
      if (!STRING_FORMATS.includes(format as StringFormat)) return false;
      const hints = isObject(property[HINTS]) ? property[HINTS] : {};
      const number = (key: string) => (typeof property[key] === 'number' ? (property[key] as number) : undefined);
      fields.push({
        path,
        type: property.type as FieldType,
        required: isRequired,
        minimum: number('minimum'),
        maximum: number('maximum'),
        minLength: number('minLength'),
        maxLength: number('maxLength'),
        values: Array.isArray(property.enum)
          ? property.enum.filter((v): v is string | number => typeof v === 'string' || typeof v === 'number')
          : [],
        format: format as StringFormat,
        label: texts(hints.label),
        help: texts(hints.help),
        pii: hints.pii === true || hints.identifier === true,
        identifier: hints.identifier === true,
        protected: hints.protected === true,
        ...(readCondition(hints.when) ?? {}),
      });
    }
    return true;
  };
  if (!walk(schema, '', true)) return null;
  // The conditions must be exactly the ones the table writes; anything else is edited as JSON.
  const expected = conditions(fields);
  const actual = schema.allOf;
  if (actual === undefined ? expected !== undefined : JSON.stringify(actual) !== JSON.stringify(expected)) return null;
  return fields;
}

function readCondition(value: unknown): { when: Condition } | undefined {
  if (!isObject(value) || typeof value.field !== 'string' || !isValidPath(value.field)) return undefined;
  const isValue = (v: unknown): v is string | number | boolean =>
    typeof v === 'string' || typeof v === 'number' || typeof v === 'boolean';
  if (isValue(value.equals)) return { when: { field: value.field, values: [value.equals] } };
  if (Array.isArray(value.in) && value.in.length > 0 && value.in.every(isValue)) {
    return { when: { field: value.field, values: value.in } };
  }
  return undefined;
}

/** The hint for a condition: `equals` for one value, `in` for several. */
function writeCondition(condition: Condition): Json {
  return condition.values.length === 1
    ? { field: condition.field, equals: condition.values[0] }
    : { field: condition.field, in: condition.values };
}

/** A schema that holds `inner` at `path`, every object on the way required. */
function nested(path: string[], inner: () => Json): Json {
  const [name = '', ...rest] = path;
  return {
    required: [name],
    properties: { [name]: rest.length === 0 ? inner() : nested(rest, inner) },
  };
}

/**
 * The draft-07 rules that make each conditional field required when its condition holds, so the
 * engine and the Runtime refuse what the form would: `if` the answer is one of the values, `then`
 * the field is there. `undefined` when no field has a condition.
 */
function conditions(fields: InputField[]): Json[] | undefined {
  const blocks = fields.flatMap((field) => {
    if (!field.when) return [];
    const { values } = field.when;
    const match: Json = values.length === 1 ? { const: values[0] } : { enum: values };
    const segments = field.path.split('.');
    const parent = segments.slice(0, -1);
    const last = segments[segments.length - 1];
    return [
      {
        if: nested(field.when.field.split('.'), () => match),
        then: parent.length === 0 ? { required: [last] } : nested(parent, () => ({ required: [last] })),
      },
    ];
  });
  return blocks.length > 0 ? blocks : undefined;
}

/** Fields whose condition reads `path`: they cannot stay once it is removed or renamed. */
export function dependentsOf(fields: InputField[], path: string): InputField[] {
  return fields.filter((field) => field.when?.field === path);
}

/** The hints the table edits on a field; every other hint (widget, labels of allowed values…) is kept. */
const TABLE_HINTS = new Set(['label', 'help', 'pii', 'identifier', 'protected', 'when']);

/** The node at a dotted path of a schema, if it is there. */
function nodeAt(schema: Json | null | undefined, path: string[]): Json | undefined {
  let node: unknown = schema;
  for (const segment of path) {
    if (!isObject(node) || !isObject(node.properties)) return undefined;
    node = node.properties[segment];
  }
  return isObject(node) ? node : undefined;
}

/** What the table does not edit on an object (its title, description and hints), copied from before. */
function kept(previous: Json | undefined): Json {
  const out: Json = {};
  for (const key of ['title', 'description', HINTS]) {
    if (previous?.[key] !== undefined) out[key] = previous[key];
  }
  return out;
}

/**
 * The schema for `fields`: objects for dotted paths, `required` where every field below is.
 * What the table does not edit (the form's hints such as its catalogue entry, a group's label,
 * a field's option labels) is kept from `previous`.
 */
export function fieldsToSchema(fields: InputField[], previous: Json | null = null): Json {
  const root: Json = { $schema: SCHEMA_ID, ...kept(previous ?? undefined), type: 'object', properties: {} };
  for (const field of fields) {
    const segments = field.path.split('.');
    let node = root;
    segments.forEach((segment, index) => {
      const properties = node.properties as Json;
      const last = index === segments.length - 1;
      const required = last
        ? isRequired(field)
        : fields.some((f) => f.path.startsWith(`${segments.slice(0, index + 1).join('.')}.`) && isRequired(f));
      if (required) {
        const list = (node.required as string[] | undefined) ?? [];
        if (!list.includes(segment)) node.required = [...list, segment];
      }
      const before = nodeAt(previous, segments.slice(0, index + 1));
      if (last) {
        properties[segment] = leaf(field, before);
      } else {
        properties[segment] ??= { ...kept(before), type: 'object', properties: {} };
        node = properties[segment] as Json;
      }
    });
  }
  const rules = conditions(fields);
  if (rules) root.allOf = rules;
  // A step naming a field that is gone would stop Fieldkit from reading the form.
  const form = formHints(root);
  if (Array.isArray(form.steps)) {
    const known = new Set(fields.map((field) => field.path));
    const steps = form.steps
      .map((step: unknown) =>
        isObject(step) && Array.isArray(step.fields)
          ? { ...step, fields: step.fields.filter((path: unknown) => typeof path === 'string' && known.has(path)) }
          : step,
      )
      .filter((step: unknown) => !isObject(step) || !Array.isArray(step.fields) || step.fields.length > 0);
    const rest: Json = { ...form };
    if (steps.length > 0) rest.steps = steps;
    else delete rest.steps;
    setForm(root, rest);
  }
  return root;
}

/** A conditional field is required only when its condition holds, never always. */
function isRequired(field: InputField): boolean {
  return field.required && !field.when;
}

function leaf(field: InputField, previous?: Json): Json {
  const schema: Json = { type: field.type };
  if (typeof previous?.title === 'string') schema.title = previous.title;
  if (typeof previous?.description === 'string') schema.description = previous.description;
  const numeric = field.type === 'number' || field.type === 'integer';
  if (numeric && field.minimum !== undefined) schema.minimum = field.minimum;
  if (numeric && field.maximum !== undefined) schema.maximum = field.maximum;
  if (field.type === 'string' && field.minLength !== undefined) schema.minLength = field.minLength;
  if (field.type === 'string' && field.maxLength !== undefined) schema.maxLength = field.maxLength;
  if (field.type === 'string' && field.format) schema.format = field.format;
  if (field.type !== 'boolean' && field.values.length > 0) schema.enum = field.values;
  const before = isObject(previous?.[HINTS]) ? previous[HINTS] : {};
  const hints: Json = Object.fromEntries(Object.entries(before).filter(([key]) => !TABLE_HINTS.has(key)));
  // Labels of values the field no longer allows go with them.
  if (isObject(hints.options)) {
    const allowed = new Set(field.type === 'boolean' ? [] : field.values.map(String));
    const options = Object.fromEntries(Object.entries(hints.options).filter(([value]) => allowed.has(value)));
    if (Object.keys(options).length > 0) hints.options = options;
    else delete hints.options;
  }
  if (field.label.en || field.label.fr) hints.label = pick(field.label);
  if (field.help.en || field.help.fr) hints.help = pick(field.help);
  if (field.pii || field.identifier) hints.pii = true;
  if (field.identifier) hints.identifier = true;
  if (field.protected) hints.protected = true;
  if (field.when) hints.when = writeCondition(field.when);
  if (Object.keys(hints).length > 0) schema[HINTS] = hints;
  return schema;
}

function pick(value: Texts): Partial<Texts> {
  const out: Partial<Texts> = {};
  if (value.en) out.en = value.en;
  if (value.fr) out.fr = value.fr;
  return out;
}

/** Allowed values typed as text: `public, private` or `12, 24, 36` for numbers. */
export function parseValues(text: string, type: FieldType): (string | number)[] | null {
  const parts = text
    .split(',')
    .map((part) => part.trim())
    .filter((part) => part !== '');
  if (type === 'number' || type === 'integer') {
    const numbers = parts.map(Number);
    const valid = numbers.every((n) => Number.isFinite(n) && (type === 'number' || Number.isInteger(n)));
    return valid ? numbers : null;
  }
  return parts;
}

/** The schema as the editor stores it: indented JSON, or nothing when there are no fields. */
export function schemaText(schema: Json | null): string {
  return schema === null ? '' : JSON.stringify(schema, null, 2);
}

/** The schema as stored, or nothing when it says nothing: no field, no hint, no other keyword. */
export function contractText(schema: Json | null): string {
  const empty =
    schema === null ||
    (Object.keys(schema).every((key) => ['$schema', 'type', 'properties'].includes(key)) &&
      (!isObject(schema.properties) || Object.keys(schema.properties).length === 0));
  return empty ? '' : schemaText(schema);
}

/**
 * A decision's entry in the organisation's portal (DNK-103), published with the release under
 * `x-donka.form.catalogue` on the contract's root. A decision without one is not listed.
 */
export interface Catalogue {
  /** The portal's section, for example Individuals or Businesses; entries with the same section are grouped. */
  section: Texts;
  /** Position within its section, smallest first. */
  order: number;
  summary: Texts;
  /** How long answering takes, in minutes; absent when not said. */
  minutes?: number;
}

function formHints(schema: Json | null | undefined): Json {
  const hints = isObject(schema?.[HINTS]) ? schema[HINTS] : {};
  return isObject(hints.form) ? hints.form : {};
}

/** The decision's portal entry, or `null` when it is not listed. */
export function readCatalogue(schema: Json | null | undefined): Catalogue | null {
  const entry = formHints(schema).catalogue;
  if (!isObject(entry)) return null;
  const minutes = typeof entry.minutes === 'number' && entry.minutes > 0 ? entry.minutes : undefined;
  return {
    section: texts(entry.section),
    order: typeof entry.order === 'number' && Number.isFinite(entry.order) ? entry.order : 0,
    summary: texts(entry.summary),
    ...(minutes === undefined ? {} : { minutes }),
  };
}

/** The schema with its portal entry set, or removed for `null`; other hints stay as they were. */
export function writeCatalogue(schema: Json | null, catalogue: Catalogue | null): Json | null {
  if (schema === null && catalogue === null) return null;
  const base: Json = schema ?? { $schema: SCHEMA_ID, type: 'object', properties: {} };
  const hints: Json = { ...(isObject(base[HINTS]) ? base[HINTS] : {}) };
  const form: Json = { ...formHints(base) };
  if (catalogue === null) {
    delete form.catalogue;
  } else {
    form.catalogue = {
      section: pick(catalogue.section),
      order: catalogue.order,
      summary: pick(catalogue.summary),
      ...(catalogue.minutes === undefined ? {} : { minutes: catalogue.minutes }),
    };
  }
  if (Object.keys(form).length > 0) hints.form = form;
  else delete hints.form;
  const next: Json = { ...base };
  if (Object.keys(hints).length > 0) next[HINTS] = hints;
  else delete next[HINTS];
  return next;
}

export const OUTCOMES = ['favourable', 'review', 'unfavourable'] as const;
export type Outcome = (typeof OUTCOMES)[number];

/** A page of the form: its title and the questions on it, in the order of the field table. */
export interface FormStep {
  title: Texts;
  fields: string[];
}

/** What an applicant is shown when the decision's output holds `value`. */
export interface ResultWording {
  value: string;
  outcome: Outcome;
  text: Texts;
  /** Documents to bring to the branch. */
  documents: Texts[];
}

/** The output field Fieldkit reads and the wording of each of its values; nothing else is shown. */
export interface ResultPresentation {
  field: string;
  values: ResultWording[];
}

/**
 * How Fieldkit presents the decision's form (DNK-93), published with the release: the questions
 * grouped into steps (`x-donka.form.steps`), a label per allowed value (each field's
 * `x-donka.options`) and the wording of each result (`x-donka.form.result`).
 */
export interface Presentation {
  steps: FormStep[];
  /** Labels by field path, then by allowed value. */
  options: Record<string, Record<string, Texts>>;
  result: ResultPresentation | null;
}

function leafHints(schema: Json | null | undefined, path: string): Json {
  const node = nodeAt(schema, path.split('.'));
  return isObject(node?.[HINTS]) ? node[HINTS] : {};
}

/** The presentation the schema publishes, limited to `fields` and their allowed values. */
export function readPresentation(schema: Json | null | undefined, fields: InputField[]): Presentation {
  const form = formHints(schema);
  const known = new Set(fields.map((field) => field.path));
  const steps = (Array.isArray(form.steps) ? form.steps : []).flatMap((step): FormStep[] =>
    isObject(step) && Array.isArray(step.fields)
      ? [
          {
            title: texts(step.title),
            fields: step.fields.filter((path): path is string => typeof path === 'string' && known.has(path)),
          },
        ]
      : [],
  );
  const options: Record<string, Record<string, Texts>> = {};
  for (const field of fields) {
    const labels = leafHints(schema, field.path).options;
    if (!isObject(labels)) continue;
    for (const value of field.values) {
      const label = texts(labels[String(value)]);
      if (label.en || label.fr) (options[field.path] ??= {})[String(value)] = label;
    }
  }
  return { steps, options, result: readResult(form.result) };
}

function readResult(value: unknown): ResultPresentation | null {
  if (!isObject(value) || typeof value.field !== 'string' || !isObject(value.values)) return null;
  const values = Object.entries(value.values).flatMap(([key, entry]): ResultWording[] =>
    isObject(entry) && OUTCOMES.includes(entry.outcome as Outcome)
      ? [
          {
            value: key,
            outcome: entry.outcome as Outcome,
            text: texts(entry.text),
            documents: Array.isArray(entry.documents) ? entry.documents.map(texts) : [],
          },
        ]
      : [],
  );
  return { field: value.field, values };
}

/** The schema with its presentation set; a part left empty is removed, other hints stay as they were. */
export function writePresentation(schema: Json | null, presentation: Presentation): Json | null {
  const empty =
    presentation.steps.length === 0 &&
    presentation.result === null &&
    Object.values(presentation.options).every((labels) => Object.keys(labels).length === 0);
  if (schema === null && empty) return null;
  const next: Json = structuredClone(schema ?? { $schema: SCHEMA_ID, type: 'object', properties: {} });
  const form: Json = { ...formHints(next) };
  const steps = presentation.steps.filter((step) => step.fields.length > 0);
  if (steps.length > 0) form.steps = steps.map((step) => ({ title: pick(step.title), fields: step.fields }));
  else delete form.steps;
  if (presentation.result) {
    form.result = {
      field: presentation.result.field,
      values: Object.fromEntries(
        presentation.result.values.map((entry) => [
          entry.value,
          {
            outcome: entry.outcome,
            ...(entry.text.en || entry.text.fr ? { text: pick(entry.text) } : {}),
            ...(entry.documents.length > 0 ? { documents: entry.documents.map(pick) } : {}),
          },
        ]),
      ),
    };
  } else {
    delete form.result;
  }
  setForm(next, form);
  forEachLeaf(next, (path, leaf) => {
    const hints: Json = { ...(isObject(leaf[HINTS]) ? leaf[HINTS] : {}) };
    const labels = Object.entries(presentation.options[path] ?? {}).filter(([, label]) => label.en || label.fr);
    if (labels.length > 0) hints.options = Object.fromEntries(labels.map(([value, label]) => [value, pick(label)]));
    else delete hints.options;
    if (Object.keys(hints).length > 0) leaf[HINTS] = hints;
    else delete leaf[HINTS];
  });
  return next;
}

/** Sets the root's `x-donka.form`, removing it (and `x-donka`) when nothing is left. */
function setForm(root: Json, form: Json) {
  const hints: Json = { ...(isObject(root[HINTS]) ? root[HINTS] : {}) };
  if (Object.keys(form).length > 0) hints.form = form;
  else delete hints.form;
  if (Object.keys(hints).length > 0) root[HINTS] = hints;
  else delete root[HINTS];
}

function forEachLeaf(node: Json, visit: (path: string, leaf: Json) => void, prefix = '') {
  for (const [name, child] of Object.entries(isObject(node.properties) ? node.properties : {})) {
    if (!isObject(child)) continue;
    const path = prefix ? `${prefix}.${name}` : name;
    if (child.type === 'object') forEachLeaf(child, visit, path);
    else visit(path, child);
  }
}

/** The schema with a renamed field kept in its step. */
export function renameInSteps(schema: Json | null, from: string, to: string): Json | null {
  const form = formHints(schema);
  if (schema === null || from === to || !Array.isArray(form.steps)) return schema;
  const next: Json = { ...schema };
  setForm(next, {
    ...form,
    steps: form.steps.map((step: unknown) =>
      isObject(step) && Array.isArray(step.fields)
        ? { ...step, fields: step.fields.map((path: unknown) => (path === from ? to : path)) }
        : step,
    ),
  });
  return next;
}
