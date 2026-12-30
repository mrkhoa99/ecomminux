import { type ExampleProduct, showMoney } from "@ecomminux/admin";

export default function GiftCardPanel({ record }: { record: ExampleProduct }) {
  return (
    <section>
      <h2>Gift card</h2>
      <p>
        A card for “{record.name}” costs {showMoney(record.price)}.
      </p>
    </section>
  );
}
