export default function CanBeGiftCard({ record }: { record: { name: string } }) {
  return record.name.includes("Mug") ? "Yes" : "No";
}
