/** The places with goods. */
import { ask, Button, type Column, type components, Dialog, shop, ShopForm, Table, Title, useChange, useMe, useShopForm } from "@ecomminux/admin";
import { useQueryClient } from "@tanstack/react-query";
import { useMemo, useState } from "react";
import { useLocations } from "./levels.ts";
import { texts } from "./texts.ts";

type Location = components["schemas"]["InventoryListedLocation"];

export default function LocationsPage() {
  const { data, error, refetch } = useLocations();
  const { data: me } = useMe();
  const mayEdit = !!me?.permissions.includes("inventory.manage_locations");
  /** `new` is for one that does not exist yet. */
  const [chosen, setChosen] = useState<Location | "new">();
  const columns = useMemo(
    (): Column<Location>[] => [
      { id: "name", title: texts.name, cell: (one) => one.name },
      { id: "code", title: texts.code, cell: (one) => one.code },
      ...(mayEdit
        ? [
            {
              id: "rename",
              title: texts.rename,
              cell: (one: Location) => (
                <Button aria-label={texts.renameOf(one.name)} onClick={() => setChosen(one)}>
                  {texts.rename}
                </Button>
              ),
            },
          ]
        : []),
    ],
    [mayEdit],
  );
  return (
    <>
      <Title>{texts.locations}</Title>
      <p>{texts.locationsHint}</p>
      <Table name={texts.locations} columns={columns} lines={data} empty={texts.nowhere} error={error} again={() => void refetch()} />
      {mayEdit ? (
        <p>
          <Button onClick={() => setChosen("new")}>{texts.addLocation}</Button>
        </p>
      ) : null}
      {chosen ? <Edit location={chosen === "new" ? undefined : chosen} close={() => setChosen(undefined)} /> : null}
    </>
  );
}

function Edit({ location, close }: { location: Location | undefined; close: () => void }) {
  const queries = useQueryClient();
  const change = useChange(({ code, name }: { code: string; name: string }, headers) =>
    location
      ? ask(shop.PUT("/v1/admin/inventory/locations/{id}", { params: { path: { id: location.id } }, headers, body: { version: location.version, name } }))
      : ask(shop.POST("/v1/admin/inventory/locations", { headers, body: { code: code.trim(), name } })),
  );
  const own = useShopForm(
    { code: "", name: location?.name ?? "" },
    async (values) => {
      try {
        await change.mutateAsync(values);
      } finally {
        // Also after a refusal, because somebody else may have changed it.
        await queries.invalidateQueries();
      }
    },
    close,
  );
  const { AppField, Send } = own.form;
  return (
    <Dialog title={location ? texts.renameOf(location.name) : texts.addLocation} close={close}>
      <ShopForm of={own}>
        <AppField name="name">{(field) => <field.TextField label={texts.name} autoComplete="off" />}</AppField>
        {location ? null : <AppField name="code">{(field) => <field.TextField label={texts.code} hint={texts.codeHint} autoComplete="off" spellCheck={false} />}</AppField>}
        <div className="row">
          <Button onClick={close}>{texts.cancel}</Button>
          <Send>{location ? texts.save : texts.addLocation}</Send>
        </div>
      </ShopForm>
    </Dialog>
  );
}
