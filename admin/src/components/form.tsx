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

type TextProps = FieldProps & Pick<ComponentProps<"input">, "type" | "autoComplete" | "inputMode" | "spellCheck">;

function TextField({ label, hint, ...input }: TextProps) {
  const field = useFieldContext<string>();
  const { control, notes } = useField(hint ? { label, hint } : { label }, field.name);
  return (
    <div className="field">
      <label htmlFor={control.id}>{label}</label>
      <input
        type="text"
        {...input}
        {...control}
        value={field.state.value}
        onChange={(event) => field.handleChange(event.target.value)}
        onBlur={field.handleBlur}
      />
      {notes}
    </div>
  );
}

function ChoiceField({ label, hint, choices }: FieldProps & { choices: { value: string; label: string }[] }) {
  const field = useFieldContext<string>();
  const { control, notes } = useField(hint ? { label, hint } : { label }, field.name);
  return (
    <div className="field">
      <label htmlFor={control.id}>{label}</label>
      <select {...control} value={field.state.value} onChange={(event) => field.handleChange(event.target.value)}>
        {choices.map((one) => (
          <option key={one.value} value={one.value}>
            {one.label}
          </option>
        ))}
      </select>
      {notes}
    </div>
  );
}

function CheckField({ label, hint }: FieldProps) {
  const field = useFieldContext<boolean>();
  const { control, notes } = useField(hint ? { label, hint } : { label }, field.name);
  return (
    <div className="field">
      <label className="check">
        <input
          type="checkbox"
          {...control}
          checked={field.state.value}
          onChange={(event) => field.handleChange(event.target.checked)}
        />
        {label}
      </label>
      {notes}
    </div>
  );
}

function Send({ children }: { children: ReactNode }) {
  const form = useFormContext();
  return (
    <form.Subscribe selector={(state) => state.isSubmitting}>
      {(busy) => (
        <Button type="submit" kind="main" busy={busy}>
          {children}
        </Button>
      )}
    </form.Subscribe>
  );
}

const { useAppForm } = createFormHook({
  fieldContext,
  formContext,
  fieldComponents: { TextField, ChoiceField, CheckField },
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
  return { form, error, saves };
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
}

export function ShopForm({ of: { form, error, saves }, children }: ShopFormProps) {
  const own = useRef<HTMLFormElement>(null);
  const top = useRef<HTMLDivElement>(null);
  const [isAtFields, setAtFields] = useState(false);
  // Whoever cannot see the page is told where the problem is.
  useEffect(() => {
    const wrong = own.current?.querySelector<HTMLElement>("[aria-invalid=true]");
    setAtFields(!!wrong);
    if (error) (wrong ?? top.current)?.focus();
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
        {error && (!isAtFields || error instanceof PartsNotSaved) ? <Trouble error={error} /> : null}
      </div>
      <Problems.Provider value={error}>
        <Saves.Provider value={saves}>
          <form.AppForm>{children}</form.AppForm>
        </Saves.Provider>
      </Problems.Provider>
    </form>
  );
}
