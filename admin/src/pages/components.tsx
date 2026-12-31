/** Every component in each state, for developers. */
import { useMemo, useState } from "react";
import { Button, type Column, Dialog, Facts, Loading, Message, ShopForm, Table, Title, Trouble, useShopForm } from "../components/index.ts";
import { Place, useColumns } from "../parts.tsx";
import type { ExampleProduct } from "../places.ts";
import { showMoney, showTime } from "../show.ts";
import { Refused } from "../shop.ts";
import { texts } from "../texts/index.ts";

const own = texts.components;

const mug: ExampleProduct = { name: "Mug", price: { amount: "9.90", currency: "EUR" }, changed: "2026-12-24T09:30:00Z" };
const products = [
  mug,
  { name: "Sofa", price: { amount: "1249.00", currency: "EUR" }, changed: "2026-12-30T17:05:00Z" },
];

const columns: Column<ExampleProduct>[] = [
  { id: "name", title: own.product, cell: (one) => one.name },
  { id: "price", title: own.price, cell: (one) => showMoney(one.price), isNumber: true },
  { id: "changed", title: own.changed, cell: (one) => showTime(one.changed) },
];

function refuse(name: string) {
  if (name.trim()) return;
  const problems = [{ field: "name", code: "required", message: own.wrongWhy }];
  throw new Refused({ title: own.bad, status: 422, detail: own.bad, code: "invalid_input", request_id: "-", problems });
}

function Example() {
  const [isSaved, setSaved] = useState(false);
  const form = useShopForm({ name: "", choice: "first", check: false }, async ({ name }) => {
    setSaved(false);
    refuse(name);
  }, () => setSaved(true));
  const choices = [
    { value: "first", label: own.first },
    { value: "second", label: own.second },
  ];
  return (
    <ShopForm of={form}>
      <form.form.AppField name="name">{(field) => <field.TextField label={own.text} hint={own.textHint} />}</form.form.AppField>
      <form.form.AppField name="choice">
        {(field) => <field.ChoiceField label={own.choice} choices={choices} />}
      </form.form.AppField>
      <form.form.AppField name="check">{(field) => <field.CheckField label={own.check} />}</form.form.AppField>
      <Place name="admin.components.fields" record={mug} />
      <form.form.Send>{own.save}</form.form.Send>
      {isSaved ? <Message kind="good">{own.saved}</Message> : null}
    </ShopForm>
  );
}

export default function ComponentsPage() {
  const [isOpen, setOpen] = useState(false);
  const [filter, setFilter] = useState<{ name?: string }>({});
  const all = useColumns("admin.components.columns", columns);
  const found = useMemo(() => products.filter((one) => one.name.includes(filter.name ?? "")), [filter]);
  return (
    <>
      <Title>{own.title}</Title>
      <p>{own.why}</p>
      <h2>{own.buttons}</h2>
      <div className="row">
        <Button kind="main">{own.main}</Button>
        <Button>{own.other}</Button>
        <Button kind="danger">{own.danger}</Button>
        <Button busy>{own.busy}</Button>
        <Button disabled>{own.switchedOff}</Button>
        <Place name="admin.components.actions" record={mug} />
      </div>
      <h2>{own.messages}</h2>
      <Message>{own.info}</Message>
      <Message kind="good">{own.good}</Message>
      <Message kind="bad">{own.bad}</Message>
      <h2>{own.fields}</h2>
      <Example />
      <h2>{own.tables}</h2>
      <h3>{own.full}</h3>
      <Place name="admin.components.filters" filter={filter} change={(part) => setFilter({ ...filter, ...part })} />
      <Table name={own.full} columns={all} lines={found} empty={own.emptyWhy} />
      <h3>{own.empty}</h3>
      <Table name={own.empty} columns={columns} lines={[]} empty={own.emptyWhy} />
      <h2>{own.facts}</h2>
      <Facts all={[{ name: own.product, value: mug.name }, { name: own.price, value: showMoney(mug.price) }]} />
      <h2>{own.states}</h2>
      <Loading />
      <Trouble error={new Error()} again={() => undefined} />
      <h2>{own.dialogs}</h2>
      <Button onClick={() => setOpen(true)}>{own.open}</Button>
      {isOpen ? (
        <Dialog title={own.question} close={() => setOpen(false)}>
          <p>{own.questionWhy}</p>
          <div className="row">
            <Button onClick={() => setOpen(false)}>{own.cancel}</Button>
            <Button kind="danger" onClick={() => setOpen(false)}>
              {own.remove}
            </Button>
          </div>
        </Dialog>
      ) : null}
      <Place name="admin.components.panels" record={mug} />
    </>
  );
}
