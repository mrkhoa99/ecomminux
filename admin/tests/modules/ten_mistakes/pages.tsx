import { ask, Button, type Column, type components, shop, Table, Title } from "@ecomminux/admin";
import { useQuery } from "@tanstack/react-query";
import { useState } from "react";

type Person = components["schemas"]["AccessListedStaff"];
const columns: Column<Person>[] = [{ id: "name", title: "Name", cell: (one) => one.name }];

function useStaff() {
  return useQuery({ queryKey: ["ten_mistakes"], queryFn: () => ask(shop.GET("/v1/admin/access/staff", { params: { query: { limit: 5 } } })) });
}
function List() {
  const { data, error, refetch } = useStaff();
  return <Table name="Staff" columns={columns} lines={data?.items} empty="Nobody is here." error={error} again={() => void refetch()} />;
}

export const good = () => (
  <>
    <Title>Good</Title>
    <Button kind="main">Add</Button>
    <List />
  </>
);
export function mouse() {
  const [isOpen, setOpen] = useState(false);
  return (
    <>
      <Title>Mouse</Title>
      <div onClick={() => setOpen(!isOpen)}>More about this</div>
      {isOpen ? <p>More</p> : null}
    </>
  );
}
export const wide = () => (
  <>
    <Title>Wide</Title>
    <div style={{ width: "50rem" }}>A plan of the warehouse</div>
  </>
);
export const focus = () => (
  <>
    <Title>Focus</Title>
    <a href="/" style={{ outline: "none" }}>
      Back
    </a>
  </>
);
export const label = () => (
  <>
    <Title>Label</Title>
    <input type="text" />
  </>
);
export const dark = () => (
  <>
    <Title>Dark</Title>
    <p style={{ color: "#333" }}>Only for a light page</p>
  </>
);
export function long() {
  const { data } = useStaff();
  return (
    <>
      <Title>Long</Title>
      <ul>
        {data?.items.map((one) => (
          <li key={one.id} style={{ width: "12rem", overflow: "hidden" }}>
            {one.name}
          </li>
        ))}
      </ul>
    </>
  );
}
export function empty() {
  const { data, error } = useStaff();
  if (data?.items.length === 0) return <Title>Empty</Title>;
  return (
    <>
      <Title>Empty</Title>
      <Table name="Staff" columns={columns} lines={data?.items} empty="" error={error} />
    </>
  );
}
export function loading() {
  const { data, error } = useStaff();
  return (
    <>
      <Title>Loading</Title>
      {data || error ? <Table name="Staff" columns={columns} lines={data?.items} empty="Nobody is here." error={error} /> : null}
    </>
  );
}
export function error() {
  const { data } = useStaff();
  return (
    <>
      <Title>Error</Title>
      <Table name="Staff" columns={columns} lines={data?.items} empty="Nobody is here." />
    </>
  );
}
export const order = () => (
  <>
    <Title>Order</Title>
    <Button>First</Button>
    <Button tabIndex={1}>Second</Button>
  </>
);
