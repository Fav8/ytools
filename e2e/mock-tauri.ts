import type { Page } from "@playwright/test";

/** One reply from the fake backend. */
export type Reply = { result?: unknown; error?: unknown; delayMs?: number };

/**
 * Fake backend: command name -> reply, or a list of replies consumed in order (the last one
 * repeats). A function cannot cross into the page, so everything must be JSON.
 */
export type Scenario = Record<string, Reply | Reply[]>;

export interface RecordedCall {
  cmd: string;
  args: Record<string, unknown>;
}

/**
 * Replaces the Tauri IPC bridge before the app loads, so the real frontend runs in a normal
 * browser against a scripted backend. Also stubs the clipboard.
 */
export async function installTauriMock(page: Page, scenario: Scenario) {
  await page.addInitScript((scenario: Scenario) => {
    const w = window as unknown as Record<string, unknown>;
    const calls: RecordedCall[] = [];
    const counters: Record<string, number> = {};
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

    let callbackId = 0;
    w.__TAURI_INTERNALS__ = {
      transformCallback: () => ++callbackId,
      invoke: async (cmd: string, args: Record<string, unknown> = {}) => {
        calls.push({ cmd, args: JSON.parse(JSON.stringify(args ?? {})) });
        const entry = scenario[cmd];
        if (!entry) throw { code: "internal", message: `no mock for ${cmd}`, details: null };
        const list = Array.isArray(entry) ? entry : [entry];
        const i = counters[cmd] ?? 0;
        counters[cmd] = i + 1;
        const reply = list[Math.min(i, list.length - 1)];
        if (reply.delayMs) await new Promise((r) => setTimeout(r, reply.delayMs));
        if (reply.error !== undefined) throw reply.error;
        return reply.result ?? null;
      },
    };
  }, scenario);
}

export async function recordedCalls(page: Page): Promise<RecordedCall[]> {
  return page.evaluate(() => (window as unknown as { __ytoolsCalls: RecordedCall[] }).__ytoolsCalls);
}

export async function clipboardText(page: Page): Promise<string | null> {
  return page.evaluate(() => (window as unknown as { __ytoolsClipboard: string | null }).__ytoolsClipboard);
}
