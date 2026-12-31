/** The only way to the API. */
import { connect, type Problem } from "@ecomminux/client";
import { QueryClient, useMutation, useQuery } from "@tanstack/react-query";
import { useRef } from "react";
import { current, sessionEnded, useSession, whenStaffChanges } from "./session.ts";

export const shop = connect({
  address: location.origin,
  key: () => (current()?.ended ? undefined : current()?.key),
  fetch: async (request) => {
    const answer = await fetch(request);
    const key = request.headers.get("Authorization")?.replace("Bearer ", "");
    if (answer.status === 401 && key) sessionEnded(key);
    return answer;
  },
});

/** Sends JSON to another server behind the address of the admin, as the person who is signed in. It must ask the shop who that is. */
export async function sendTo(path: `/${string}`, body: unknown, signal?: AbortSignal): Promise<Response> {
  const key = current()?.key;
  // `//another.example` would be another address.
  if (path.startsWith("//") || !key) throw new Error("only for this address, and with a session");
  const headers = { Authorization: `Bearer ${key}`, "Content-Type": "application/json" };
  const answer = await fetch(path, { method: "POST", headers, body: JSON.stringify(body), ...(signal ? { signal } : {}) });
  if (answer.status === 401) sessionEnded(key);
  return answer;
}

/** The shop has answered, and says no. */
export class Refused extends Error {
  readonly problem: Problem;
  /** How many seconds to wait, after too many requests. */
  readonly wait: number | undefined;
  constructor(problem: Problem, wait?: number) {
    super(problem.detail);
    this.problem = problem;
    this.wait = wait;
  }
}

interface Answer<T> {
  data?: T;
  error?: unknown;
  response: Response;
}

/** Gives the data of an answer, or throws [`Refused`]. Without any answer, it throws the error of the network. */
export async function ask<T>(asked: Promise<Answer<T>>): Promise<Exclude<T, undefined>> {
  const { data, error, response } = await asked;
  if (response.ok) return data as Exclude<T, undefined>;
  // A proxy answers with its own page if the shop is not there.
  if (!error || typeof error !== "object" || !("code" in error)) throw new Error(`status ${response.status}`);
  const wait = Number(response.headers.get("Retry-After"));
  throw new Refused(error as Problem, wait > 0 ? wait : undefined);
}

/** For settings that nobody may have set yet: gives `null` if there are none. */
export async function askIfThere<T>(asked: Promise<Answer<T>>): Promise<Exclude<T, undefined> | null> {
  try {
    return await ask(asked);
  } catch (error) {
    if (error instanceof Refused && error.problem.status === 404) return null;
    throw error;
  }
}

interface Pages<Item> {
  items: Item[];
  next: string | null;
}

/** All pages of a list that is short, such as attributes. For products or orders, show pages instead. */
export async function askAll<Item>(page: (after: string | undefined) => Promise<Answer<Pages<Item>>>): Promise<Item[]> {
  const all: Item[] = [];
  let after: string | undefined;
  do {
    const { items, next } = await ask(page(after));
    all.push(...items);
    after = next ?? undefined;
  } while (after);
  return all;
}

export const queries = new QueryClient({
  defaultOptions: {
    // Reading can be repeated. A refusal stays one.
    queries: { retry: (count, error) => !(error instanceof Refused) && count < 2, staleTime: 5_000 },
    mutations: { retry: false },
  },
});

whenStaffChanges(() => queries.clear());

/**
 * A change with a retry key. If no answer comes and somebody sends the same again, it has the same key, so the shop does it once.
 */
export function useChange<Input, Output>(
  send: (input: Input, headers: { "Idempotency-Key": string }) => Promise<Output>,
) {
  const open = useRef<{ text: string; key: string }>(undefined);
  return useMutation({
    mutationFn: async (input: Input) => {
      const text = JSON.stringify(input);
      if (open.current?.text !== text) open.current = { text, key: crypto.randomUUID() };
      try {
        const output = await send(input, { "Idempotency-Key": open.current.key });
        open.current = undefined;
        return output;
      } catch (error) {
        if (error instanceof Refused) open.current = undefined;
        throw error;
      }
    },
  });
}

/** The person who is signed in, with the permissions. */
export function useMe() {
  const session = useSession();
  return useQuery({
    queryKey: ["me", session?.staff],
    queryFn: () => ask(shop.GET("/v1/admin/access/me")),
    enabled: !!session && !session.ended,
  });
}
