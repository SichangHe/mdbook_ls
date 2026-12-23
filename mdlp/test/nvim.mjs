/** A real Neovim with the mdlp plugin, and small test helpers. */
import { execFileSync, spawn } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

export const REPO = path.resolve(import.meta.dirname, "../..");
export const CHROME = process.env.MDLP_CHROME ?? execFileSync("which", ["google-chrome"]).toString().trim();
const BIN = process.env.MDLP_BIN ?? path.join(REPO, "target/debug/mdlp");
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

export async function waitFor(probe, ms) {
  const end = Date.now() + ms;
  while (Date.now() < end) {
    const value = await probe();
    if (value) return value;
    await sleep(5);
  }
  return null;
}

/** Opens `file`; `tmp` holds the socket and configuration. */
export async function startNvim(tmp, file) {
  const sock = path.join(tmp, "nvim.sock"), init = path.join(tmp, "init.lua");
  fs.writeFileSync(init, `
vim.opt.rtp:prepend(${JSON.stringify(path.join(REPO, "editors/nvim"))})
vim.opt.swapfile = false
vim.ui.open = function(url) vim.g.mdlp_url = url; return {}, nil end
require("mdlp").setup({ cmd = { ${JSON.stringify(BIN)} } })
`);
  const nvim = spawn("nvim", ["--headless", "--listen", sock, "-u", init, file], { stdio: "ignore", env: { ...process.env, PATH: `${process.env.PATH}:${path.dirname(process.execPath)}` } });
  await waitFor(() => fs.existsSync(sock), 5000);
  const lua = (code) => JSON.parse(execFileSync("nvim", ["--server", sock, "--remote-expr", `json_encode(luaeval(${JSON.stringify(code)}))`]).toString() || "null");
  const run = (code) => lua(`(function() ${code} end)()`);
  return {
    lua,
    run,
    cursor: () => lua("vim.api.nvim_win_get_cursor(0)"),
    /** Puts the cursor on a 1-based line and byte column, as if the user moved it. */
    move: (line, column) => run(`vim.api.nvim_win_set_cursor(0, {${line}, ${column}}); vim.api.nvim_exec_autocmds("CursorMoved", { buffer = 0 })`),
    kill: () => nvim.kill("SIGKILL"),
  };
}

let nFailed = 0;
export function check(ok, what) {
  if (ok) return;
  nFailed++;
  console.log("FAIL", what);
}
export function finish(summary) {
  console.log(`${nFailed} failed; ${summary}`);
  process.exit(nFailed ? 1 : 0);
}
