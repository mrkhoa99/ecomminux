/** Staff ask about their orders, and the agent answers with a report of now. */
import { Button, Message, Safe, sendTo, Title } from "@ecomminux/admin";
import { useQuery } from "@tanstack/react-query";
import { useEffect, useRef, useState } from "react";
import "./chat.css";
import { Report } from "./report.tsx";
import { type Card, events } from "./stream.ts";
import { texts } from "./texts.ts";
import { useVoice } from "./voice.ts";

interface Turn {
  question: string;
  parts: ({ text: string } | { card: Card })[];
  doing: string;
  error: string;
}

/** Words that follow each other are one paragraph. */
function add(parts: Turn["parts"], text: string): Turn["parts"] {
  const last = parts.at(-1);
  return last && "text" in last ? [...parts.slice(0, -1), { text: last.text + text }] : [...parts, { text }];
}

export default function AssistantPage() {
  const about = useQuery({ queryKey: ["assistant.about"], queryFn: async (): Promise<{ scripted: boolean; voice: boolean }> => (await fetch("/agent/about")).json(), retry: false });
  const [turns, setTurns] = useState<Turn[]>([]);
  const [text, setText] = useState("");
  const [running, setRunning] = useState<AbortController | null>(null);
  const conversation = useRef<string>(undefined);
  const end = useRef<HTMLDivElement>(null);
  const field = useRef<HTMLTextAreaElement>(null);
  useEffect(() => {
    if (turns.length > 0) end.current?.scrollIntoView({ block: "end", behavior: matchMedia("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth" });
  }, [turns]);
  const ending = useRef(running);
  ending.current = running;
  useEffect(() => () => ending.current?.abort(), []);

  async function ask(question: string) {
    if (!question.trim() || running) return;
    const control = new AbortController();
    const change = (own: (turn: Turn) => Partial<Turn>) => setTurns((all) => all.map((one, place) => (place === all.length - 1 ? { ...one, ...own(one) } : one)));
    setRunning(control);
    setText("");
    setTurns((all) => [...all, { question, parts: [], doing: "…", error: "" }]);
    try {
      const answer = await sendTo("/agent/staff", { text: question, conversation: conversation.current }, control.signal);
      if (!answer.ok || !answer.body) {
        const { message } = (await answer.json().catch(() => ({}))) as { message?: string };
        if (answer.status === 404) conversation.current = undefined;
        change(() => ({ error: message ?? texts.broken }));
        return;
      }
      for await (const event of events(answer.body)) {
        if ("conversation" in event) conversation.current = event.conversation;
        else if ("text" in event) change(({ parts }) => ({ parts: add(parts, event.text), doing: "" }));
        else if ("card" in event) change(({ parts }) => ({ parts: [...parts, { card: event.card }] }));
        else if ("doing" in event) change(() => ({ doing: event.doing }));
        else if ("error" in event) change(() => ({ error: event.error }));
      }
    } catch {
      if (!control.signal.aborted) change(() => ({ error: texts.broken }));
    } finally {
      change(() => ({ doing: "" }));
      setRunning(null);
      field.current?.focus();
    }
  }
  const voice = useVoice(setText, (said) => void ask(said), texts.likely);
  const isListening = voice.state !== "off";
  const begin = () => {
    running?.abort();
    conversation.current = undefined;
    setTurns([]);
  };
  return (
    <div className="assistant">
      <Title>{texts.title}</Title>
      {about.data ? <p className={about.data.scripted ? "assistant-preview" : "hint"}>{about.data.scripted ? texts.preview : texts.ai}</p> : null}
      {about.error ? <Message kind="bad">{texts.broken}</Message> : null}
      {turns.length === 0 ? (
        <div className="assistant-hello">
          <h2>{texts.hello}</h2>
          <p>{texts.how}</p>
          <div className="row">
            {texts.ideas.map((idea) => (
              <Button key={idea} onClick={() => void ask(idea)}>
                {idea}
              </Button>
            ))}
          </div>
        </div>
      ) : null}
      <ol className="assistant-turns" aria-live="polite" aria-busy={!!running}>
        {turns.map((turn, place) => (
          <li key={place}>
            <p className="assistant-question">
              <span className="unseen">{texts.you}: </span>
              {turn.question}
            </p>
            <div className="assistant-answer">
              {turn.parts.map((part, own) =>
                "text" in part ? (
                  <p key={own}>{part.text}</p>
                ) : (
                  <Safe key={own} broken={<Message kind="bad">{texts.broken}</Message>}>
                    <Report card={part.card} />
                  </Safe>
                ),
              )}
              {turn.doing ? <p className="assistant-doing">{turn.doing}</p> : null}
              {turn.error ? <Message kind="bad">{turn.error}</Message> : null}
            </div>
          </li>
        ))}
      </ol>
      <div ref={end} className="assistant-end" />
      {voice.problem ? <Message kind="bad">{voice.problem === "refused" ? texts.refused : texts.noVoice}</Message> : null}
      <form
        className="assistant-ask"
        onSubmit={(event) => {
          event.preventDefault();
          void ask(text);
        }}
      >
        <textarea
          ref={field}
          aria-label={texts.question}
          placeholder={voice.state === "on" ? texts.listening : voice.state === "loading" ? texts.loading : texts.question}
          readOnly={isListening}
          rows={1}
          maxLength={2000}
          value={text}
          onChange={(event) => setText(event.target.value)}
          onKeyDown={(event) => {
            // While somebody writes Vietnamese or Japanese, the enter key chooses a word.
            if (event.key !== "Enter" || event.shiftKey || event.nativeEvent.isComposing) return;
            event.preventDefault();
            void ask(text);
          }}
        />
        {about.data?.voice && !running ? (
          <Button data-on={isListening} onClick={voice.toggle}>
            {isListening ? texts.stop : texts.speak}
          </Button>
        ) : null}
        {running ? <Button onClick={() => running.abort()}>{texts.stop}</Button> : isListening ? null : <Button type="submit">{texts.send}</Button>}
        {turns.length > 0 ? <Button onClick={begin}>{texts.again}</Button> : null}
      </form>
    </div>
  );
}
