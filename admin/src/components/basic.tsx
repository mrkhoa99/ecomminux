import { useBlocker } from "@tanstack/react-router";
import { Component, type ComponentProps, type ReactNode, useEffect, useId, useLayoutEffect, useRef } from "react";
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

/** The page itself is saved, but something that a module added to it is not. */
export class PartsNotSaved extends Error {}

function explain(error: unknown): string {
  if (error instanceof PartsNotSaved) return texts.partsNotSaved;
  if (!(error instanceof Refused)) return texts.noAnswer;
  // The words of the API for this are for programs.
  return error.problem.status === 429 && error.wait ? texts.tooMany(error.wait) : error.problem.detail;
}

/** What is wrong with a question, such as a day in the address of a page. */
const reasons = (error: unknown) => (error instanceof Refused ? [...new Set((error.problem.problems ?? []).map((one) => one.message))] : []);

/** Says what went wrong, for every kind of error. With `again`, something could not be read. A form shows its problems beside the fields.
 * With `withReasons`, there is no field for them, and all of them are listed. */
export function Trouble({ error, again, withReasons = !!again }: { error: unknown; again?: () => void; withReasons?: boolean }) {
  return (
    <Message kind="bad">
      <p>{explain(error)}</p>
      {(withReasons ? reasons(error) : []).map((reason) => (
        <p key={reason}>{reason}</p>
      ))}
      {error instanceof Refused && error.problem.status >= 500 ? (
        <p className="small">{texts.requestNumber(error.problem.request_id)}</p>
      ) : null}
      {again ? <Button onClick={again}>{texts.tryAgain}</Button> : null}
    </Message>
  );
}

/** After a conflict in a form: somebody else has saved something meanwhile. `load` shows what is there now. */
export function Changed({ error, load }: { error: unknown; load: () => void }) {
  if (!(error instanceof Refused) || error.problem.code !== "conflict") return null;
  return (
    <Message kind="bad">
      <p>{texts.changed}</p>
      <Button onClick={load}>{texts.load}</Button>
    </Message>
  );
}

/** Names with their values, such as the amounts of an order. */
export function Facts({ all }: { all: readonly { name: string; value: ReactNode }[] }) {
  return (
    <dl className="facts">
      {all.map(({ name, value }) => (
        <div key={name}>
          <dt>{name}</dt>
          <dd>{value}</dd>
        </div>
      ))}
    </dl>
  );
}

/** Shows `broken` if there is a mistake in the code inside. What is around it works. */
export class Safe extends Component<{ broken: ReactNode; children: ReactNode }, { isBroken: boolean }> {
  override state = { isBroken: false };
  static getDerivedStateFromError() {
    return { isBroken: true };
  }
  override render(): ReactNode {
    return this.state.isBroken ? this.props.broken : this.props.children;
  }
}

export function Loading() {
  return (
    <p className="loading" role="status">
      <span className="spinner" aria-hidden="true" />
      {texts.loading}
    </p>
  );
}

/** An app of one's own says its name in `index.html`: `<meta name="application-name" content="Warehouse" />`. */
const appName = () => document.querySelector<HTMLMetaElement>('meta[name="application-name"]')?.content || texts.admin;

/** The title of a page. It gets the focus on a new page, so that a screen reader begins there. */
export function Title({ children }: { children: string }) {
  const title = useRef<HTMLHeadingElement>(null);
  useEffect(() => {
    document.title = `${children} · ${appName()}`;
    title.current?.focus({ preventScroll: true });
  }, [children]);
  return (
    <h1 ref={title} tabIndex={-1}>
      {children}
    </h1>
  );
}

/** Asks before somebody leaves the page and loses changes. */
export function AskBeforeLeaving({ when }: { when: boolean }) {
  const { status, proceed, reset } = useBlocker({ shouldBlockFn: () => when, enableBeforeUnload: () => when, withResolver: true });
  if (status !== "blocked") return null;
  return (
    <Dialog title={texts.leave.title} close={reset}>
      <p>{texts.leave.why}</p>
      <div className="row">
        <Button onClick={reset}>{texts.leave.stay}</Button>
        <Button kind="danger" onClick={proceed}>
          {texts.leave.leave}
        </Button>
      </div>
    </Dialog>
  );
}

interface PictureProps {
  /** As the API gives it. */
  image: { address: string; text?: string | null; copies: readonly { address: string; width: number }[] } | null | undefined;
  /** `small` is for a line in a list. */
  size: "small" | "large";
}

/** The smallest copy that is sharp. */
export function Picture({ image, size }: PictureProps) {
  if (!image) return <span className={`picture ${size}`} />;
  const copies = image.copies.map((copy) => `${copy.address} ${copy.width}w`).join(", ");
  const width = size === "small" ? "48px" : "160px";
  const set = copies ? { srcSet: copies, sizes: width } : {};
  return <img className={`picture ${size}`} alt={image.text ?? ""} src={image.address} {...set} loading="lazy" />;
}

interface FileButtonProps {
  children: string;
  /** Such as `image/*`. */
  accept: string;
  choose: (files: File[]) => void;
  busy?: boolean;
}

export function FileButton({ children, accept, choose, busy = false }: FileButtonProps) {
  const input = useRef<HTMLInputElement>(null);
  return (
    <>
      <Button busy={busy} onClick={() => input.current?.click()}>
        {children}
      </Button>
      <input
        ref={input}
        type="file"
        aria-label={children}
        hidden
        multiple
        accept={accept}
        onChange={(event) => {
          choose([...(event.target.files ?? [])]);
          // The same file can be chosen again.
          event.target.value = "";
        }}
      />
    </>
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
