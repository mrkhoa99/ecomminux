export default function GiftCardPanel({ record }: { record: { name: string; variants: unknown[] } }) {
  return (
    <section>
      <h2>Gift cards</h2>
      <p>
        None were sold for {record.name}, which has {record.variants.length} variants.
      </p>
    </section>
  );
}
