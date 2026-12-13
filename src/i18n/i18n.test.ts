import { readdirSync, readFileSync, statSync } from "node:fs";
import path from "node:path";
import en from "./locales/en.json";
import itCatalog from "./locales/it.json";

type Tree = { [key: string]: string | Tree };

function flattenKeys(tree: Tree, prefix = ""): string[] {
  return Object.entries(tree).flatMap(([k, v]) => {
    const key = prefix ? `${prefix}.${k}` : k;
    return typeof v === "string" ? [key] : flattenKeys(v, key);
  });
}

function sourceFiles(dir: string): string[] {
  return readdirSync(dir).flatMap((name: string) => {
    const full = path.join(dir, name);
    if (statSync(full).isDirectory()) return sourceFiles(full);
    return /\.(ts|tsx)$/.test(name) && !/\.test\.tsx?$/.test(name) ? [full] : [];
  });
}

describe("i18n catalogs", () => {
  const itKeys = flattenKeys(itCatalog as Tree).sort();
  const enKeys = flattenKeys(en as Tree).sort();

  it("Italian and English have exactly the same keys", () => {
    expect(itKeys).toEqual(enKeys);
  });

  it("no translation is empty", () => {
    for (const [lang, tree] of [["it", itCatalog], ["en", en]] as const) {
      const flat = flattenKeys(tree as Tree);
      for (const key of flat) {
        const value = key.split(".").reduce<unknown>((acc, k) => (acc as Tree)[k], tree);
        expect(value, `${lang}:${key}`).not.toBe("");
      }
    }
  });

  it("every literal t('...') key used in the source exists in the catalogs", () => {
    const srcDir = path.resolve(process.cwd(), "src");
    const used = new Set<string>();
    for (const file of sourceFiles(srcDir)) {
      const text = readFileSync(file, "utf8");
      for (const m of text.matchAll(/\bt\(\s*["'`]([a-zA-Z0-9_.]+)["'`]/g)) used.add(m[1]);
    }
    const missing = [...used].filter((k) => !enKeys.includes(k));
    expect(missing).toEqual([]);
  });
});
