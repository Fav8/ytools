import type { Page } from "@playwright/test";
import { allReady, DOWNLOAD_DIR, models, settings } from "../src/test/fixtures";

/** One reply from the fake backend. */
export type Reply = {
  result?: unknown;
  error?: unknown;
  delayMs?: number;
  /** Messages streamed to the Channel passed in argument `arg` before replying. */
  stream?: { arg: string; messages: unknown[]; intervalMs?: number; holdAfter?: { index: number; ms: number } };
};

/**
 * Fake backend: command name -> reply, or a list of replies consumed in order (the last one
 * repeats). A function cannot cross into the page, so everything must be JSON.
 */
export type Scenario = Record<string, Reply | Reply[]>;

export interface RecordedCall {
  cmd: string;
  args: Record<string, unknown>;
}

/** Commands every page load needs; tests override them as needed. */
const DEFAULTS: Scenario = {
  get_tool_statuses: { result: allReady },
  get_settings: { result: settings },
  get_models: { result: models },
  get_download_dir: { result: DOWNLOAD_DIR },
  check_app_update: { result: null },
  "plugin:app|version": { result: "0.1.0" },
};

/**
 * Replaces the Tauri IPC bridge before the app loads, so the real frontend runs in a normal
 * browser against a scripted backend. Also stubs the clipboard.
 */
export async function installTauriMock(page: Page, scenario: Scenario) {
  await page.addInitScript((scenario: Scenario) => {
    const w = window as unknown as Record<string, unknown>;
    const calls: RecordedCall[] = [];
    const counters: Record<string, number> = {};
    const callbacks = new Map<number, (data: unknown) => void>();
    w.__ytoolsCalls = calls;
    w.__ytoolsClipboard = null;

    Object.defineProperty(navigator, "clipboard", {
      configurable: true,
      value: {
        writeText: async (text: string) => {
          w.__ytoolsClipboard = text;
        },
      },
    });

    const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));
    let callbackId = 0;
    w.__TAURI_INTERNALS__ = {
      transformCallback: (cb: (data: unknown) => void) => {
        const id = ++callbackId;
        callbacks.set(id, cb);
        return id;
      },
      unregisterCallback: (id: number) => callbacks.delete(id),
      invoke: async (cmd: string, args: Record<string, unknown> = {}) => {
        calls.push({ cmd, args: JSON.parse(JSON.stringify(args ?? {})) });
        const entry = scenario[cmd];
        if (!entry) throw { code: "internal", message: `no mock for ${cmd}`, details: null };
        const list = Array.isArray(entry) ? entry : [entry];
        const i = counters[cmd] ?? 0;
        counters[cmd] = i + 1;
        const reply = list[Math.min(i, list.length - 1)];
        if (reply.stream) {
          const channelId = (args[reply.stream.arg] as { id: number }).id;
          for (const [index, message] of reply.stream.messages.entries()) {
            callbacks.get(channelId)?.({ index, message });
            await sleep(reply.stream.intervalMs ?? 0);
            if (reply.stream.holdAfter?.index === index) await sleep(reply.stream.holdAfter.ms);
          }
        }
        if (reply.delayMs) await sleep(reply.delayMs);
        if (reply.error !== undefined) throw reply.error;
        return reply.result ?? null;
      },
    };
  }, { ...DEFAULTS, ...scenario });
}

export async function recordedCalls(page: Page): Promise<RecordedCall[]> {
  return page.evaluate(() => (window as unknown as { __ytoolsCalls: RecordedCall[] }).__ytoolsCalls);
}

export async function clipboardText(page: Page): Promise<string | null> {
  return page.evaluate(() => (window as unknown as { __ytoolsClipboard: string | null }).__ytoolsClipboard);
}
