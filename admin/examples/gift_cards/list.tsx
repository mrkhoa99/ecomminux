import { type Column, Place, showMoney, Table, Title } from "@ecomminux/admin";

interface Card {
  code: string;
  value: { amount: string; currency: string };
}

// A real module asks the shop: useQuery({ queryKey: ["gift_cards"], queryFn: () => ask(shop.GET(...)) })
const cards: Card[] = [{ code: "MUG-1234", value: { amount: "25.00", currency: "EUR" } }];

const columns: Column<Card>[] = [
  { id: "code", title: "Code", cell: (card) => card.code },
  { id: "value", title: "Value", cell: (card) => showMoney(card.value), isNumber: true },
];

export default function GiftCardsPage() {
  return (
    <>
      <Title>Gift cards</Title>
      <Table name="Gift cards" columns={columns} lines={cards} empty="There are no gift cards yet." />
      <Place name="gift_cards.list.panels" record={{ count: cards.length }} />
    </>
  );
}
