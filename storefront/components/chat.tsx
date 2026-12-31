"use client";
/** The agent of the shop. It can fill the cart and prepare an order. Only the button of the shopper orders. */
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { type FormEvent, useEffect, useRef, useState } from "react";
import { ProductCard } from "./card.tsx";
import { cartKey } from "./cart.tsx";
import { useVoice } from "./voice.ts";
import { channel, type Listed, type Money, showMoney, visitorOf } from "./shop.ts";

interface Line {
  variant: string;
  name: string;
  options: Record<string, string>;
  image: string | null;
  quantity: number;
  total: Money | null;
  problem: string | null;
}
interface Totals {
  lines: Line[];
  goods: Money;
  discount: Money;
  shipping: Money | null;
  tax: Money | null;
  total: Money | null;
  prices_include_tax: boolean | null;
}
type Card = { kind: "products"; products: Listed[] } | ({ kind: "cart" } & Totals) | ({ kind: "order"; offer: string; payments: { provider: string; name: string }[] } & Totals);
type Part = { text: string } | { card: Card };
interface Turn {
  question: string;
  parts: Part[];
  doing: string;
  error: string;
}
type Event = { conversation: string } | { text: string } | { doing: string } | { card: Card } | { error: string } | { done: true };

const ideas = ["I need a gift under 40 dollars", "Show me your mugs", "What is new?"];
const broken = "The agent does not answer. You can still order on the pages of the shop.";

async function* events(body: ReadableStream<Uint8Array>): AsyncGenerator<Event> {
  const reader = body.getReader();
  const decoder = new TextDecoder();
  let rest = "";
  for (;;) {
    const { done, value } = await reader.read();
    if (done) return;
    const parts = (rest + decoder.decode(value, { stream: true })).split("\n\n");
    rest = parts.pop() ?? "";
    for (const part of parts) yield JSON.parse(part.replace(/^data: /, "")) as Event;
  }
}
const send = async (path: string, body: unknown) =>
  fetch(path, { method: "POST", headers: { "Content-Type": "application/json", Visitor: await visitorOf() }, body: JSON.stringify(body) });

