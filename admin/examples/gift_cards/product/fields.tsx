import { PartForm, usePartForm } from "@ecomminux/admin";

export default function GiftCardFields() {
  // A real module sends its own request here.
  const own = usePartForm({ greeting: "" }, async () => undefined);
  return (
    <PartForm of={own}>
      <own.form.AppField name="greeting">{(field) => <field.TextField label="Text on the gift card" />}</own.form.AppField>
    </PartForm>
  );
}
