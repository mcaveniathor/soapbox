// Run against the Pages artifact under its project path. Use the installed browser.
const { chromium } = require("playwright-core");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const root = process.env.SITE_URL || "http://127.0.0.1:8093/soapbox/";
const shots = process.env.SHOTS || "target/browser-shots";
fs.mkdirSync(shots, { recursive: true });

async function sample(page, file) {
  const bytes = await page.locator("#game").screenshot({ path: shots + "/" + file + ".png", timeout: 15000 });
  return page.evaluate(async (b64) => {
    const img = await createImageBitmap(await (await fetch("data:image/png;base64," + b64)).blob());
    const ctx = new OffscreenCanvas(128, 72).getContext("2d");
    ctx.drawImage(img, 0, 0, 128, 72);
    return Array.from(new Uint32Array(ctx.getImageData(0, 0, 128, 72).data.buffer));
  }, bytes.toString("base64"));
}

const games = ["arena", "town", "night-shift", "salvage", "outfitter"];

async function gallery(browser) {
  const page = await browser.newPage();
  const downloads = [];
  page.on("request", (request) => {
    if (new URL(request.url()).pathname.endsWith("game.bin")) downloads.push(request.url());
  });
  await page.goto(root);
  assert.equal(await page.locator("h1").innerText(), "Soapbox");
  const links = await page.locator("article a.launch").evaluateAll((nodes) => nodes.map((a) => a.href));
  assert.deepEqual(links.sort(), games.map((name) => root + "play/" + name + "/").sort());
  for (const width of [1280, 390]) {
    await page.setViewportSize({ width, height: 900 });
    assert.ok(await page.evaluate(() => document.body.scrollWidth <= innerWidth));
    await page.screenshot({ path: shots + "/soapbox-" + width + ".png" });
  }
  for (const image of await page.locator("article img").all()) {
    await image.scrollIntoViewIfNeeded();
    await image.evaluate((img) => img.decode());
  }
  assert.deepEqual(downloads, []);
  for (const url of ["introduction.html", "start.html", "gameplay.html", "soapbox/"]) {
    assert.ok((await page.request.get(root + url)).ok(), url);
  }
  await page.close();
  console.log("Gallery, screenshots and documentation links passed");
}

async function game(browser, name, mode = "") {
  const page = await browser.newPage({ viewport: { width: 1280, height: 778 } });
  const errors = [];
  page.on("console", (m) => {
    if (m.type() === "error" || process.env.DEBUG_GAME) console.log(name, m.type(), m.text().slice(0, 500));
    if (m.text().includes("panicked at")) errors.push(m.text());
  });
  page.on("pageerror", (e) => {
    if (!e.message.startsWith("Using exceptions for control flow")) errors.push(e.message);
  });
  page.on("response", (r) => {
    if (!r.ok() && r.status() >= 400) errors.push(r.url() + " " + r.status());
  });
  try {
    await page.goto(root + "play/" + name + "/" + mode);
    if (mode) name += "-domination";
    await page.locator("#play").click({ timeout: 60000 });
    const frame = async (label, previous) => {
      for (let i = 0; i < 30; i++) {
        await page.waitForTimeout(650);
        assert.deepEqual(errors, []);
        assert.equal(
          await page.locator("#cover").isVisible(),
          false,
          await page.locator("[role=status]").innerText(),
        );
        const pixels = await sample(page, name + "-" + label);
        if (new Set(pixels).size < 32) continue;
        if (!previous || pixels.filter((p, i) => p !== previous[i]).length > pixels.length * 0.08)
          return pixels;
      }
      throw Error(name + " did not render " + label);
    };
    const menu = await frame("menu");
    await page.keyboard.press("Enter");
    await frame("playing", menu);
    await page.waitForTimeout(1200);
    await sample(page, name);
    if (name === "town") {
      for (const key of ["Escape", "ArrowDown", "Enter"]) {
        await page.keyboard.press(key);
        await page.waitForTimeout(800);
      }
      const slot = "soapbox/alder_bay/saves/0.json";
      await page.waitForFunction((k) => localStorage.getItem(k) !== null, slot, { timeout: 10000 });
      const save = await page.evaluate((k) => localStorage.getItem(k), slot);
      assert.equal(JSON.parse(save).version, 1);
      await page.reload();
      assert.equal(await page.evaluate((k) => localStorage.getItem(k), slot), save);
      await page.locator("#play").click({ timeout: 60000 });
      const savedMenu = await frame("continue");
      await page.keyboard.press("ArrowDown");
      await page.waitForTimeout(500);
      await page.keyboard.press("Enter");
      await frame("resumed", savedMenu);
      console.log("Town resumed across reload");
    }
    assert.deepEqual(errors, []);
    console.log(name, "rendered menu and gameplay");
  } finally {
    await page.close();
  }
}
(async () => {
  const browser = await chromium.launch({
    channel: "chrome",
    headless: true,
    args: ["--enable-unsafe-swiftshader", "--use-angle=swiftshader"],
  });
  try {
    await gallery(browser);
    const names = process.argv.slice(2);
    for (const name of names.length ? names : games) await game(browser, name);
    if (!names.length || names.includes("arena")) await game(browser, "arena", "?mode=domination");
  } finally {
    await browser.close();
  }
})().catch((e) => {
  console.error(e);
  process.exitCode = 1;
});
