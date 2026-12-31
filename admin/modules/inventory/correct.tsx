/** Something has happened with some pieces of a variant. */
import { ask, Button, Dialog, Refused, shop, ShopForm, useChange, useShopForm } from "@ecomminux/admin";
import { useQueryClient } from "@tanstack/react-query";
import { type Correction, events, type Happened, toCorrection } from "./draft.ts";
import { texts } from "./texts.ts";

const choices = (Object.keys(events) as Happened[]).map((value) => ({ value, label: texts.events[value] }));

interface Props {
  variant: string;
  location: string;
  name: string;
  close: () => void;
}

export function Correct({ variant, location, name, close }: Props) {
  const queries = useQueryClient();
  const change = useChange((body: ReturnType<typeof toCorrection>, headers) =>
    ask(shop.POST("/v1/admin/inventory/locations/{id}/changes", { params: { path: { id: location } }, headers, body })),
  );
  const start: Correction = { happened: "received", pieces: "", note: "" };
  const own = useShopForm(
    start,
    async (draft) => {
      try {
        await change.mutateAsync(toCorrection(variant, draft));
      } catch (error) {
        if (!(error instanceof Refused)) throw error;
        // There is one line only, and one field for it.
        const problems = (error.problem.problems ?? []).map((one) => ({ ...one, field: one.field.startsWith("changes") ? "pieces" : one.field }));
        throw new Refused({ ...error.problem, problems }, error.wait);
      }
      await queries.invalidateQueries();
    },
    close,
  );
  const { AppField, Send } = own.form;
  return (
    <Dialog title={texts.correctAt(name)} close={close}>
      <p>{texts.correctHint}</p>
      <ShopForm of={own}>
        <AppField name="happened">{(field) => <field.ChoiceField label={texts.happened} choices={choices} />}</AppField>
        <AppField name="pieces">{(field) => <field.TextField label={texts.pieces} inputMode="numeric" autoComplete="off" />}</AppField>
        <AppField name="note">{(field) => <field.TextField label={texts.note} hint={texts.noteHint} autoComplete="off" />}</AppField>
        <div className="row">
          <Button onClick={close}>{texts.cancel}</Button>
          <Send>{texts.save}</Send>
        </div>
      </ShopForm>
    </Dialog>
  );
}
