"use client";
/** Speech to text in the browser, with the files of the agent server. The sound does not leave the computer of the person. */
import { useEffect, useRef, useState } from "react";

type Reason = "refused" | "broken";
interface Voice {
  listen(calls: { about: string; ready: () => void; heard: (text: string) => void; ended: (text: string, reason?: Reason) => void }): { stop: () => void };
}

export function useVoice(heard: (text: string) => void, said: (text: string) => void, about = "") {
  const [state, setState] = useState<"off" | "loading" | "on">("off");
  const [problem, setProblem] = useState<Reason | null>(null);
  const running = useRef<{ stop: () => void }>(undefined);
  const calls = useRef({ heard, said });
  calls.current = { heard, said };
  const isGone = useRef(false);
  useEffect(() => {
    isGone.current = false;
    return () => {
      isGone.current = true;
      running.current?.stop();
    };
  }, []);
  async function start() {
    setState("loading");
    setProblem(null);
    try {
      const address = "/agent/voice/voice.js";
      const { listen } = (await import(/* turbopackIgnore: true */ address)) as Voice;
      if (isGone.current) return;
      running.current = listen({
        about,
        ready: () => setState("on"),
        heard: (text) => calls.current.heard(text),
        ended: (text, reason) => {
          running.current = undefined;
          if (isGone.current) return;
          setState("off");
          setProblem(reason ?? null);
          if (text) calls.current.said(text);
        },
      });
    } catch {
      setState("off");
      setProblem("broken");
    }
  }
  return { state, problem, toggle: () => (state === "off" ? void start() : running.current?.stop()) };
}
