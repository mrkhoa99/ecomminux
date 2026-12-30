/** Shows what modules put into the places of a page. */
import { type ComponentType, lazy, type ReactNode, Suspense, useMemo } from "react";
import { modules } from "virtual:modules";
import { type Column, Loading, Message, Safe } from "./components/index.ts";
import type { PlaceName, Places } from "./places.ts";
import { useMe } from "./shop.ts";
import { inLanguage, texts } from "./texts/index.ts";

const byOrder = (a: { order?: number }, b: { order?: number }) => (a.order ?? 100) - (b.order ?? 100);

/** The modules are sorted by name already, and sorting keeps that. */
const all = modules
  .flatMap(({ name, module }) =>
    (module.parts ?? []).map((part, number) => ({
      ...part,
      id: `${name}-${number}`,
      module: name,
      // The types were checked where the part was written.
      Content: lazy(part.content as () => Promise<{ default: ComponentType<object> }>),
    })),
  )
  .sort(byOrder);
type Ready = (typeof all)[number];

const kinds = new Map(modules.flatMap(({ module }) => Object.entries(module.places ?? {}).map(([name, { kind }]) => [name, kind])));

function useParts(place: PlaceName): Ready[] {
  const { data: me } = useMe();
  return useMemo(
    () => all.filter((part) => part.place === place && (!part.permission || me?.permissions.includes(part.permission))),
    [place, me],
  );
}

/** A mistake in a part stays there. */
function One({ part: { Content, module }, wait, broken, props }: { part: Ready; wait: ReactNode; broken?: string; props: object }) {
  const message = broken ? <span className="problem">{broken}</span> : <Message kind="bad">{texts.partBroken(module)}</Message>;
  return (
    <Safe broken={message}>
      <Suspense fallback={wait}>
        <Content {...props} />
      </Suspense>
    </Safe>
  );
}

type Shown = { [Name in PlaceName]: Places[Name]["kind"] extends "columns" ? never : Name }[PlaceName];

/** A place for panels, actions, fields or filters. Without any parts, nothing is there. */
export function Place<Name extends Shown>({ name, ...props }: { name: Name } & Places[Name]["props"]) {
  const parts = useParts(name);
  const kind = kinds.get(name);
  if (parts.length === 0) return null;
  return (
    <div className={`place ${kind}`}>
      {parts.map((part) => (
        <One key={part.id} part={part} wait={kind === "actions" ? null : <Loading />} props={props} />
      ))}
    </div>
  );
}

type ColumnPlace = Exclude<PlaceName, Shown>;

/** The columns of a list, with those that modules add at the end. `own` must not be made again each time. */
export function useColumns<Name extends ColumnPlace>(
  name: Name,
  own: readonly Column<Places[Name]["props"]["record"]>[],
): readonly Column<Places[Name]["props"]["record"]>[] {
  const parts = useParts(name);
  return useMemo(() => {
    const added = parts.map((part) => ({
      id: part.id,
      title: inLanguage(part.title ?? ""),
      cell: (record: object) => <One part={part} wait="…" broken={texts.cellBroken} props={{ record }} />,
    }));
    return [...own, ...added];
  }, [own, parts]);
}