export function Chat() {
  const queries = useQueryClient();
  const about = useQuery({ queryKey: ["agent"], queryFn: async (): Promise<{ scripted: boolean; voice: boolean }> => (await fetch("/agent/about")).json(), retry: false });
  const [turns, setTurns] = useState<Turn[]>([]);
  const [text, setText] = useState("");
  const [isBusy, setBusy] = useState(false);
  const [isOpen, setOpen] = useState(false);
  const conversation = useRef<string | undefined>(undefined);
  const list = useRef<HTMLOListElement>(null);
  const toEnd = () => {
    const isCalm = matchMedia("(prefers-reduced-motion: reduce)").matches;
    list.current?.scrollTo({ top: list.current.scrollHeight, behavior: isCalm ? "auto" : "smooth" });
  };
  useEffect(toEnd, [turns]);

  async function ask(question: string) {
    if (!question.trim() || isBusy) return;
    const change = (own: (turn: Turn) => Partial<Turn>) => setTurns((all) => all.map((one, place) => (place === all.length - 1 ? { ...one, ...own(one) } : one)));
    setBusy(true);
    setText("");
    setTurns((all) => [...all, { question, parts: [], doing: "…", error: "" }]);
    try {
      const answer = await send("/agent/shopper", { text: question, channel, conversation: conversation.current });
      if (!answer.ok || !answer.body) {
        const { message } = (await answer.json().catch(() => ({}))) as { message?: string };
        if (answer.status === 404) conversation.current = undefined;
        return change(() => ({ error: message ?? broken }));
      }
      for await (const event of events(answer.body)) {
        if ("conversation" in event) conversation.current = event.conversation;
        else if ("card" in event) {
          change(({ parts }) => ({ parts: [...parts, { card: event.card }] }));
          void queries.invalidateQueries({ queryKey: cartKey });
        } else if ("doing" in event) change(() => ({ doing: event.doing }));
        else if ("error" in event) change(() => ({ error: event.error }));
        else if ("text" in event) {
          change(({ parts }) => {
            const last = parts.at(-1);
            const own = last && "text" in last ? [...parts.slice(0, -1), { text: last.text + event.text }] : [...parts, { text: event.text }];
            return { parts: own, doing: "" };
          });
        }
      }
    } catch {
      change(() => ({ error: broken }));
    } finally {
      change(() => ({ doing: "" }));
      setBusy(false);
    }
  }
  const shown = turns.flatMap((turn) => turn.parts.flatMap((part) => ("card" in part && part.card.kind === "products" ? part.card.products.map((one) => one.name) : [])));
  const voice = useVoice(setText, (said) => void ask(said), [...new Set(shown)].join(", "));
  const isListening = voice.state !== "off";
  const spoken = isListening ? text : "";
  useEffect(() => {
    if (spoken) toEnd();
  }, [spoken]);
  // Only the newest one can be ordered.
  const offers = turns.flatMap((turn) => turn.parts.flatMap((part) => ("card" in part && part.card.kind !== "products" ? [part.card] : [])));
  return (
    <>
      <button type="button" className="main open-chat" aria-expanded={isOpen} aria-controls="chat" onClick={() => setOpen(!isOpen)}>
        {isOpen ? "Close" : "Ask our agent"}
      </button>
      <aside id="chat" className="chat" data-open={isOpen} aria-label="Agent">
        <header>
          <h2>Ask our agent</h2>
          {about.data ? <p className={about.data.scripted ? "preview" : "small"}>{about.data.scripted ? "Scripted preview: prepared sentences, no AI model yet. Products and orders are real in this demo shop." : "An AI agent. It can be wrong, so check your order before you place it."}</p> : null}
          {about.error ? <p className="small">{broken}</p> : null}
        </header>
        <ol ref={list} aria-live="polite" aria-busy={isBusy} tabIndex={0} aria-label="Conversation">
          {turns.length === 0 && !spoken ? (
            <li className="hello">
              <p>Tell me what you are looking for. I find it, put it into your cart, and prepare your order.</p>
              {ideas.map((idea) => (
                <button type="button" key={idea} onClick={() => void ask(idea)}>
                  {idea}
                </button>
              ))}
            </li>
          ) : null}
          {turns.map((turn, place) => (
            <li key={place}>
              <p className="question">{turn.question}</p>
              {turn.parts.map((part, own) =>
                "text" in part ? (
                  <p key={own}>{part.text}</p>
                ) : part.card.kind === "products" ? (
                  <div key={own} className="found">
                    {part.card.products.map((one) => (
                      <ProductCard key={one.id} product={one} />
                    ))}
                  </div>
                ) : (
                  <div key={own} className="totals">
                    <Totals card={part.card} />
                    {part.card.kind === "order" ? <Order card={part.card} isNewest={offers.at(-1) === part.card} conversation={conversation.current ?? ""} /> : null}
                  </div>
                ),
              )}
              {turn.doing ? <p className="small">{turn.doing}</p> : null}
              {turn.error ? <p className="bad" role="alert">{turn.error}</p> : null}
            </li>
          ))}
          {spoken ? (
            <li>
              <p className="hearing">{spoken}</p>
            </li>
          ) : null}
        </ol>
        {voice.problem ? <p className="bad" role="alert">{voice.problem === "refused" ? "The browser does not give the microphone." : "Speaking does not work here. Please type."}</p> : null}
        <form
          className="ask"
          onSubmit={(event) => {
            event.preventDefault();
            void ask(text);
          }}
        >
          <input aria-label="Your message" placeholder={voice.state === "on" ? "Listening…" : voice.state === "loading" ? "One moment…" : "Your message"} readOnly={isListening} value={isListening ? "" : text} maxLength={2000} onChange={(event) => setText(event.target.value)} autoComplete="off" />
          {about.data?.voice ? (
            <button type="button" className="speak" data-on={isListening} disabled={isBusy} onClick={voice.toggle}>
              {isListening ? "Stop" : "Speak"}
            </button>
          ) : null}
          {isListening ? null : (
            <button type="submit" className="main" disabled={isBusy}>
              Send
            </button>
          )}
        </form>
      </aside>
    </>
  );
}

