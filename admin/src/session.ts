/**
 * Who is signed in, on all tabs of this browser.
 *
 * The session is in `localStorage`, so that a link opens in a new tab without another sign-in. A script from outside could read it,
 * so the pages are given out with a content security policy that allows none.
 */
import { useSyncExternalStore } from "react";

export interface Session {
  key: string;
  staff: string;
  /** The shop has ended it. The page stays, and asks for the password again. */
  ended?: boolean;
}

const SESSION = "ecomminux.session";
const DEVICE = "ecomminux.device";
const listeners = new Set<() => void>();
let forget = () => {};
let text = localStorage.getItem(SESSION);
let session: Session | null = read(text);

function read(text: string | null): Session | null {
  try {
    return text ? (JSON.parse(text) as Session) : null;
  } catch {
    return null;
  }
}

function use(next: string | null) {
  if (next === text) return;
  const before = session?.staff;
  text = next;
  session = read(next);
  if (session?.staff !== before) forget();
  for (const tell of listeners) tell();
}

function save(next: Session | null) {
  if (next) localStorage.setItem(SESSION, JSON.stringify(next));
  else localStorage.removeItem(SESSION);
  use(next && JSON.stringify(next));
}

// Another tab has signed in or out.
addEventListener("storage", (event) => {
  if (event.key === SESSION || event.key === null) use(localStorage.getItem(SESSION));
});

/** Runs before anybody is told, so that nobody sees what somebody else has read. */
export const whenStaffChanges = (run: () => void) => {
  forget = run;
};

export const current = () => session;

export const signedIn = (key: string, staff: string) => save({ key, staff });

export const signedOut = () => save(null);

/** Only if it is still the same one, because an old answer can come after a new sign-in. */
export function sessionEnded(key: string) {
  if (session?.key === key && !session.ended) save({ ...session, ended: true });
}

/** A device that the shop knows cannot be blocked by the wrong passwords of strangers. */
export const device = () => localStorage.getItem(DEVICE);

export const keepDevice = (device: string | null | undefined) => {
  if (device) localStorage.setItem(DEVICE, device);
};

export function useSession(): Session | null {
  const subscribe = (tell: () => void) => {
    listeners.add(tell);
    return () => void listeners.delete(tell);
  };
  return useSyncExternalStore(subscribe, current);
}
