import { CONNECTOR_KIND } from './connector';
import type { InputField, Presentation, ResultWording } from './contract';

/** A connector node of a graph, with the mock it answers in Studio. */
export interface ConnectorNode {
  id: string;
  name: string;
  mock: unknown;
}

interface RawNode {
  id?: unknown;
  name?: unknown;
  type?: unknown;
  content?: { kind?: unknown; config?: { mock?: unknown } };
}

/** The graph's connector nodes, in the graph's order. */
export function connectorNodes(graph: unknown): ConnectorNode[] {
  const nodes = graph && typeof graph === 'object' ? (graph as { nodes?: unknown }).nodes : undefined;
  if (!Array.isArray(nodes)) return [];
  return (nodes as RawNode[])
    .filter((node) => node.type === 'customNode' && node.content?.kind === CONNECTOR_KIND)
    .map((node) => ({
      id: String(node.id ?? ''),
      name: typeof node.name === 'string' && node.name ? node.name : String(node.id ?? ''),
      mock: node.content?.config?.mock ?? null,
    }));
}

/** Answers as the form holds them: text by field path. */
export type Answers = Record<string, string>;

/** The fields the form asks now: a conditional field only once an earlier answer calls for it. */
export function visibleFields(fields: InputField[], answers: Answers): InputField[] {
  return fields.filter((field) => {
    if (!field.when) return true;
    const answer = answers[field.when.field];
    return answer !== undefined && field.when.values.map(String).includes(answer);
  });
}

function typed(field: InputField, text: string): unknown {
  if (field.type === 'boolean') return text === 'true';
  if (field.type === 'number' || field.type === 'integer') {
    const value = Number(text);
    return Number.isFinite(value) ? value : text;
  }
  return text;
}

/** The request the form's answers make: each visible, answered field at its path, typed. */
export function contextOf(fields: InputField[], answers: Answers): Record<string, unknown> {
  const context: Record<string, unknown> = {};
  for (const field of visibleFields(fields, answers)) {
    const text = answers[field.path];
    if (text === undefined || text === '') continue;
    const segments = field.path.split('.');
    let target = context;
    segments.slice(0, -1).forEach((segment) => {
      const next = target[segment];
      if (!next || typeof next !== 'object') target[segment] = {};
      target = target[segment] as Record<string, unknown>;
    });
    target[segments[segments.length - 1] as string] = typed(field, text);
  }
  return context;
}

/** What Fieldkit would show the applicant for `result`, when the form words its result field. */
export function resultWording(presentation: Presentation, result: unknown): ResultWording | null {
  const wording = presentation.result;
  if (!wording || !result || typeof result !== 'object') return null;
  let value: unknown = result;
  for (const segment of wording.field.split('.')) {
    value = value && typeof value === 'object' ? (value as Record<string, unknown>)[segment] : undefined;
  }
  return value === undefined ? null : (wording.values.find((entry) => entry.value === String(value)) ?? null);
}

/** One node of a run's trace. */
export interface TraceStep {
  id: string;
  name: string;
  performance: string;
  output: unknown;
}

/** The trace's nodes in the order they ran. */
export function traceSteps(trace: unknown): TraceStep[] {
  if (!trace || typeof trace !== 'object') return [];
  return Object.entries(trace as Record<string, unknown>)
    .filter(([, node]) => !!node && typeof node === 'object')
    .map(([id, node]) => {
      const step = node as { name?: unknown; performance?: unknown; output?: unknown; order?: unknown };
      return {
        id,
        order: typeof step.order === 'number' ? step.order : Number.MAX_SAFE_INTEGER,
        name: typeof step.name === 'string' && step.name ? step.name : id,
        performance: typeof step.performance === 'string' ? step.performance : '',
        output: step.output ?? null,
      };
    })
    .sort((a, b) => a.order - b.order)
    .map((step) => ({ id: step.id, name: step.name, performance: step.performance, output: step.output }));
}
