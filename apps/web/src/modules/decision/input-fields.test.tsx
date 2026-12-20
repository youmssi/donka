import { screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { useState } from 'react';

import { renderWithProviders } from '@/test/render';

import { readCatalogue, readInputSchema, readPresentation, schemaToFields } from './contract';
import { InputFieldsSheet } from './input-fields';

const graph = {
  nodes: [
    { id: 'in', type: 'inputNode', name: 'Request', position: { x: 0, y: 0 } },
    { id: 'out', type: 'outputNode', name: 'Response', position: { x: 300, y: 0 } },
  ],
  edges: [],
};

/** The sheet over a graph kept in state, as the editor keeps the draft. */
function Harness({
  initial,
  editable = true,
  onChange,
}: {
  initial: unknown;
  editable?: boolean;
  onChange?: (g: unknown) => void;
}) {
  const [value, setValue] = useState(initial);
  const [open, setOpen] = useState(true);
  return (
    <InputFieldsSheet
      graph={value}
      onChange={(next) => {
        setValue(next);
        onChange?.(next);
      }}
      editable={editable}
      open={open}
      onOpenChange={setOpen}
    />
  );
}

it('adds a field in the table and writes the schema on the Request node', async () => {
  const user = userEvent.setup();
  const onChange = vi.fn();
  renderWithProviders(<Harness initial={graph} onChange={onChange} />);
  const sheet = await screen.findByRole('dialog', { name: 'Input fields' });
  expect(within(sheet).getByText('No input fields yet')).toBeInTheDocument();

  await user.click(within(sheet).getByRole('button', { name: 'Add field' }));
  const dialog = await screen.findByRole('dialog', { name: 'Add an input field' });
  await user.type(within(dialog).getByLabelText('Field'), 'monthly income');
  await user.click(within(dialog).getByRole('button', { name: 'Save field' }));
  expect(await within(dialog).findByText(/Use names of letters, digits and underscores/)).toBeInTheDocument();

  await user.clear(within(dialog).getByLabelText('Field'));
  await user.click(within(dialog).getByLabelText('Field'));
  await user.paste('applicant.employment');
  await user.click(within(dialog).getByLabelText('Allowed values'));
  await user.paste('public, private');
  await user.click(within(dialog).getByLabelText('Label (French)'));
  await user.paste('Emploi');
  await user.click(within(dialog).getByLabelText('Personal data (never sent to be explained)'));
  await user.click(within(dialog).getByRole('button', { name: 'Save field' }));

  expect(await within(sheet).findByText('applicant.employment')).toBeInTheDocument();
  expect(within(sheet).getByText('one of public, private')).toBeInTheDocument();
  expect(within(sheet).getByText('Personal data')).toBeInTheDocument();
  const schema = readInputSchema(onChange.mock.lastCall?.[0]);
  expect(schema).toMatchObject({
    type: 'object',
    required: ['applicant'],
    properties: {
      applicant: {
        required: ['employment'],
        properties: {
          employment: {
            type: 'string',
            enum: ['public', 'private'],
            'x-donka': { label: { fr: 'Emploi' }, pii: true },
          },
        },
      },
    },
  });
});

it('sends a schema the table cannot show to the JSON tab, and refuses invalid JSON there', async () => {
  const user = userEvent.setup();
  const withArray = {
    ...graph,
    nodes: [
      {
        ...graph.nodes[0],
        content: { schema: JSON.stringify({ type: 'object', properties: { tags: { type: 'array' } } }) },
      },
      graph.nodes[1],
    ],
  };
  const onChange = vi.fn();
  renderWithProviders(<Harness initial={withArray} onChange={onChange} />);
  const sheet = await screen.findByRole('dialog', { name: 'Input fields' });
  expect(within(sheet).getByText(/Edit it in the JSON Schema tab/)).toBeInTheDocument();
  expect(within(sheet).queryByRole('button', { name: 'Add field' })).not.toBeInTheDocument();

  await user.click(within(sheet).getByRole('tab', { name: 'JSON Schema' }));
  const text = within(sheet).getByLabelText('JSON Schema (draft-07)');
  await user.clear(text);
  await user.type(text, '{{ broken');
  await user.click(within(sheet).getByRole('button', { name: 'Apply' }));
  expect(within(sheet).getByText(/Enter a JSON object/)).toBeInTheDocument();
  expect(onChange).not.toHaveBeenCalled();
});

it('shows the fields without editing them to a viewer', async () => {
  const withField = {
    ...graph,
    nodes: [
      {
        ...graph.nodes[0],
        content: {
          schema: JSON.stringify({
            type: 'object',
            required: ['age'],
            properties: { age: { type: 'integer', minimum: 18 } },
          }),
        },
      },
      graph.nodes[1],
    ],
  };
  renderWithProviders(<Harness initial={withField} editable={false} />);
  const sheet = await screen.findByRole('dialog', { name: 'Input fields' });
  expect(within(sheet).getByText('age')).toBeInTheDocument();
  expect(within(sheet).getByText('at least 18')).toBeInTheDocument();
  expect(within(sheet).queryByRole('button', { name: 'Add field' })).not.toBeInTheDocument();
  expect(within(sheet).queryByRole('button', { name: 'Edit age' })).not.toBeInTheDocument();
});

it("lists the decision in the organisation's portal, published with the contract", async () => {
  const user = userEvent.setup();
  const onChange = vi.fn();
  renderWithProviders(<Harness initial={graph} onChange={onChange} />);
  const sheet = await screen.findByRole('dialog', { name: 'Input fields' });
  await user.click(within(sheet).getByRole('tab', { name: 'Portal' }));

  await user.click(within(sheet).getByLabelText('Show in the portal'));
  await user.click(within(sheet).getByRole('button', { name: 'Save portal entry' }));
  expect(await within(sheet).findAllByText('This field is required.')).toHaveLength(2);
  expect(onChange).not.toHaveBeenCalled();

  await user.type(within(sheet).getByLabelText('Section (English)'), 'Individuals');
  await user.type(within(sheet).getByLabelText('Section (French)'), 'Particuliers');
  await user.type(within(sheet).getByLabelText('Summary (French)'), 'Pour les salariés');
  await user.type(within(sheet).getByLabelText('Order'), '2');
  await user.type(within(sheet).getByLabelText('Time to answer (minutes)'), '0');
  await user.click(within(sheet).getByRole('button', { name: 'Save portal entry' }));
  expect(await within(sheet).findByText('Enter a whole number.')).toBeInTheDocument();

  await user.clear(within(sheet).getByLabelText('Time to answer (minutes)'));
  await user.type(within(sheet).getByLabelText('Time to answer (minutes)'), '3');
  await user.click(within(sheet).getByRole('button', { name: 'Save portal entry' }));
  expect(readCatalogue(readInputSchema(onChange.mock.lastCall?.[0]))).toEqual({
    section: { en: 'Individuals', fr: 'Particuliers' },
    order: 2,
    summary: { en: '', fr: 'Pour les salariés' },
    minutes: 3,
  });

  await user.click(within(sheet).getByLabelText('Show in the portal'));
  await user.click(within(sheet).getByRole('button', { name: 'Save portal entry' }));
  expect(readInputSchema(onChange.mock.lastCall?.[0])).toBeNull();
});

it('groups the questions into steps, labels the answers and words the results, published with the contract', async () => {
  const user = userEvent.setup();
  const onChange = vi.fn();
  const contract = {
    type: 'object',
    required: ['employer', 'amount'],
    properties: { employer: { type: 'string', enum: ['public', 'private'] }, amount: { type: 'number' } },
  };
  const withFields = {
    ...graph,
    nodes: [{ ...graph.nodes[0], content: { schema: JSON.stringify(contract) } }, graph.nodes[1]],
  };
  renderWithProviders(<Harness initial={withFields} onChange={onChange} />);
  const sheet = await screen.findByRole('dialog', { name: 'Input fields' });
  await user.click(within(sheet).getByRole('tab', { name: 'Form' }));

  await user.click(within(sheet).getByRole('button', { name: 'Add step' }));
  await user.click(within(sheet).getByRole('button', { name: 'Save form' }));
  expect(await within(sheet).findAllByText('This field is required.')).toHaveLength(2);
  await user.type(within(sheet).getByLabelText('Step 1 title (English)'), 'Employer');
  await user.type(within(sheet).getByLabelText('Step 1 title (French)'), 'Employeur');
  await user.click(within(sheet).getByRole('button', { name: 'Save form' }));
  expect(await within(sheet).findByText('Place at least one question on this step.')).toBeInTheDocument();
  expect(onChange).not.toHaveBeenCalled();

  await user.click(within(sheet).getByRole('combobox', { name: 'employer' }));
  await user.click(await screen.findByRole('option', { name: 'Employer' }));
  await user.type(within(sheet).getByLabelText('employer = public (French)'), 'Secteur public');

  await user.click(within(sheet).getByRole('button', { name: 'Add result' }));
  await user.type(within(sheet).getByLabelText('When it is'), 'approve');
  await user.click(within(sheet).getByRole('button', { name: 'Save form' }));
  expect(await within(sheet).findByText(/Use field names joined by dots/)).toBeInTheDocument();
  await user.type(within(sheet).getByLabelText('Output field'), 'decision.outcome');
  await user.type(within(sheet).getByLabelText('Documents to bring (English)'), 'Payslip{Enter}ID card');
  await user.type(within(sheet).getByLabelText('Documents to bring (French)'), 'Bulletin de paie');
  await user.click(within(sheet).getByRole('button', { name: 'Save form' }));
  expect(await within(sheet).findByText(/List as many documents as in English/)).toBeInTheDocument();
  await user.type(within(sheet).getByLabelText('Documents to bring (French)'), '{Enter}Pièce d’identité');
  await user.click(within(sheet).getByRole('button', { name: 'Save form' }));

  const schema = readInputSchema(onChange.mock.lastCall?.[0]);
  const fields = schemaToFields(schema ?? null) ?? [];
  expect(readPresentation(schema, fields)).toEqual({
    steps: [{ title: { en: 'Employer', fr: 'Employeur' }, fields: ['employer'] }],
    options: { employer: { public: { en: '', fr: 'Secteur public' } } },
    result: {
      field: 'decision.outcome',
      values: [
        {
          value: 'approve',
          outcome: 'favourable',
          text: { en: '', fr: '' },
          documents: [
            { en: 'Payslip', fr: 'Bulletin de paie' },
            { en: 'ID card', fr: 'Pièce d’identité' },
          ],
        },
      ],
    },
  });

  // Removing the step leaves the question unplaced; the labels and results stay.
  await user.click(within(sheet).getByRole('button', { name: 'Remove step 1' }));
  await user.click(within(sheet).getByRole('button', { name: 'Save form' }));
  const after = readInputSchema(onChange.mock.lastCall?.[0]);
  expect(readPresentation(after, fields).steps).toEqual([]);
  expect(readPresentation(after, fields).result?.values).toHaveLength(1);
});

it('asks a question only for some answers to an earlier one, and keeps that one while it is used', async () => {
  const user = userEvent.setup();
  const onChange = vi.fn();
  const contract = {
    type: 'object',
    properties: { employment: { type: 'string', enum: ['public', 'private'] } },
    required: ['employment'],
  };
  const withContract = {
    ...graph,
    nodes: graph.nodes.map((node) =>
      node.type === 'inputNode' ? { ...node, content: { schema: JSON.stringify(contract) } } : node,
    ),
  };
  renderWithProviders(<Harness initial={withContract} onChange={onChange} />);
  const sheet = await screen.findByRole('dialog', { name: 'Input fields' });

  await user.click(within(sheet).getByRole('button', { name: 'Add field' }));
  const dialog = await screen.findByRole('dialog', { name: 'Add an input field' });
  await user.click(within(dialog).getByLabelText('Field'));
  await user.paste('employer');
  await user.click(within(dialog).getByRole('combobox', { name: 'Ask only when' }));
  await user.click(await screen.findByRole('option', { name: 'employment' }));
  expect(within(dialog).getByRole('checkbox', { name: 'Required' })).toBeDisabled();
  await user.click(within(dialog).getByLabelText('Its answer is'));
  await user.paste('self-employed');
  await user.click(within(dialog).getByRole('button', { name: 'Save field' }));
  expect(await within(dialog).findByText(/one or more answers this field accepts/)).toBeInTheDocument();
  await user.clear(within(dialog).getByLabelText('Its answer is'));
  await user.paste('private');
  await user.click(within(dialog).getByRole('button', { name: 'Save field' }));

  expect(await within(sheet).findByText('asked when employment is private')).toBeInTheDocument();
  expect(within(sheet).getByText('Conditional')).toBeInTheDocument();
  expect(within(sheet).getByRole('button', { name: 'Remove employment' })).toBeDisabled();
  const schema = readInputSchema(onChange.mock.lastCall?.[0]);
  expect(schema).toMatchObject({
    required: ['employment'],
    properties: { employer: { 'x-donka': { when: { field: 'employment', equals: 'private' } } } },
    allOf: [{ if: { properties: { employment: { const: 'private' } } }, then: { required: ['employer'] } }],
  });
});
