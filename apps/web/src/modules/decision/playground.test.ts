import { emptyField, type InputField, type Presentation } from './contract';
import { connectorNodes, contextOf, resultWording, traceSteps, visibleFields } from './playground';

const field = (path: string, overrides: Partial<InputField> = {}): InputField => ({
  ...emptyField(path),
  ...overrides,
});

describe('playground helpers', () => {
  it('finds the connector nodes and their mocks', () => {
    const graph = {
      nodes: [
        { id: 'in', type: 'inputNode' },
        {
          id: 'b',
          type: 'customNode',
          name: 'Bureau',
          content: { kind: 'donka.connector', config: { mock: { score: 700 } } },
        },
        { id: 'x', type: 'customNode', content: { kind: 'other' } },
      ],
    };
    expect(connectorNodes(graph)).toEqual([{ id: 'b', name: 'Bureau', mock: { score: 700 } }]);
    expect(connectorNodes(null)).toEqual([]);
  });

  it('asks a conditional field only once the earlier answer calls for it', () => {
    const fields = [
      field('employment', { values: ['salaried', 'self-employed'] }),
      field('company.years', { type: 'integer', when: { field: 'employment', values: ['self-employed'] } }),
    ];
    expect(visibleFields(fields, {}).map((f) => f.path)).toEqual(['employment']);
    expect(visibleFields(fields, { employment: 'self-employed' }).map((f) => f.path)).toEqual([
      'employment',
      'company.years',
    ]);
  });

  it('builds the request from the answers, typed and nested, leaving hidden and empty ones out', () => {
    const fields = [
      field('applicant.age', { type: 'integer' }),
      field('applicant.salaried', { type: 'boolean' }),
      field('applicant.name'),
      field('loan.amount', { type: 'number' }),
      field('company.years', { type: 'integer', when: { field: 'applicant.name', values: ['ACME'] } }),
    ];
    expect(
      contextOf(fields, {
        'applicant.age': '34',
        'applicant.salaried': 'true',
        'applicant.name': 'Awa',
        'loan.amount': '',
        'company.years': '3',
      }),
    ).toEqual({ applicant: { age: 34, salaried: true, name: 'Awa' } });
  });

  it('words the result as Fieldkit would show it', () => {
    const presentation: Presentation = {
      steps: [],
      options: {},
      result: {
        field: 'decision.status',
        values: [{ value: 'approve', outcome: 'favourable', text: { en: 'Eligible', fr: 'Éligible' }, documents: [] }],
      },
    };
    expect(resultWording(presentation, { decision: { status: 'approve' } })?.outcome).toBe('favourable');
    expect(resultWording(presentation, { decision: { status: 'decline' } })).toBeNull();
    expect(resultWording({ ...presentation, result: null }, {})).toBeNull();
  });

  it('lists the trace in the order the nodes ran', () => {
    const steps = traceSteps({
      out: { name: 'Answer', order: 2, performance: '0.1ms', output: { ok: true } },
      in: { name: 'Request', order: 0, performance: '0.0ms' },
      rules: { order: 1, output: null },
    });
    expect(steps.map((s) => s.name)).toEqual(['Request', 'rules', 'Answer']);
    expect(traceSteps(null)).toEqual([]);
  });
});
