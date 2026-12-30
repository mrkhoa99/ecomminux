import type { ExampleProduct } from "@ecomminux/admin";

export default function CanBeGiftCard({ record }: { record: ExampleProduct }) {
  return Number(record.price.amount) < 100 ? "Yes" : "No";
}
