/** The stock of one variant: at each location, the orders that hold it, and what has happened. */
import { Button, type Column, Loading, Table, Title, Trouble, useMe } from "@ecomminux/admin";
import { Link, useParams } from "@tanstack/react-router";
import { useMemo, useState } from "react";
import { Correct } from "./correct.tsx";
import { Held, History, Who } from "./happened.tsx";
import { left, type Level, useLevels, useLocations, useProduct, valuesOf } from "./levels.ts";
import { texts } from "./texts.ts";

interface AtPlace {
  id: string;
  name: string;
  level: Level | undefined;
}

export default function VariantPage() {
  const { product = "", variant = "" }: { product?: string; variant?: string } = useParams({ strict: false });
  const levels = useLevels(product);
  const locations = useLocations();
  const known = useProduct(product);
  const { data: me } = useMe();
  const [correcting, setCorrecting] = useState<string>();
  const may = (permission: string) => !!me?.permissions.includes(permission);
  const mayEdit = may("inventory.edit");
  const columns = useMemo(
    (): Column<AtPlace>[] => [
      { id: "location", title: texts.location, cell: (one) => one.name },
      { id: "shelf", title: texts.shelf, cell: ({ level }) => level?.quantity ?? texts.neverCounted, isNumber: true },
      { id: "held", title: texts.held, cell: ({ level }) => level?.reserved ?? "–", isNumber: true },
      { id: "left", title: texts.left, cell: ({ level }) => (level ? left(level) : "–"), isNumber: true },
      ...(mayEdit
        ? [
            {
              id: "correct",
              title: texts.correct,
              cell: (one: AtPlace) => (
                <Button aria-label={texts.correctAt(one.name)} onClick={() => setCorrecting(one.id)}>
                  {texts.correct}
                </Button>
              ),
            },
          ]
        : []),
    ],
    [mayEdit],
  );
  const own = levels.data?.variants.find((one) => one.id === variant);
  const lines = useMemo(
    () => locations.data?.map(({ id, name }): AtPlace => ({ id, name, level: own?.levels.find((one) => one.location === id) })),
    [locations.data, own],
  );
  const error = levels.error ?? locations.error;
  const again = () => void Promise.all([levels.refetch(), locations.refetch()]);
  const nameOf = (id: string) => locations.data?.find((one) => one.id === id)?.name ?? texts.place(id);
  const about = [known?.name, valuesOf(known?.variants, variant)].filter(Boolean).join(", ");
  return (
    <>
      <Title>{own ? texts.ofVariant(own.sku) : texts.title}</Title>
      {about ? <p>{about}</p> : null}
      {own && lines ? (
        <>
          <Table name={texts.title} columns={columns} lines={lines} empty={texts.noLocation} />
          {mayEdit && lines.length > 0 ? (
            <p>
              <Link className="button" to="/inventory/products/$product/count" params={{ product }}>
                {texts.count}
              </Link>
            </p>
          ) : null}
          {correcting ? <Correct variant={variant} location={correcting} name={nameOf(correcting)} close={() => setCorrecting(undefined)} /> : null}
          {own.levels
            .filter((one) => one.reserved > 0)
            .map((one) => (
              <Held key={one.location} variant={variant} location={one.location} name={nameOf(one.location)} mayOpen={may("sales.view")} />
            ))}
          <History variant={variant} nameOf={nameOf} mayOpen={may("sales.view")} />
          {may("audit.view") ? <Who variant={variant} /> : null}
        </>
      ) : error ? (
        <Trouble error={error} again={again} />
      ) : levels.data && lines ? (
        <p>{texts.unknown}</p>
      ) : (
        <Loading />
      )}
      {may("catalog.view") ? (
        <p>
          <Link to="/catalog/products/$id" params={{ id: product }}>
            {texts.toProduct}
          </Link>
        </p>
      ) : null}
    </>
  );
}
