/** An invoice or a credit note, with exactly what the shop has written. The browser prints it. */
import { Button, type Column, Facts, Loading, showMoney, showTime, Table, Title, Trouble } from "@ecomminux/admin";
import { Link, useParams } from "@tanstack/react-router";
import { type Document, useDocuments } from "./documents.ts";
import { texts } from "./texts.ts";

type Line = Document["lines"][number];
type Rate = Document["taxes"][number];

const lines: Column<Line>[] = [
  {
    id: "product",
    title: texts.product,
    cell: (one) => (
      <>
        {one.name}
        <div className="small">{[one.sku, ...Object.entries(one.options).map(([name, value]) => `${name}: ${value}`)].join(", ")}</div>
      </>
    ),
  },
  { id: "pieces", title: texts.pieces, cell: (one) => one.quantity, isNumber: true },
  { id: "total", title: texts.before, cell: (one) => showMoney(one.total), isNumber: true },
  { id: "discount", title: texts.discount, cell: (one) => showMoney(one.discount), isNumber: true },
  { id: "percent", title: texts.percent, cell: (one) => (one.percent === null ? "–" : `${one.percent} %`), isNumber: true },
  { id: "tax", title: texts.tax, cell: (one) => showMoney(one.tax), isNumber: true },
];
const rates: Column<Rate>[] = [
  { id: "percent", title: texts.percent, cell: (one) => `${one.percent} %` },
  { id: "net", title: texts.net, cell: (one) => showMoney(one.net), isNumber: true },
  { id: "tax", title: texts.tax, cell: (one) => showMoney(one.tax), isNumber: true },
  { id: "gross", title: texts.gross, cell: (one) => showMoney(one.gross), isNumber: true },
];

export default function DocumentPage() {
  const { order = "", id = "" }: { order?: string; id?: string } = useParams({ strict: false });
  const { data, error, refetch } = useDocuments(order);
  const found = data?.find((one) => one.id === id);
  return (
    <>
      {found ? (
        <Shown document={found} />
      ) : (
        <>
          <Title>{texts.title}</Title>
          {data ? <p>{texts.unknown}</p> : error ? <Trouble error={error} again={() => void refetch()} /> : <Loading />}
        </>
      )}
      <p className="on-screen">
        <Link to="/sales/orders/$id" params={{ id: order }}>
          {texts.toOrder}
        </Link>
      </p>
    </>
  );
}

function Shown({ document }: { document: Document }) {
  const { buyer, seller } = document;
  const about = [
    { name: texts.date, value: showTime(document.issued_at, document.time_zone ?? undefined) },
    { name: texts.ofOrder, value: document.order_number },
  ];
  const amounts = [
    ...(document.goods ? [{ name: texts.goods, value: showMoney(document.goods) }] : []),
    ...(document.discount ? [{ name: texts.discount, value: showMoney(document.discount) }] : []),
    ...(document.shipping ? [{ name: document.shipping_name ? `${texts.shipping}: ${document.shipping_name}` : texts.shipping, value: showMoney(document.shipping) }] : []),
    { name: texts.net, value: showMoney(document.net) },
    { name: document.prices_include_tax ? texts.taxIncluded : texts.tax, value: showMoney(document.tax) },
    { name: texts.total, value: showMoney(document.total) },
  ];
  return (
    <>
      <Title>{texts.document(texts.kinds[document.kind] ?? document.kind, document.number)}</Title>
      {document.invoice ? <p>{texts.takesBack(document.invoice)}</p> : null}
      <p className="on-screen">
        <Button onClick={() => window.print()}>{texts.print}</Button>
      </p>
      <Facts all={about} />
      <h2>{texts.seller}</h2>
      <Address of={seller} last={texts.taxNumber(seller.tax_number)} />
      <h2>{texts.buyer}</h2>
      <Address of={buyer} />
      {document.lines.length > 0 ? (
        <>
          <h2>{texts.lines}</h2>
          <Table name={texts.lines} columns={lines} lines={document.lines} empty="–" />
        </>
      ) : null}
      <h2>{texts.taxes}</h2>
      <Table name={texts.taxes} columns={rates} lines={document.taxes} empty="–" />
      <h2>{texts.amounts}</h2>
      <Facts all={amounts} />
    </>
  );
}

type Party = Pick<Document["buyer"], "name" | "street" | "city" | "postcode" | "country"> & Partial<Pick<Document["buyer"], "company" | "region">>;

function Address({ of, last }: { of: Party; last?: string }) {
  const place = [of.postcode, of.city, of.region].filter(Boolean).join(" ");
  return (
    <address>
      {[of.name, of.company, of.street, place, of.country, last].filter(Boolean).map((line, number) => (
        <div key={number}>{line}</div>
      ))}
    </address>
  );
}
