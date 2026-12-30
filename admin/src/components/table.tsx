import { type ColumnDef, tableFeatures, useTable } from "@tanstack/react-table";
import type { ReactNode } from "react";
import { texts } from "../texts/index.ts";
import { Button, Loading, Trouble } from "./basic.tsx";

const features = tableFeatures({});

export interface Column<Line> {
  /** Is unique in the table. */
  id: string;
  title: string;
  cell: (line: Line) => ReactNode;
  /** For numbers and money, so that the digits are below each other. */
  isNumber?: boolean;
}

interface TableProps<Line extends object> {
  /** What the table is about, for a screen reader. */
  name: string;
  /** Must not be made again each time: put it outside of the component, or in `useMemo`. */
  columns: readonly Column<Line>[];
  /** `undefined` while they are loading. */
  lines: Line[] | undefined;
  /** Is shown if there are no lines. */
  empty: string;
  error?: unknown;
  again?: () => void;
  /** If there are more lines. */
  more?: (() => void) | undefined;
  busy?: boolean;
}

export function Table<Line extends object>(props: TableProps<Line>) {
  const { name, lines, empty, error, again, more, busy = false } = props;
  if (!lines) return error ? <Trouble error={error} {...(again ? { again } : {})} /> : <Loading />;
  if (lines.length === 0) return <p className="empty">{empty}</p>;
  return (
    <>
      <Lines name={name} columns={props.columns} lines={lines} />
      {error ? <Trouble error={error} {...(again ? { again } : {})} /> : null}
      {more ? (
        <Button onClick={more} busy={busy}>
          {texts.showMore}
        </Button>
      ) : null}
    </>
  );
}

const kept = new WeakMap<object, unknown>();

/** The library compares the list of columns, so each list is translated once. */
function forLibrary<Line extends object>(columns: readonly Column<Line>[]) {
  type Own = ColumnDef<typeof features, Line>;
  const known = kept.get(columns) as Own[] | undefined;
  if (known) return known;
  const own = columns.map(
    ({ id, title, cell }): Own => ({ id, header: title, cell: ({ row }) => cell(row.original) }) as Own,
  );
  kept.set(columns, own);
  return own;
}

function Lines<Line extends object>({ name, columns, lines }: Pick<TableProps<Line>, "name" | "columns"> & { lines: Line[] }) {
  const table = useTable({ features, columns: forLibrary(columns), data: lines });
  const kind = (id: string) => (columns.find((one) => one.id === id)?.isNumber ? "number" : undefined);
  // On a small screen, the table can be moved sideways, also with the keyboard.
  return (
    <div className="table" role="region" aria-label={name} tabIndex={0}>
      <table>
        <thead>
          {table.getHeaderGroups().map((group) => (
            <tr key={group.id}>
              {group.headers.map((header) => (
                <th key={header.id} scope="col" className={kind(header.column.id)}>
                  <table.FlexRender header={header} />
                </th>
              ))}
            </tr>
          ))}
        </thead>
        <tbody>
          {table.getRowModel().rows.map((row) => (
            <tr key={row.id}>
              {row.getAllCells().map((cell) => (
                <td key={cell.id} className={kind(cell.column.id)}>
                  <table.FlexRender cell={cell} />
                </td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}
