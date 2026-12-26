import { canonical } from '@/modules/decision/useDraft';

/** A node of a JDM graph, as the diff names it. */
export interface NodeRef {
  id: string;
  name: string;
  type: string;
}

/** What a proposed graph changes in the current one, node by node. */
export interface GraphDiff {
  added: NodeRef[];
  removed: NodeRef[];
  changed: NodeRef[];
  /** The input node's contract (its fields and form hints) differs. */
  contractChanged: boolean;
}

interface RawNode {
  id?: unknown;
  name?: unknown;
  type?: unknown;
  content?: unknown;
}

function nodes(graph: unknown): RawNode[] {
  if (!graph || typeof graph !== 'object') return [];
  const list = (graph as { nodes?: unknown }).nodes;
  return Array.isArray(list) ? list.filter((node): node is RawNode => !!node && typeof node === 'object') : [];
}

function ref(node: RawNode): NodeRef {
  return {
    id: String(node.id ?? ''),
    name: typeof node.name === 'string' && node.name ? node.name : String(node.id ?? ''),
    type: typeof node.type === 'string' ? node.type : '',
  };
}

/** Nodes are matched by id, as the editor keeps them; a node whose name, kind or content differs changed. */
export function diffGraphs(current: unknown, proposed: unknown): GraphDiff {
  const before = new Map(nodes(current).map((node) => [String(node.id ?? ''), node]));
  const after = new Map(nodes(proposed).map((node) => [String(node.id ?? ''), node]));
  const added = [...after].filter(([id]) => !before.has(id)).map(([, node]) => ref(node));
  const removed = [...before].filter(([id]) => !after.has(id)).map(([, node]) => ref(node));
  const changed = [...after]
    .filter(([id, node]) => {
      const old = before.get(id);
      return old !== undefined && canonical({ ...old, position: null }) !== canonical({ ...node, position: null });
    })
    .map(([, node]) => ref(node));
  const contract = (graph: unknown) =>
    canonical(nodes(graph).find((node) => node.type === 'inputNode')?.content ?? null);
  return { added, removed, changed, contractChanged: contract(current) !== contract(proposed) };
}
