import {
  dependentsOf,
  emptyField,
  fieldsToSchema,
  isValidPath,
  parseValues,
  readCatalogue,
  readInputSchema,
  readPresentation,
  renameInSteps,
  schemaToFields,
  writeCatalogue,
  writeInputSchema,
  writePresentation,
  type InputField,
  type Presentation,
} from './contract';

const age: InputField = {
  ...emptyField('applicant.age'),
  type: 'integer',
  minimum: 18,
  maximum: 99,
  protected: true,
  label: { en: 'Age', fr: 'Âge' },
};
const nationalId: InputField = {
  ...emptyField('applicant.nationalId'),
  pii: true,
  help: { en: 'As on the ID card', fr: '' },
};
const employment: InputField = {
  ...emptyField('applicant.employment'),
  required: false,
  values: ['public', 'private'],
};
const amount: InputField = { ...emptyField('loan.amount'), type: 'number', required: false, minimum: 0 };

it('turns fields into a draft-07 schema with nested objects and hints', () => {
  expect(fieldsToSchema([age, nationalId, employment, amount])).toEqual({
    $schema: 'http://json-schema.org/draft-07/schema#',
    type: 'object',
    required: ['applicant'],
    properties: {
      applicant: {
        type: 'object',
        required: ['age', 'nationalId'],
        properties: {
          age: {
            type: 'integer',
            minimum: 18,
            maximum: 99,
            'x-donka': { label: { en: 'Age', fr: 'Âge' }, protected: true },
          },
          nationalId: { type: 'string', 'x-donka': { help: { en: 'As on the ID card' }, pii: true } },
          employment: { type: 'string', enum: ['public', 'private'] },
        },
      },
      loan: { type: 'object', properties: { amount: { type: 'number', minimum: 0 } } },
    },
  });
});

it('reads back the fields it wrote', () => {
  const fields = [age, nationalId, employment, amount];
  expect(schemaToFields(fieldsToSchema(fields))).toEqual(fields);
  expect(schemaToFields(null)).toEqual([]);
});

it('marks an identifier as personal data too, and reads it back', () => {
  const phone: InputField = { ...emptyField('applicant.phone'), identifier: true, pii: true };
  const schema = fieldsToSchema([phone]);
  expect(schema).toMatchObject({
    properties: { applicant: { properties: { phone: { 'x-donka': { pii: true, identifier: true } } } } },
  });
  expect(schemaToFields(schema)).toEqual([phone]);
  // A schema written elsewhere with only the identifier mark is personal data all the same.
  const bare = { type: 'object', properties: { phone: { type: 'string', 'x-donka': { identifier: true } } } };
  expect(schemaToFields(bare)?.[0]).toMatchObject({ identifier: true, pii: true });
});

it('leaves a schema it cannot show faithfully to the JSON editor', () => {
  const arrays = { type: 'object', properties: { tags: { type: 'array', items: { type: 'string' } } } };
  const pattern = { type: 'object', properties: { iban: { type: 'string', pattern: '^CM' } } };
  const anyOf = { type: 'object', anyOf: [] };
  for (const schema of [arrays, pattern, anyOf]) expect(schemaToFields(schema)).toBeNull();
});

it('reads and writes the schema on the input node, as the editor stores it (a string)', () => {
  const graph = {
    nodes: [
      { id: 'in', type: 'inputNode', name: 'Request' },
      { id: 'out', type: 'outputNode', name: 'Response' },
    ],
    edges: [],
  };
  expect(readInputSchema(graph)).toBeNull();
  const schema = fieldsToSchema([age]);
  const written = writeInputSchema(graph, JSON.stringify(schema));
  expect(readInputSchema(written)).toEqual(schema);
  expect(readInputSchema(writeInputSchema(graph, '{ broken'))).toBeUndefined();
  expect(readInputSchema(writeInputSchema(graph, ''))).toBeNull();
  // The other nodes are untouched.
  expect((written as typeof graph).nodes[1]).toBe(graph.nodes[1]);
});

it('checks paths and allowed values', () => {
  expect(isValidPath('applicant.age')).toBe(true);
  for (const bad of ['', 'applicant.', '1st', 'monthly income', 'a..b']) expect(isValidPath(bad)).toBe(false);
  expect(parseValues(' public, private ,', 'string')).toEqual(['public', 'private']);
  expect(parseValues('12, 24, 36', 'integer')).toEqual([12, 24, 36]);
  expect(parseValues('12, 2.5', 'integer')).toBeNull();
  expect(parseValues('1.5, x', 'number')).toBeNull();
});

