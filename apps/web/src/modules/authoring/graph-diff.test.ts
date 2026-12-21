import { diffGraphs } from './graph-diff';

const input = (schema: string) => ({ id: 'in', type: 'inputNode', name: 'Request', content: { schema } });

describe('diffGraphs', () => {
  it('names the nodes a proposal adds, removes and changes, by id', () => {
    const current = {
      nodes: [
        input('{"type":"object"}'),
        { id: 't', type: 'decisionTableNode', name: 'Rules', content: { rules: [] }, position: { x: 0, y: 0 } },
        { id: 'old', type: 'expressionNode', name: 'Old ratio', content: {} },
      ],
    };
    const proposed = {
      nodes: [
        input('{"type":"object"}'),
        {
          id: 't',
          type: 'decisionTableNode',
          name: 'Rules',
          content: { rules: [{ age: '>= 21' }] },
          position: { x: 9, y: 9 },
        },
        { id: 'out', type: 'outputNode', name: 'Answer' },
      ],
    };
    const diff = diffGraphs(current, proposed);
    expect(diff.added).toEqual([{ id: 'out', name: 'Answer', type: 'outputNode' }]);
    expect(diff.removed).toEqual([{ id: 'old', name: 'Old ratio', type: 'expressionNode' }]);
    expect(diff.changed.map((node) => node.name)).toEqual(['Rules']);
    expect(diff.contractChanged).toBe(false);
  });

  it('says when the contract changes, and treats a moved node as unchanged', () => {
    const moved = { id: 'n', type: 'expressionNode', name: 'Ratio', content: {}, position: { x: 1, y: 1 } };
    const diff = diffGraphs(
      { nodes: [input('{"type":"object"}'), { ...moved, position: { x: 5, y: 5 } }] },
      { nodes: [input('{"type":"object","required":["age"]}'), moved] },
    );
    expect(diff.changed.map((node) => node.id)).toEqual(['in']);
    expect(diff.contractChanged).toBe(true);
  });

  it('reads an empty or missing graph as no nodes', () => {
    const diff = diffGraphs(null, { nodes: [input('{}')] });
    expect(diff.added).toHaveLength(1);
    expect(diff.removed).toHaveLength(0);
    expect(diff.contractChanged).toBe(true);
  });
});
