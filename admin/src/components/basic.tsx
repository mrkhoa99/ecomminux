import { type ComponentProps, type ReactNode, useEffect, useId, useLayoutEffect, useRef } from "react";
import { Refused } from "../shop.ts";
import { texts } from "../texts/index.ts";

interface ButtonProps extends Omit<ComponentProps<"button">, "className" | "style"> {
  /** At most one `main` on a page or in a dialog. */
  kind?: "main" | "other" | "danger";
  /** It has been pressed, and the answer is not there yet. */
  busy?: boolean;
}

export function Button({ kind = "other", busy = false, type = "button", onClick, children, ...others }: ButtonProps) {
  // Not `disabled`, because the keyboard would lose its place.
  return (
    <button
      {...others}
      type={type}
      className={`button ${kind}`}
      aria-disabled={busy || undefined}
      onClick={busy ? (event) => event.preventDefault() : onClick}
    >
      {busy ? <span className="spinner" aria-hidden="true" /> : null}
      {children}
    </button>
  );
}

export function Message({ kind = "info", children }: { kind?: "info" | "good" | "bad"; children: ReactNode }) {
  return (
    <div className={`message ${kind}`} role={kind === "bad" ? "alert" : "status"}>
      {children}
    </div>
  );
}

function explain(error: unknown): string {
  if (!(error instanceof Refused)) return texts.noAnswer;
  // The words of the API for this are for programs.
  return error.problem.status === 429 && error.wait ? texts.tooMany(error.wait) : error.problem.detail;
}

/** Says what went wrong, for every kind of error. */
export function Trouble({ error, again }: { error: unknown; again?: () => void }) {
  return (
    <Message kind="bad">
      <p>{explain(error)}</p>
      {error instanceof Refused && error.problem.status >= 500 ? (
        <p className="small">{texts.requestNumber(error.problem.request_id)}</p>
      ) : null}
      {again ? <Button onClick={again}>{texts.tryAgain}</Button> : null}
    </Message>
  );
}

export function Loading() {
  return (
    <p className="loading" role="status">
      <span className="spinner" aria-hidden="true" />
      {texts.loading}
    </p>
  );
}

/** The title of a page. It gets the focus on a new page, so that a screen reader begins there. */
export function Title({ children }: { children: string }) {
  const title = useRef<HTMLHeadingElement>(null);
  useEffect(() => {
    document.title = `${children} · ${texts.admin}`;
    title.current?.focus({ preventScroll: true });
  }, [children]);
  return (
    <h1 ref={title} tabIndex={-1}>
      {children}
    </h1>
  );
}

interface DialogProps {
  title: string;
  /** Without it, the dialog cannot be left. */
  close?: () => void;
  children: ReactNode;
}

/** Asks one question. The browser keeps the keyboard inside, and gives the focus back at the end. */
export function Dialog({ title, close, children }: DialogProps) {
  const dialog = useRef<HTMLDialogElement>(null);
  const name = useId();
  // Before React removes it, because the browser gives the focus back only then.
  useLayoutEffect(() => {
    const own = dialog.current;
    own?.showModal();
    return () => own?.close();
  }, []);
  return (
    <dialog
      ref={dialog}
      aria-labelledby={name}
      onCancel={(event) => {
        event.preventDefault();
        close?.();
      }}
    >
      <h2 id={name}>{title}</h2>
      {children}
    </dialog>
  );
}
