/** The list of staff. Changing them comes with its own spec. */
import { ask, type Column, type components, shop, Table, Title, useColumns } from "@ecomminux/admin";
import { useInfiniteQuery } from "@tanstack/react-query";
import { useMemo } from "react";
import { texts } from "./texts.ts";

type Person = components["schemas"]["AccessListedStaff"];

const state = (person: Person) => {
  if (!person.active) return texts.off;
  return person.has_password ? texts.active : texts.invited;
};

const columns: Column<Person>[] = [
  { id: "name", title: texts.name, cell: (person) => person.name },
  { id: "email", title: texts.email, cell: (person) => person.email ?? "–" },
  { id: "roles", title: texts.roles, cell: (person) => person.roles.map((role) => role.name).join(", ") || "–" },
  { id: "state", title: texts.state, cell: state },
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
  const all = useColumns("access.staff.columns", columns);
  const lines = useMemo(() => staff.data?.pages.flatMap((page) => page.items), [staff.data]);
  return (
    <>
      <Title>{texts.title}</Title>
      <Table
        name={texts.title}
        columns={all}
        lines={lines}
        empty={texts.empty}
        error={staff.error}
        again={() => void staff.refetch()}
        more={staff.hasNextPage ? () => void staff.fetchNextPage() : undefined}
        busy={staff.isFetchingNextPage}
      />
    </>
  );
}
