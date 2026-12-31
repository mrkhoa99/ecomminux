/** Forms. A problem of the API is shown at its field, and what somebody has written stays. */
import { createFormHook, createFormHookContexts } from "@tanstack/react-form";
import {
  type ComponentProps,
  type ComponentType,
  createContext,
  type PropsWithChildren,
  type ReactNode,
  useContext,
  useEffect,
  useId,
  useLayoutEffect,
  useRef,
  useState,
} from "react";
import { Refused } from "../shop.ts";
import { Button, PartsNotSaved, Trouble } from "./basic.tsx";

const { fieldContext, formContext, useFieldContext, useFormContext } = createFormHookContexts();

/** What the API said about the last attempt. */
const Problems = createContext<unknown>(undefined);

/** Saves something of a module together with the form around it. Says if it worked. */
type Save = () => Promise<boolean>;
const Saves = createContext<Set<Save> | undefined>(undefined);

interface FieldProps {
  label: string;
  hint?: string;
  /** In a table, where the column says it. A screen reader still reads the label. */
  isInTable?: boolean;
}

/** The label, the hint and the problem around a control, connected for screen readers. */
function useField({ hint }: FieldProps, name: string) {
  const id = useId();
  const error = useContext(Problems);
  const problems = error instanceof Refused ? (error.problem.problems ?? []) : [];
  const problem = problems.find((one) => one.field === name)?.message;
  const about = [hint ? `${id}-hint` : "", problem ? `${id}-problem` : ""].filter(Boolean).join(" ");
  const control = { id, name, "aria-invalid": !!problem, ...(about ? { "aria-describedby": about } : {}) };
  const notes = (
    <>
      {hint ? (
        <p className="hint" id={`${id}-hint`}>
          {hint}
        </p>
      ) : null}
      {problem ? (
        <p className="problem" id={`${id}-problem`}>
          {problem}
        </p>
      ) : null}
    </>
  );
  return { control, notes };
}

/** The parts of a label and its field that all kinds have in common. */
function Around({ of, id, notes, children }: { of: FieldProps; id: string; notes: ReactNode; children: ReactNode }) {
  return (
    <div className={of.isInTable ? "field in-table" : "field"}>
      <label htmlFor={id} className={of.isInTable ? "unseen" : undefined}>
        {of.label}
      </label>
      {children}
      {notes}
    </div>
  );
}

type TextProps = FieldProps & Pick<ComponentProps<"input">, "type" | "autoComplete" | "inputMode" | "spellCheck">;

function TextField({ label, hint, isInTable, ...input }: TextProps) {
  const field = useFieldContext<string>();
  const own = { label, ...(hint ? { hint } : {}), ...(isInTable ? { isInTable } : {}) };
  const { control, notes } = useField(own, field.name);
  return (
    <Around of={own} id={control.id} notes={notes}>
      <input
        type="text"
        {...input}
        {...control}
        value={field.state.value}
        onChange={(event) => field.handleChange(event.target.value)}
        onBlur={field.handleBlur}
      />
    </Around>
  );
}

/** For more than one line. */
function LongTextField(own: FieldProps) {
  const field = useFieldContext<string>();
  const { control, notes } = useField(own, field.name);
  return (
    <Around of={own} id={control.id} notes={notes}>
      <textarea {...control} rows={5} value={field.state.value} onChange={(event) => field.handleChange(event.target.value)} />
    </Around>
  );
}

type Choices = readonly { value: string; label: string }[];

function ChoiceField({ choices, ...own }: FieldProps & { choices: Choices }) {
  const field = useFieldContext<string>();
  const { control, notes } = useField(own, field.name);
  return (
    <Around of={own} id={control.id} notes={notes}>
      <select {...control} value={field.state.value} onChange={(event) => field.handleChange(event.target.value)}>
        {choices.map((one) => (
          <option key={one.value} value={one.value}>
            {one.label}
          </option>
        ))}
      </select>
    </Around>
  );
}

/** Any number of choices. The value is the list of the chosen ones. */
function ChoicesField({ choices, ...own }: FieldProps & { choices: Choices }) {
  const field = useFieldContext<string[]>();
  const { control, notes } = useField(own, field.name);
  const { id, name, ...about } = control;
  const chosen = new Set(field.state.value);
  const change = (value: string, isChosen: boolean) =>
    field.handleChange(choices.map((one) => one.value).filter((one) => (one === value ? isChosen : chosen.has(one))));
  return (
    <fieldset className="field" aria-describedby={about["aria-describedby"]}>
      <legend>{own.label}</legend>
      {choices.map((one, place) => (
        <label key={one.value} className="check">
          <input
            type="checkbox"
            id={place === 0 ? id : undefined}
            name={name}
            aria-invalid={about["aria-invalid"]}
            checked={chosen.has(one.value)}
            onChange={(event) => change(one.value, event.target.checked)}
          />
          {one.label}
        </label>
      ))}
      {notes}
    </fieldset>
  );
}