function Totals({ card }: { card: Totals }) {
  if (card.lines.length === 0) return <p>Your cart is empty.</p>;
  const amounts: [string, Money | null][] = [
    ["Products", card.goods],
    ["Discount", Number(card.discount.amount) === 0 ? null : card.discount],
    ["Delivery", card.shipping],
    [card.prices_include_tax ? "Tax, already in the prices" : "Tax", card.tax],
  ];
  return (
    <>
      <ul>
        {card.lines.map((one) => (
          <li key={one.variant}>
            {one.image ? <img src={one.image} alt="" /> : null}
            <span>
              {one.quantity} × {one.name}
              <span className="small">{Object.values(one.options).join(", ")}</span>
              {one.problem ? <span className="bad">Not available in this quantity</span> : null}
            </span>
            <span className="amount">{one.total ? showMoney(one.total) : "–"}</span>
          </li>
        ))}
      </ul>
      {card.total ? (
        <dl>
          {amounts.map(([name, amount]) => (amount ? <div key={name}><dt>{name}</dt><dd>{showMoney(amount)}</dd></div> : null))}
          <div className="sum"><dt>Total</dt><dd>{showMoney(card.total)}</dd></div>
        </dl>
      ) : null}
    </>
  );
}

function Order({ card, isNewest, conversation }: { card: Extract<Card, { kind: "order" }>; isNewest: boolean; conversation: string }) {
  const queries = useQueryClient();
  const [order, setOrder] = useState<{ number: string; state: string } | null>(null);
  const [error, setError] = useState("");
  const [isBusy, setBusy] = useState(false);
  if (order) {
    const says = { confirmed: "Thank you, your order is confirmed.", pending: "Thank you. Your order waits for the payment.", cancelled: "Your order was cancelled." }[order.state];
    return (
      <p className="thanks" role="status">
        <strong>{says ?? "Thank you for your order."}</strong> Its number is {order.number}.
      </p>
    );
  }
  if (!isNewest || !card.total) return <p className="small">There is a newer version of this order.</p>;
  async function place(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setBusy(true);
    setError("");
    try {
      const answer = await send("/agent/shopper/order", { ...Object.fromEntries(new FormData(event.currentTarget)), conversation, offer: card.offer });
      const own = (await answer.json()) as { number: string; state: string; message?: string };
      if (answer.ok) {
        setOrder(own);
        void queries.invalidateQueries({ queryKey: cartKey });
      } else setError(own.message ?? broken);
    } catch {
      setError("The shop has not answered. Place it again: you never get two orders.");
    } finally {
      setBusy(false);
    }
  }
  return (
    <form className="contact" onSubmit={(event) => void place(event)}>
      <p className="small">This goes to the shop only, and not to the agent.</p>
      <label>Name<input name="name" autoComplete="name" required maxLength={200} /></label>
      <label>Email address<input name="email" type="email" autoComplete="email" required maxLength={200} /></label>
      <label>Street<input name="street" autoComplete="street-address" required maxLength={200} /></label>
      <label>City<input name="city" autoComplete="address-level2" required maxLength={200} /></label>
      <label>
        Payment
        <select name="provider">
          {card.payments.map((one) => (
            <option key={one.provider} value={one.provider}>{one.name}</option>
          ))}
        </select>
      </label>
      {error ? <p className="bad" role="alert">{error}</p> : null}
      <button type="submit" className="main" disabled={isBusy}>
        Place order for {showMoney(card.total)}
      </button>
    </form>
  );
}