describe('the form hints the table does not edit', () => {
  it('keeps the catalogue entry, a group label and option labels when a field is saved', () => {
    const before = {
      $schema: 'http://json-schema.org/draft-07/schema#',
      type: 'object',
      'x-donka': { form: { title: { en: 'Salary loan' }, catalogue: { section: { en: 'Individuals' }, order: 1 } } },
      properties: {
        applicant: {
          type: 'object',
          'x-donka': { label: { en: 'Your job', fr: 'Votre emploi' } },
          properties: {
            employment: {
              type: 'string',
              enum: ['public', 'private'],
              'x-donka': { label: { en: 'Employer' }, options: { public: { en: 'Public sector' } } },
            },
          },
        },
      },
    };
    const fields = schemaToFields(before);
    expect(fields).not.toBeNull();
    const edited = (fields ?? []).map((field) => ({ ...field, label: { en: 'Employer type', fr: '' } }));
    const after = fieldsToSchema(edited, before);
    expect(after['x-donka']).toEqual(before['x-donka']);
    expect(after).toMatchObject({
      properties: {
        applicant: {
          'x-donka': { label: { en: 'Your job', fr: 'Votre emploi' } },
          properties: {
            employment: {
              'x-donka': { label: { en: 'Employer type' }, options: { public: { en: 'Public sector' } } },
            },
          },
        },
      },
    });
  });
});

describe('the portal catalogue entry', () => {
  const entry = {
    section: { en: 'Individuals', fr: 'Particuliers' },
    order: 2,
    summary: { en: 'For salaried employees', fr: 'Pour les salariés' },
    minutes: 3,
  };

  it('is written under x-donka.form.catalogue and read back, beside the other form hints', () => {
    const schema = fieldsToSchema([age]);
    schema['x-donka'] = { form: { title: { en: 'Salary loan' } } };
    const written = writeCatalogue(schema, entry);
    expect(written?.['x-donka']).toEqual({ form: { title: { en: 'Salary loan' }, catalogue: entry } });
    expect(readCatalogue(written)).toEqual(entry);
    expect(schemaToFields(written)).toEqual(schemaToFields(schema));
  });

  it('is removed with nothing else, and gives a contract to a decision that had none', () => {
    const created = writeCatalogue(null, { ...entry, minutes: undefined });
    expect(created).toMatchObject({ type: 'object', properties: {} });
    expect(readCatalogue(created)).toEqual({ section: entry.section, order: 2, summary: entry.summary });
    expect(writeCatalogue(created, null)).toEqual({ $schema: created?.$schema, type: 'object', properties: {} });
    expect(writeCatalogue(null, null)).toBeNull();
    expect(readCatalogue(fieldsToSchema([age]))).toBeNull();
  });
});

