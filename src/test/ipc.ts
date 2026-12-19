import { mockIPC } from "@tauri-apps/api/mocks";
import type { InvokeArgs } from "@tauri-apps/api/core";
import { allReady, DOWNLOAD_DIR, models, settings } from "./fixtures";

export type Handler = (args: Record<string, unknown>) => unknown;
export interface Call {
  cmd: string;
  args: Record<string, unknown>;
}

/** Background commands every screen may issue; answered by default and not recorded. */
const DEFAULTS: Record<string, Handler> = {
  get_tool_statuses: () => allReady,
  get_models: () => models,
  get_settings: () => settings,
  get_download_dir: () => DOWNLOAD_DIR,
  check_app_update: () => null,
  "plugin:app|version": () => "0.1.0",
};

/**
 * Installs a fake backend and records every call to the commands given in `handlers`.
 * The defaults above make the app reach its main screen with every tool ready.
 */
export function backend(handlers: Record<string, Handler>, options: { events?: boolean } = {}): Call[] {
  const calls: Call[] = [];
  mockIPC((cmd: string, args?: InvokeArgs) => {
    const a = (args ?? {}) as Record<string, unknown>;
    const h = handlers[cmd] ?? DEFAULTS[cmd];
    if (!h) throw new Error(`unexpected command ${cmd}`);
    if (handlers[cmd]) calls.push({ cmd, args: a });
    return h(a);
  }, { shouldMockEvents: options.events ?? false });
  if (options.events) {
    // The mocked event plugin cannot remove listeners; the real one can.
    const internals = (window as unknown as { __TAURI_EVENT_PLUGIN_INTERNALS__: Record<string, unknown> })
      .__TAURI_EVENT_PLUGIN_INTERNALS__;
    internals.unregisterListener ??= () => {};
  }
  return calls;
}

/** Delivers messages to a Tauri `Channel` passed as a command argument. */
export function sendToChannel(channel: unknown, messages: unknown[]) {
  const id = (channel as { id: number }).id;
  const internals = (window as unknown as { __TAURI_INTERNALS__: { runCallback: (id: number, data: unknown) => void } })
    .__TAURI_INTERNALS__;
  messages.forEach((message, index) => internals.runCallback(id, { index, message }));
}
