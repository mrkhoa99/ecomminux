/** The list of staff. Changing them comes with its own spec. */
import type { components } from "@ecomminux/client";
import { useInfiniteQuery } from "@tanstack/react-query";
import { useMemo } from "react";
import { type Column, Table, Title } from "../components/index.ts";
import { ask, shop } from "../shop.ts";
import { texts } from "../texts/index.ts";

type Person = components["schemas"]["AccessListedStaff"];

const state = (person: Person) => {
  if (!person.active) return texts.staff.off;
  return person.has_password ? texts.staff.active : texts.staff.invited;
};

const columns: Column<Person>[] = [
  { id: "name", title: texts.staff.name, cell: (person) => person.name },
  { id: "email", title: texts.staff.email, cell: (person) => person.email ?? "–" },
  { id: "roles", title: texts.staff.roles, cell: (person) => person.roles.map((role) => role.name).join(", ") || "–" },
  { id: "state", title: texts.staff.state, cell: state },
];

export default function StaffPage() {
  const staff = useInfiniteQuery({
    queryKey: ["staff"],
    queryFn: ({ pageParam }) => {
      const query = pageParam ? { limit: 50, after: pageParam } : { limit: 50 };
      return ask(shop.GET("/v1/admin/access/staff", { params: { query } }));
    },
    initialPageParam: "",
    getNextPageParam: (page) => page.next,
  });
  const lines = useMemo(() => staff.data?.pages.flatMap((page) => page.items), [staff.data]);
  return (
    <>
      <Title>{texts.staff.title}</Title>
      <Table
        name={texts.staff.title}
        columns={columns}
        lines={lines}
        empty={texts.staff.empty}
        error={staff.error}
        again={() => void staff.refetch()}
        more={staff.hasNextPage ? () => void staff.fetchNextPage() : undefined}
        busy={staff.isFetchingNextPage}
      />
    </>
  );
}