function CheckField({ label, hint, isInTable }: FieldProps) {
  const field = useFieldContext<boolean>();
  const { control, notes } = useField(hint ? { label, hint } : { label }, field.name);
  return (
    <div className={isInTable ? "field in-table" : "field"}>
      <label className="check">
        <input
          type="checkbox"
          {...control}
          checked={field.state.value}
          onChange={(event) => field.handleChange(event.target.checked)}
        />
        <span className={isInTable ? "unseen" : undefined}>{label}</span>
      </label>
      {notes}
    </div>
  );
}

function Send({ children, kind = "main" }: { children: ReactNode; kind?: "main" | "other" }) {
  const form = useFormContext();
  return (
    <form.Subscribe selector={(state) => state.isSubmitting}>
      {(busy) => (
        <Button type="submit" kind={kind} busy={busy}>
          {children}
        </Button>
      )}
    </form.Subscribe>
  );
}

const { useAppForm } = createFormHook({
  fieldContext,
  formContext,
  fieldComponents: { TextField, LongTextField, ChoiceField, ChoicesField, CheckField },
  formComponents: { Send },
});

/**
 * `send` throws what the API refuses. A form is sent once at a time. `done` comes after the fields that modules added are saved
 * too, so say there that it is done, or leave the page.
 */
export function useShopForm<Values>(start: Values, send: (values: Values) => Promise<unknown>, done?: () => void) {
  const [saves] = useState(() => new Set<Save>());
  const [error, setError] = useState<unknown>();
  const form = useAppForm({
    defaultValues: start,
    onSubmit: async ({ value }) => {
      setError(undefined);
      try {
        await send(value);
        let isSaved = true;
        for (const save of saves) isSaved = (await save()) && isSaved;
        if (!isSaved) throw new PartsNotSaved();
        done?.();
      } catch (error) {
        setError(error);
      }
    },
  });
  /** Takes the message away, for example after the page has loaded something new. */
  const clear = () => setError(undefined);
  return { form, error, saves, clear };
}

/** Like `useShopForm`, for fields that a module adds to the form of a page. `send` runs after the page itself is saved. */
export function usePartForm<Values>(start: Values, send: (values: Values) => Promise<unknown>) {
  const around = useContext(Saves);
  const isDone = useRef(false);
  const own = useShopForm(start, send, () => {
    isDone.current = true;
  });
  const { form } = own;
  useEffect(() => {
    const save = async () => {
      isDone.current = false;
      await form.handleSubmit();
      return isDone.current;
    };
    around?.add(save);
    return () => void around?.delete(save);
  }, [around, form]);
  return own;
}

/** Around the fields of `usePartForm`. The page has the form and its button. */
export function PartForm({ of: { form, error }, children }: Pick<ShopFormProps, "of" | "children">) {
  const isAtField = error instanceof Refused && !!error.problem.problems?.length;
  return (
    <Problems.Provider value={error}>
      {error && !isAtField ? <Trouble error={error} /> : null}
      <form.AppForm>{children}</form.AppForm>
    </Problems.Provider>
  );
}

interface ShopFormProps {
  of: { form: { handleSubmit: () => Promise<unknown>; AppForm: ComponentType<PropsWithChildren> }; error: unknown; saves: Set<Save> };
  children: ReactNode;
  /** Shows everything, and nothing can be changed. */
  isLocked?: boolean;
}

/** What the API said about fields that begin with this name, for what is not a field itself. */
export function useProblems(name: string): readonly { field: string; message: string }[] {
  const error = useContext(Problems);
  const problems = error instanceof Refused ? (error.problem.problems ?? []) : [];
  return problems.filter((one) => one.field.startsWith(name));
}

export function ShopForm({ of: { form, error, saves }, children, isLocked = false }: ShopFormProps) {
  const own = useRef<HTMLFormElement>(null);
  const top = useRef<HTMLDivElement>(null);
  const [isAtFields, setAtFields] = useState(false);
  // Whoever cannot see the page is told where the problem is. Before the browser draws, so that the message above the fields never flashes.
  useLayoutEffect(() => {
    const look = () => own.current?.querySelector<HTMLElement>("[aria-invalid=true]");
    const show = (wrong: HTMLElement | null | undefined) => {
      setAtFields(!!wrong);
      if (error) (wrong ?? top.current)?.focus();
    };
    const wrong = look();
    show(wrong);
    if (!error || wrong) return;
    // A long table draws the line with the problem a moment later.
    const later = setTimeout(() => look() && show(look()), 150);
    return () => clearTimeout(later);
  }, [error]);
  return (
    <form
      ref={own}
      noValidate
      onSubmit={(event) => {
        event.preventDefault();
        event.stopPropagation();
        void form.handleSubmit();
      }}
    >
      <div ref={top} tabIndex={-1}>
        {error && (!isAtFields || error instanceof PartsNotSaved) ? <Trouble error={error} withReasons /> : null}
      </div>
      <Problems.Provider value={error}>
        <Saves.Provider value={saves}>
          <form.AppForm>
            <fieldset className="whole" disabled={isLocked}>
              {children}
            </fieldset>
          </form.AppForm>
        </Saves.Provider>
      </Problems.Provider>
    </form>
  );
}
