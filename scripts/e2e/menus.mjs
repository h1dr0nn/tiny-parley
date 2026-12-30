import { app } from "./lib.mjs";
const { p, errors, shot } = await app();
const say = (...a) => console.log(...a);
await p.waitForSelector(".sidebar"); await p.waitForTimeout(500);
await p.click(".app-menu button"); await p.waitForTimeout(250); await p.hover(".menu >> text=View"); await p.waitForTimeout(400); await shot("k1");
await p.click(".popover >> text=Hide Sidebar"); await p.waitForTimeout(250); say("sidebar gone", await p.locator(".sidebar").count() === 0);
await p.keyboard.press("Control+b"); await p.waitForTimeout(250); say("ctrl+b back", await p.locator(".sidebar").count() === 1);
await p.click(".entry >> nth=0"); await p.waitForTimeout(400); await p.click(".entry >> nth=1"); await p.waitForTimeout(400);
const on = () => p.locator(".entry").evaluateAll((e) => e.findIndex((x) => x.getAttribute("aria-current")));
const seen = [await on()]; await p.click("[aria-label=Back]"); await p.waitForTimeout(300); seen.push(await on()); await p.click("[aria-label=Back]"); await p.waitForTimeout(300); seen.push(await on()); await p.click("[aria-label=Forward]"); await p.waitForTimeout(300); seen.push(await on());
say("history (want 1,0,-1,0)", seen.join());
// keyboard only
await p.focus(".app-menu button"); await p.keyboard.press("Enter"); await p.waitForTimeout(200); await p.keyboard.press("ArrowDown"); await p.keyboard.press("ArrowRight"); await p.waitForTimeout(250); await shot("k2");
say("focus in submenu", await p.evaluate(() => document.activeElement?.textContent)); await p.keyboard.press("ArrowLeft"); say("back to", await p.evaluate(() => document.activeElement?.textContent)); await p.keyboard.press("Escape"); say("closed", await p.locator(".menu").count() === 0);
// editing through the menu
await p.fill(".search input", "abc"); await p.click(".app-menu button"); await p.hover(".menu >> text=Edit"); await p.waitForTimeout(300); await p.click(".popover >> text=Select All"); await p.waitForTimeout(200);
say("selected", await p.evaluate(() => { const i = document.querySelector(".search input"); return i.selectionEnd - i.selectionStart; })); await p.fill(".search input", "");
await p.click(".app-menu button"); await p.hover(".menu >> text=Help"); await p.waitForTimeout(300); await p.click(".popover >> text=About"); await p.waitForTimeout(400); await shot("k3"); await p.keyboard.press("Escape");
for (const [w, h] of [[1000, 640], [860, 560]]) { await p.setViewportSize({ width: w, height: h }).catch(() => {}); await p.click(".entry >> nth=1"); await p.click(".segmented button >> nth=1"); await p.waitForTimeout(400); await shot("k" + w); }
await p.setViewportSize(null).catch(() => {});
say(errors); process.exit(0);
