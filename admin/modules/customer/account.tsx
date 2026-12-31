/** One customer. */
import { ask, Button, Dialog, Facts, Loading, Place, shop, ShopForm, showTime, Title, Trouble, useChange, useMe, useShopForm } from "@ecomminux/admin";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Link, useParams } from "@tanstack/react-router";
import { useState } from "react";
import { useGroups } from "./groups.ts";
import type { Customer } from "./index.ts";
import { texts } from "./texts.ts";

export default function CustomerPage() {
  const { id = "" }: { id?: string } = useParams({ strict: false });
  const { data, error, refetch } = useQuery({
    queryKey: ["customer.account", id],
    queryFn: () => ask(shop.GET("/v1/admin/customer/accounts/{id}", { params: { path: { id } } })),
  });
  return (
    <>
      {data ? (
        <Shown key={id} customer={data} />
      ) : (
        <>
          <Title>{texts.title}</Title>
          {error ? <Trouble error={error} again={() => void refetch()} /> : <Loading />}
        </>
      )}
      <p>
        <Link to="/customer/accounts">{texts.back}</Link>
      </p>
    </>
  );
}

function Shown({ customer }: { customer: Customer }) {
  const { data: groups } = useGroups();
  const { data: me } = useMe();
  const [isOpen, setOpen] = useState(false);
  const facts = [
    { name: texts.email, value: customer.email },
    { name: texts.group, value: groups?.find((one) => one.id === customer.group)?.name ?? customer.group },
    { name: texts.since, value: showTime(customer.created_at) },
  ];
  return (
    <>
      <Title>{customer.name}</Title>
      <div className="row">
        {me?.permissions.includes("customer.edit") && groups ? <Button onClick={() => setOpen(true)}>{texts.change}</Button> : null}
        <Place name="customer.account.actions" record={customer} />
      </div>
      {isOpen && groups ? <ChangeGroup customer={customer} groups={groups} close={() => setOpen(false)} /> : null}
      <Facts all={facts} />
      <Addresses customer={customer.id} />
      <Place name="customer.account.panels" record={customer} />
    </>
  );
}

function ChangeGroup({ customer, groups, close }: { customer: Customer; groups: readonly { id: string; name: string }[]; close: () => void }) {
  const queries = useQueryClient();
  const change = useChange((group: string, headers) => ask(shop.PUT("/v1/admin/customer/group-members", { headers, body: { group, customers: [customer.id] } })));
  const own = useShopForm(
    { group: customer.group },
    async ({ group }) => {
      await change.mutateAsync(group);
      await queries.invalidateQueries();
    },
    close,
  );
  return (
    <Dialog title={texts.change} close={close}>
      <p>{texts.changeWhy}</p>
      <ShopForm of={own}>
        <own.form.AppField name="group">
          {(field) => <field.ChoiceField label={texts.group} choices={groups.map(({ id, name }) => ({ value: id, label: name }))} />}
        </own.form.AppField>
        <div className="row">
          <Button onClick={close}>{texts.cancel}</Button>
          <own.form.Send>{texts.save}</own.form.Send>
        </div>
      </ShopForm>
    </Dialog>
  );
}

function Addresses({ customer }: { customer: string }) {
  const { data, error, refetch } = useQuery({
    queryKey: ["customer.addresses", customer],
    queryFn: () => ask(shop.GET("/v1/admin/customer/accounts/{id}/addresses", { params: { path: { id: customer } } })),
  });
  return (
    <section>
      <h2>{texts.addresses}</h2>
      {data ? null : error ? <Trouble error={error} again={() => void refetch()} /> : <Loading />}
      {data?.addresses.length === 0 ? <p>{texts.noAddress}</p> : null}
      {data?.addresses.map(({ id, usual, address }) => (
        <section key={id}>
          <h3>{usual ? texts.usual : texts.another}</h3>
          <address>
            {[address.name, address.company, address.street, [address.postcode, address.city, address.region].filter(Boolean).join(" "), address.country]
              .filter(Boolean)
              .map((line, number) => (
                <div key={number}>{line}</div>
              ))}
            {address.phone ? <div>{texts.phone(address.phone)}</div> : null}
          </address>
        </section>
      ))}
    </section>
  );
}
