// Draws the pages render.py wrote, each as a PNG of its board at a scale:
//   node render.mjs DIR SCALE OUT BOARD...
// (Playwright's Chromium). A board of 794×1123 at 6.2475 is A2 at 300 dpi
// (4961×7016); at 2, a picture to make the website's smaller ones from.
import { chromium } from "playwright";

const [dir, scale, out, ...boards] = process.argv.slice(2);
const browser = await chromium.launch();
let problems = 0;
for (const board of boards) {
  const size = { width: 794, height: 1123 };
  const page = await browser.newPage({ viewport: size, deviceScaleFactor: Number(scale) });
  page.on("pageerror", (e) => {
    problems++;
    console.log(board, "error:", e.message);
  });
  await page.goto(`file://${dir}/${board}.html`);
  const real = JSON.parse(await page.evaluate(() => document.body.dataset.size));
  await page.setViewportSize(real);
  await page.evaluate(() => document.fonts.ready);
  await page.waitForFunction(() => [...document.images].every((i) => i.complete && i.naturalWidth));
  const fonts = await page.evaluate(() => [...document.fonts].filter((f) => f.status === "loaded").map((f) => f.family));
  if (!fonts.includes("Archivo") || !fonts.includes("Ubuntu")) {
    problems++;
    console.log(board, "fonts not loaded:", fonts);
  }
  await page.screenshot({ path: `${out}/${board}.png`, clip: { x: 0, y: 0, ...real } });
  console.log("png", board, real.width * Number(scale), "x", real.height * Number(scale));
  await page.close();
}
await browser.close();
console.log(problems ? `${problems} problems` : "OK");