describe("the form's presentation (DNK-93)", () => {
  const fields = [age, employment, amount];
  const presentation: Presentation = {
    steps: [
      { title: { en: 'You', fr: 'Vous' }, fields: ['applicant.age', 'applicant.employment'] },
      { title: { en: 'Loan', fr: 'Prêt' }, fields: ['loan.amount'] },
    ],
    options: { 'applicant.employment': { public: { en: 'Public sector', fr: 'Secteur public' } } },
    result: {
      field: 'decision.outcome',
      values: [
        {
          value: 'approve',
          outcome: 'favourable',
          text: { en: 'Eligible', fr: 'Éligible' },
          documents: [{ en: 'Payslip', fr: 'Bulletin de paie' }],
        },
        { value: 'decline', outcome: 'unfavourable', text: { en: '', fr: '' }, documents: [] },
      ],
    },
  };

  it('is written where Fieldkit reads it and read back, keeping the fields and other hints', () => {
    const schema = writeCatalogue(fieldsToSchema(fields), {
      section: { en: 'Individuals', fr: 'Particuliers' },
      order: 1,
      summary: { en: '', fr: '' },
    });
    const written = writePresentation(schema, presentation);
    expect(written?.['x-donka']).toMatchObject({
      form: {
        catalogue: { order: 1 },
        steps: [
          { title: { en: 'You', fr: 'Vous' }, fields: ['applicant.age', 'applicant.employment'] },
          { title: { en: 'Loan', fr: 'Prêt' }, fields: ['loan.amount'] },
        ],
        result: {
          field: 'decision.outcome',
          values: {
            approve: {
              outcome: 'favourable',
              text: { en: 'Eligible', fr: 'Éligible' },
              documents: [{ en: 'Payslip', fr: 'Bulletin de paie' }],
            },
            decline: { outcome: 'unfavourable' },
          },
        },
      },
    });
    const node = (written?.properties as Record<string, { properties: Record<string, unknown> }>).applicant;
    expect(node?.properties.employment).toMatchObject({
      'x-donka': { options: { public: { en: 'Public sector', fr: 'Secteur public' } } },
    });
    expect(readPresentation(written, fields)).toEqual(presentation);
    expect(schemaToFields(written)).toEqual(schemaToFields(schema));
    // The schema it started from is left as it was.
    expect(readPresentation(schema, fields)).toEqual({ steps: [], options: {}, result: null });
  });

  it('is removed part by part, and a decision without fields gets no contract for nothing', () => {
    const written = writePresentation(fieldsToSchema(fields), presentation);
    const cleared = writePresentation(written, { steps: [], options: {}, result: null });
    expect(cleared).toEqual(fieldsToSchema(fields));
    expect(writePresentation(null, { steps: [], options: {}, result: null })).toBeNull();
  });

  it('follows the field table: a removed field leaves its step, a dropped value its label, a rename stays placed', () => {
    const written = writePresentation(fieldsToSchema(fields), presentation);
    const withoutAmount = fieldsToSchema([age, { ...employment, values: ['private'] }], written);
    expect(readPresentation(withoutAmount, fields)).toEqual({
      ...presentation,
      steps: [presentation.steps[0]],
      options: {},
    });
    const renamed = { ...amount, path: 'loan.principal' };
    const afterRename = fieldsToSchema(
      [age, employment, renamed],
      renameInSteps(written, 'loan.amount', 'loan.principal'),
    );
    expect(readPresentation(afterRename, [age, employment, renamed]).steps[1]?.fields).toEqual(['loan.principal']);
  });
});

describe('a question asked only for some answers (DNK-102)', () => {
  const term: InputField = {
    ...emptyField('loan.termMonths'),
    type: 'integer',
    required: true,
    when: { field: 'applicant.employment', values: ['private'] },
  };
  const guarantor: InputField = {
    ...emptyField('guarantor'),
    when: { field: 'applicant.employment', values: ['public', 'private'] },
  };

  it('writes the condition as a hint and a draft-07 rule, never as always required', () => {
    const schema = fieldsToSchema([employment, amount, term, guarantor]);
    expect(schema.required).toBeUndefined();
    expect(schema).toMatchObject({
      properties: {
        loan: {
          properties: {
            termMonths: {
              type: 'integer',
              'x-donka': { when: { field: 'applicant.employment', equals: 'private' } },
            },
          },
        },
        guarantor: { 'x-donka': { when: { field: 'applicant.employment', in: ['public', 'private'] } } },
      },
    });
    expect(schema.allOf).toEqual([
      {
        if: {
          required: ['applicant'],
          properties: {
            applicant: { required: ['employment'], properties: { employment: { const: 'private' } } },
          },
        },
        then: { required: ['loan'], properties: { loan: { required: ['termMonths'] } } },
      },
      {
        if: {
          required: ['applicant'],
          properties: {
            applicant: { required: ['employment'], properties: { employment: { enum: ['public', 'private'] } } },
          },
        },
        then: { required: ['guarantor'] },
      },
    ]);
  });

  it('reads back the conditions it wrote, and leaves rules it did not write to the JSON editor', () => {
    const fields = [employment, amount, term, guarantor];
    const schema = fieldsToSchema(fields);
    expect(schemaToFields(schema)).toEqual(fields.map((f) => (f.when ? { ...f, required: false } : f)));

    const edited = { ...schema, allOf: [{ if: { required: ['loan'] }, then: { required: ['applicant'] } }] };
    expect(schemaToFields(edited)).toBeNull();
    expect(schemaToFields({ ...schema, allOf: undefined })).toBeNull();
  });

  it('names the fields that depend on another', () => {
    expect(dependentsOf([employment, term, guarantor], 'applicant.employment')).toEqual([term, guarantor]);
    expect(dependentsOf([employment, term, guarantor], 'loan.termMonths')).toEqual([]);
  });
});
