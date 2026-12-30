import { chromium } from "playwright-core";
export async function app() {
  const b = await chromium.connectOverCDP(`http://127.0.0.1:${process.env.PORT ?? 9333}`);
  const p = b.contexts()[0].pages()[0];
  const errors = [];
  p.on("console", (m) => m.type() === "error" && errors.push(m.text()));
  p.on("pageerror", (e) => errors.push(String(e)));
  const shot = (n) => p.screenshot({ path: `${process.env.SHOTS ?? "."}/${n}.png` });
  return { b, p, errors, shot };
}
