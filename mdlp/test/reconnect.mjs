/** Restart mdlp under the same tab and check that the old document can be collected. */
import { spawn } from "node:child_process";
import { once } from "node:events";
import { createInterface } from "node:readline";
import path from "node:path";
import { chromium } from "playwright-core";
import { CHROME, REPO } from "./nvim.mjs";

const browser = await chromium.launch({ executablePath: CHROME, args: ["--no-sandbox"] });
let server;
async function start(port) {
  server = spawn(process.env.MDLP_BIN ?? path.join(REPO, "target/debug/mdlp"),
    [path.join(REPO, "md_render/tests/fixture.md")],
    { env: { ...process.env, MDLP_PORT: port }, stdio: ["ignore", "pipe", "inherit"] });
  for await (const line of createInterface({ input: server.stdout })) {
    return new URL(line.split(" ").at(-1));
  }
  throw Error("mdlp exited before printing the URL");
}

async function stop() {
  const exited = once(server, "exit");
  server.kill();
  await exited;
}

try {
  const url = await start("0");
  const page = await browser.newPage();
  await page.goto(url.href);
  await page.locator("main > .block").first().waitFor({ state: "attached" });
  await page.evaluate(() => { window.oldBlock = new WeakRef(document.querySelector("main > .block")); });
  await stop();
  await start(url.port);
  await page.waitForFunction(() => document.querySelector("main > .block") !== oldBlock.deref());
  const session = await page.context().newCDPSession(page);
  await session.send("HeapProfiler.collectGarbage");
  if (await page.evaluate(() => !!oldBlock.deref())) throw Error("disconnected document retained");
} finally {
  if (server && server.exitCode === null && !server.signalCode) await stop();
  await browser.close();
}
