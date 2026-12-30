/** The board in each state, on the page with all components. */
import { useState } from "react";
import { Board, type Card } from "./board.tsx";

const columns = [
  { id: "ordered", title: "Ordered" },
  { id: "printed", title: "Printed" },
  { id: "sent", title: "Sent" },
];
const start: Card[] = [
  { id: "a", title: "Card for Olga", column: "ordered" },
  { id: "b", title: `A card with a very long text ${"without-any-space".repeat(6)}`, column: "ordered" },
];
const empty = "Nothing here.";

export default function Boards() {
  const [cards, setCards] = useState(start);
  const move = async (card: Card, column: string) => setCards(cards.map((one) => (one.id === card.id ? { ...one, column } : one)));
  const refuse = () => Promise.reject(new Error());
  return (
    <section>
      <h2>Board</h2>
      <Board columns={columns} cards={cards} empty={empty} move={move} />
      <h3>It cannot be moved</h3>
      <Board columns={columns.slice(0, 2)} cards={start.slice(0, 1)} empty={empty} move={refuse} />
      <h3>Without the permission</h3>
      <Board columns={columns.slice(0, 2)} cards={start.slice(0, 1)} empty={empty} />
      <h3>Loading, and an error</h3>
      <Board columns={columns} cards={undefined} empty={empty} />
      <Board columns={columns} cards={undefined} empty={empty} error={new Error()} again={() => undefined} />
    </section>
  );
}
