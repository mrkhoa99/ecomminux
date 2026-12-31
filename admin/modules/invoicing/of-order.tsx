/** The invoice and the credit notes of an order, on its page. */
import { type Column, showMoney, showTime, Table } from "@ecomminux/admin";
import { Link } from "@tanstack/react-router";
import type { Order } from "../sales/index.ts";
import { type Document, useDocuments } from "./documents.ts";
import { texts } from "./texts.ts";

const columns: Column<Document>[] = [
  {
    id: "number",
    title: texts.number,
    cell: (one) => (
      <Link to="/invoicing/orders/$order/documents/$id" params={{ order: one.order, id: one.id }}>
        {one.number}
      </Link>
    ),
  },
  { id: "kind", title: texts.kind, cell: (one) => texts.kinds[one.kind] ?? one.kind },
  { id: "date", title: texts.date, cell: (one) => showTime(one.issued_at, one.time_zone ?? undefined) },
  { id: "total", title: texts.total, cell: (one) => showMoney(one.total), isNumber: true },
];

export default function DocumentsOfOrder({ record }: { record: Order }) {
  const { data, error, refetch } = useDocuments(record.id, record.state);
  return (
    <section>
      <h2>{texts.title}</h2>
      <Table name={texts.title} columns={columns} lines={data} empty={texts.none} error={error} again={() => void refetch()} />
    </section>
  );
}
