// The still pictures for machines without WebGL: node models/stills.cjs, with `npm run dev` running.
const { chromium } = require("playwright");
const { writeFileSync } = require("node:fs");
const { join } = require("node:path");

const shots = [
  ["left", "w=72&h=100&unit=30&px=36&py=94&gap=0&right=0&cx=999", 0],
  ["right", "w=72&h=100&unit=30&px=36&py=94&gap=0&left=0&cx=999", 0],
  ["case", "w=150&h=150&unit=30&left=0&right=0&cx=75&cy=90", 0],
  ["case-open", "w=150&h=150&unit=30&left=0&right=0&cx=75&cy=90&tilt=7", 1],
];
const shapes = ["pro", "short", "tall", "round"];
(async () => {
  const browser = await chromium.launch({ args: ["--enable-unsafe-swiftshader", "--use-angle=swiftshader"] });
  const page = await browser.newPage({ deviceScaleFactor: 3 });
  for (const [name, query, lid, shape] of shapes.flatMap((s) => shots.map((x) => [...x, s]))) {
    await page.goto(`http://localhost:5183/dev/art.html?bg=transparent&shape=${shape}&${query}`);
    await page.waitForFunction(() => document.title === "ready");
    const data = await page.evaluate((l) => {
      window.show(0, l);
      return document.querySelector("canvas").toDataURL("image/webp", 0.9);
    }, lid);
    writeFileSync(join(__dirname, "../src/art/stills", `${shape}-${name}.webp`), Buffer.from(data.split(",")[1], "base64"));
  }
  await browser.close();
})();
