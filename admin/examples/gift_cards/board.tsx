/** An example of a component of a module: things that go through steps. `boards.tsx` shows it in each state. */
import { Button, Loading, Message, Trouble } from "@ecomminux/admin";
import { useEffect, useRef, useState } from "react";
import "./board.css";

export interface Card {
  id: string;
  title: string;
  /** The `id` of its column. */
  column: string;
}

interface BoardProps {
  columns: readonly { id: string; title: string }[];
  /** `undefined` while they are loading. */
  cards: readonly Card[] | undefined;
  /** Is shown in a column without cards. */
  empty: string;
  /** Without it, nothing can be moved, for people without the permission. */
  move?: (card: Card, column: string) => Promise<unknown>;
  error?: unknown;
  again?: () => void;
}

export function Board({ columns, cards, empty, move, error, again }: BoardProps) {
  const [moving, setMoving] = useState<string>();
  const [moved, setMoved] = useState<{ id: string; text: string }>();
  const [refused, setRefused] = useState<unknown>();
  const board = useRef<HTMLDivElement>(null);
  // The card is drawn again in its new column, and the keyboard must not lose its place.
  useEffect(() => {
    if (moved) board.current?.querySelector<HTMLElement>(`[data-card="${CSS.escape(moved.id)}"]`)?.focus();
  }, [moved]);
  if (!cards) return error ? <Trouble error={error} {...(again ? { again } : {})} /> : <Loading />;

  const start = async (card: Card, to: { id: string; title: string }) => {
    if (!move) return;
    setMoving(card.id);
    setRefused(undefined);
    setMoved(undefined);
    try {
      await move(card, to.id);
      setMoved({ id: card.id, text: `“${card.title}” is now in “${to.title}”.` });
    } catch (error) {
      setRefused(error);
    } finally {
      setMoving(undefined);
    }
  };
  return (
    <>
      {error || refused ? <Trouble error={error ?? refused} {...(error && again ? { again } : {})} /> : null}
      {moved ? <Message kind="good">{moved.text}</Message> : null}
      <div className="gift-cards-board" ref={board}>
        {columns.map((column, place) => {
          const own = cards.filter((card) => card.column === column.id);
          const next = columns[place + 1];
          return (
            <section key={column.id} aria-label={column.title}>
              <h3>
                {column.title} ({own.length})
              </h3>
              {own.length === 0 ? <p className="hint">{empty}</p> : null}
              <ul>
                {own.map((card) => (
                  <li key={card.id} data-card={card.id} tabIndex={-1}>
                    <div>{card.title}</div>
                    {move && next ? (
                      <Button busy={moving === card.id} aria-label={`Move “${card.title}” to “${next.title}”`} onClick={() => void start(card, next)}>
                        To “{next.title}”
                      </Button>
                    ) : null}
                  </li>
                ))}
              </ul>
            </section>
          );
        })}
      </div>
    </>
  );
}
