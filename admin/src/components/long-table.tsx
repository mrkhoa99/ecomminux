/** A table with fields in its lines. Only the lines that can be seen are drawn, so 1,000 are as fast as 10. */
import { useVirtualizer } from "@tanstack/react-virtual";
import { type ReactNode, useEffect, useRef } from "react";

interface LongTableProps {
  /** What the table is about, for a screen reader. */
  name: string;
  columns: readonly { id: string; title: string }[];
  count: number;
  keyOf: (line: number) => string;
  /** The cells of a line, one for each column. */
  cells: (line: number) => readonly ReactNode[];
  /** Goes to this line, for example because it has a problem. */
  show?: number | undefined;
}

export function LongTable({ name, columns, count, keyOf, cells, show }: LongTableProps) {
  const around = useRef<HTMLDivElement>(null);
  const lines = useVirtualizer({
    count,
    getScrollElement: () => around.current,
    estimateSize: () => 57,
    getItemKey: keyOf,
    overscan: 5,
  });
  useEffect(() => {
    if (show !== undefined) lines.scrollToIndex(show, { align: "center" });
  }, [show, lines]);
  const drawn = lines.getVirtualItems();
  const before = drawn[0]?.start ?? 0;
  const after = lines.getTotalSize() - (drawn.at(-1)?.end ?? 0);
  return (
    <div className="table long" role="region" aria-label={name} tabIndex={0} ref={around}>
      <table aria-rowcount={count + 1}>
        <thead>
          <tr>
            {columns.map((column) => (
              <th key={column.id} scope="col">
                {column.title}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {before > 0 ? <Space height={before} /> : null}
          {drawn.map((line) => (
            <tr key={line.key} data-index={line.index} aria-rowindex={line.index + 2} ref={lines.measureElement}>
              {cells(line.index).map((cell, place) => (
                <td key={columns[place]?.id}>{cell}</td>
              ))}
            </tr>
          ))}
          {after > 0 ? <Space height={after} /> : null}
        </tbody>
      </table>
    </div>
  );
}

/** Where the other lines would be. */
function Space({ height }: { height: number }) {
  return (
    <tr aria-hidden="true">
      <td className="space" style={{ height }} />
    </tr>
  );
}
