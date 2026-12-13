import { mockIPC } from "@tauri-apps/api/mocks";
import type { InvokeArgs } from "@tauri-apps/api/core";
import { allReady } from "./fixtures";

export type Handler = (args: Record<string, unknown>) => unknown;
export interface Call {
  cmd: string;
  args: Record<string, unknown>;
}

/**
 * Installs a fake backend and records every call. `get_tool_statuses` defaults to "all tools
 * ready" so the app goes straight to its main screen.
 */
export function backend(handlers: Record<string, Handler>): Call[] {
  const calls: Call[] = [];
  const all: Record<string, Handler> = { get_tool_statuses: () => allReady, ...handlers };
  mockIPC((cmd: string, args?: InvokeArgs) => {
    const a = (args ?? {}) as Record<string, unknown>;
    calls.push({ cmd, args: a });
    const h = all[cmd];
    if (!h) throw new Error(`unexpected command ${cmd}`);
    return h(a);
  });
  return calls;
}

/** Delivers messages to a Tauri `Channel` passed as a command argument. */
export function sendToChannel(channel: unknown, messages: unknown[]) {
  const id = (channel as { id: number }).id;
  const internals = (window as unknown as { __TAURI_INTERNALS__: { runCallback: (id: number, data: unknown) => void } })
    .__TAURI_INTERNALS__;
  messages.forEach((message, index) => internals.runCallback(id, { index, message }));
}
