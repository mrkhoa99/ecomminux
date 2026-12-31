/** What the agent shows. All amounts are those of the shop, and nothing is added up here. */
import { type Column, showMoney, showTime, Table } from "@ecomminux/admin";
import { Link } from "@tanstack/react-router";
import { allTimes, type Card, type Sum, type SumsCard } from "./stream.ts";
import { texts } from "./texts.ts";

const day = (text: string, options: Intl.DateTimeFormatOptions) => new Intl.DateTimeFormat("en-GB", { timeZone: "UTC", ...options }).format(new Date(`${text}T00:00:00Z`));

function nameOf(group: string, value: string, line?: Sum): string {
  if (group === "day") return day(value, { weekday: "short", day: "numeric", month: "short" });
  if (group === "week") return day(value, { day: "numeric", month: "short" });
  if (group === "month") return day(`${value}-01`, { month: "long", year: "numeric" });
  if (group === "product") return line?.name ?? value;
  if (group === "state") return texts.states[value] ?? value;
  if (group === "guest") return texts.guests[value] ?? value;
  return value;
}

export function Report({ card }: { card: Card }) {
  return (
    <section className="assistant-report">
      <h3>{card.title}</h3>
      {card.kind === "orders" ? <Orders card={card} /> : card.lines.length === 0 ? <p>{texts.none}</p> : <Sums card={card} />}
    </section>
  );
}

function Sums({ card }: { card: SumsCard }) {
  const [group] = card.by;
  if (card.as === "numbers" && card.lines.length <= 4) return <Numbers card={card} />;
  // More groups or currencies in one picture would compare what cannot be compared.
  const isOne = card.by.length === 1 && new Set(card.lines.map((one) => one.currency)).size === 1;
  if (card.as === "bars" && group && isOne && card.lines.length <= 31) return <Bars card={card} group={group} />;
  return <Lines card={card} />;
}

function Numbers({ card }: { card: SumsCard }) {
  return (
    <div className="assistant-numbers">
      {card.lines.map((one) => (
        <p key={JSON.stringify([one.currency, one.by])}>
          <strong>{showMoney(one.total)}</strong>
          <span>{[...card.by.map((group) => nameOf(group, one.by[group] ?? "", one)), texts.orders(one.orders)].join(" · ")}</span>
        </p>
      ))}
    </div>
  );
}

function Bars({ card, group }: { card: SumsCard; group: string }) {
  const isTime = group === "day" || group === "week" || group === "month";
  const known = new Map(card.lines.map((one) => [one.by[group] ?? "", one]));
  const names = isTime ? allTimes(group, card.from, card.until) : [...known.keys()];
  // Only for the height. What people read is the text of the shop.
  const height = (one: Sum | undefined) => Number(one?.total.amount ?? 0);
  const highest = Math.max(...card.lines.map(height), 1);
  return (
    <ol className="assistant-bars">
      {names.map((name) => {
        const line = known.get(name);
        return (
          <li key={name}>
            <span className="assistant-amount">{line ? showMoney(line.total) : "–"}</span>
            <span className="assistant-bar" style={{ height: `${(height(line) / highest) * 9}rem` }} />
            <span className="small">{nameOf(group, name, line)}</span>
            <span className="small">{texts.orders(line?.orders ?? 0)}</span>
          </li>
        );
      })}
    </ol>
  );
}

function Lines({ card }: { card: SumsCard }) {
  const columns: Column<Sum>[] = [
    ...card.by.map((group) => ({ id: group, title: texts.groups[group] ?? group, cell: (one: Sum) => nameOf(group, one.by[group] ?? "", one) })),
    ...(card.by.includes("product") ? [{ id: "pieces", title: texts.pieces, cell: (one: Sum) => one.quantity, isNumber: true }] : []),
    { id: "orders", title: texts.count, cell: (one) => one.orders, isNumber: true },
    { id: "total", title: texts.total, cell: (one) => showMoney(one.total), isNumber: true },
  ];
  return <Table name={card.title} columns={columns} lines={card.lines} empty={texts.none} />;
}

type Order = Extract<Card, { kind: "orders" }>["orders"][number];
const columns: Column<Order>[] = [
  { id: "number", title: texts.number, cell: (one) => <Link to="/sales/orders/$id" params={{ id: one.id }}>{one.number}</Link> },
  { id: "time", title: texts.time, cell: (one) => showTime(one.created_at, one.time_zone) },
  { id: "state", title: texts.state, cell: (one) => texts.states[one.state] ?? one.state },
  { id: "total", title: texts.total, cell: (one) => showMoney(one.total), isNumber: true },
];
const Orders = ({ card }: { card: Extract<Card, { kind: "orders" }> }) => <Table name={card.title} columns={columns} lines={card.orders} empty={texts.none} />;
