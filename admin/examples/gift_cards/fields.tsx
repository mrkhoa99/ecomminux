import { type ExampleProduct, PartForm, Refused, usePartForm } from "@ecomminux/admin";

/** What a real shop would answer. */
function refuse() {
  const message = "Enter at least 5 letters";
  const problems = [{ field: "greeting", code: "too_short", message }];
  throw new Refused({ title: message, status: 422, detail: message, code: "invalid_input", request_id: "-", problems });
}

export default function GiftCardFields({ record }: { record: ExampleProduct }) {
  const own = usePartForm({ greeting: `Enjoy your ${record.name}` }, async ({ greeting }) => {
    // A real module sends its own request here.
    if (greeting.length < 5) refuse();
  });
  return (
    <PartForm of={own}>
      <own.form.AppField name="greeting">{(field) => <field.TextField label="Text on the gift card" />}</own.form.AppField>
    </PartForm>
  );
}
