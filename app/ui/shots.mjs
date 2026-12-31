// Pictures of every state, for review. Start `npm run dev` first.
//   node shots.mjs <folder> [scale] [only these, e.g. popup-case]
import { mkdirSync } from "node:fs";
import { createRequire } from "node:module";
const { chromium } = createRequire(import.meta.url)("playwright");

const out = process.argv[2] ?? "shots";
const scale = Number(process.argv[3] ?? 1);
const only = process.argv.slice(4);
mkdirSync(out, { recursive: true });

const [W, H] = [412, 600];
const views = [
  ...["case", "connecting", "again", "repairing", "connected", "failed", "one", "low", "lost", "long"].map((m) => ["popup", m]),
  ...["worn", "uneven", "elsewhere", "handing", "handed", "released", "stuck", "away", "reaching", "unreached", "unpaired", "off", "missing"].map((m) => ["flyout", m]),
  ["flyout", "worn", "settings"],
  ["flyout", "many", "settings"],
];

const browser = await chromium.launch({ args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader"] });
await Promise.all(["light", "dark"].map(async (theme) => {
  const ctx = await browser.newContext({ deviceScaleFactor: scale, colorScheme: theme });
  const page = await ctx.newPage();
  page.on("pageerror", (e) => console.log("PAGE ERROR", e.message));
  for (const [view, mock, open] of views.filter((v) => !only.length || only.includes(v.join("-")))) {
    await page.setViewportSize({ width: W, height: view === "popup" ? 402 : H });
    await page.goto(`http://localhost:5183/?view=${view}&mock=${mock}`);
    await page.addStyleTag({ content: `html{background:${theme === "light" ? "#8fa3b5" : "#22303c"}!important}` });
    await page.waitForSelector("body.shown");
    if (open) await page.getByRole("button", { name: "Settings" }).click();
    await page.waitForTimeout(800);
    const h = await page.evaluate(() => window.calls?.find((c) => c[0] === "ready")?.[1]);
    await page.screenshot({ path: `${out}/${view}-${mock}${open ? "-" + open : ""}-${theme}.png` });
    if (theme === "light") console.log(view, mock, open ?? "", "needs height", h);
  }
  await ctx.close();
}));
await browser.close();
