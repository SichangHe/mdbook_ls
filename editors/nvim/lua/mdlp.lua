--- Neovim client for `mdlp`, the Markdown live preview language server.
--- Nothing starts on its own: `:MdlpPreview` starts mdlp for the current Markdown buffer and
--- opens the preview; `:MdlpStop` stops it; `:MdlpSync [on|off]` toggles the preview following
--- the cursor. Options for `setup`:
--- `{ cmd = { "/path/to/mdlp" }, css = "/path/to/extra.css", cursor_delay_ms = 50 }`.
local M = { opts = {}, sync = true }

local FILETYPES = { markdown = true, quarto = true }

local function client_for(buf)
  return vim.lsp.get_clients({ bufnr = buf, name = "mdlp" })[1]
end

local function notify_cursor(buf)
  local client = M.sync and buf == vim.api.nvim_get_current_buf() and client_for(buf)
  if client then
    client:notify("mdlp/cursor", vim.lsp.util.make_position_params(0, client.offset_encoding))
  end
end

local function open_preview(client, buf)
  client:request("workspace/executeCommand", {
    command = "mdlp.previewUrl",
    arguments = { vim.uri_from_bufnr(buf) },
  }, function(err, url)
    if err or type(url) ~= "string" then
      vim.notify("mdlp: " .. (err and err.message or "no preview"), vim.log.levels.ERROR)
      return
    end
    local _, open_err = vim.ui.open(url)
    if open_err then
      vim.notify(("mdlp: cannot open a browser (%s); open %s yourself"):format(open_err, url), vim.log.levels.WARN)
    else
      vim.notify("mdlp: preview at " .. url)
    end
  end)
end

local function attach(buf, id)
  if not vim.lsp.buf_attach_client(buf, id) then return end
  local timer = assert(vim.uv.new_timer())
  local group = vim.api.nvim_create_augroup("mdlp_cursor_" .. buf, {})
  vim.api.nvim_create_autocmd({ "CursorMoved", "CursorMovedI", "BufEnter" }, {
    group = group,
    buffer = buf,
    callback = function()
      timer:start(M.opts.cursor_delay_ms or 50, 0, vim.schedule_wrap(function() notify_cursor(buf) end))
    end,
  })
  vim.api.nvim_create_autocmd("BufWipeout", { group = group, buffer = buf, callback = function() timer:close() end })
end

--- Attaches loaded and later Markdown buffers under `root`, so that the preview follows the
--- editor from file to file.
local function attach_project(root, id)
  local function try(buf)
    local name = vim.api.nvim_buf_get_name(buf)
    if FILETYPES[vim.bo[buf].filetype] and vim.startswith(name, root .. "/") and vim.lsp.get_client_by_id(id)
      and not vim.lsp.buf_is_attached(buf, id) then
      attach(buf, id)
    end
  end
  for _, buf in ipairs(vim.api.nvim_list_bufs()) do
    if vim.api.nvim_buf_is_loaded(buf) then try(buf) end
  end
  vim.api.nvim_create_autocmd("FileType", {
    group = vim.api.nvim_create_augroup("mdlp_attach_" .. id, {}),
    pattern = vim.tbl_keys(FILETYPES),
    callback = function(args) try(args.buf) end,
  })
end

--- Starts mdlp for the current buffer, or reuses the running one, and opens the preview.
function M.preview()
  local buf = vim.api.nvim_get_current_buf()
  local name = vim.api.nvim_buf_get_name(buf)
  if not FILETYPES[vim.bo[buf].filetype] or name == "" then
    vim.notify("mdlp: :MdlpPreview needs a Markdown file", vim.log.levels.ERROR)
    return
  end
  local cmd = M.opts.cmd or { "mdlp" }
  if vim.fn.executable(cmd[1]) == 0 then
    vim.notify(("mdlp: %s not found; install mdlp or set cmd in setup()"):format(cmd[1]), vim.log.levels.ERROR)
    return
  end
  local root = vim.fs.root(buf, ".git") or vim.fs.dirname(name)
  local running = client_for(buf)
  if not running then
    -- a buffer named after its filetype was set is not attached yet
    running = vim.iter(vim.lsp.get_clients({ name = "mdlp" })):find(function(client)
      return client.initialized and client.root_dir == root
    end)
    if running then attach(buf, running.id) end
  end
  if running then
    open_preview(running, buf)
    return notify_cursor(buf)
  end
  vim.lsp.start({
    name = "mdlp",
    cmd = cmd,
    root_dir = root,
    flags = { debounce_text_changes = 10 },
    init_options = { css = M.opts.css and vim.fs.normalize(M.opts.css) },
    on_init = function(client)
      vim.schedule(function()
        attach_project(root, client.id)
        open_preview(client, buf)
        notify_cursor(buf)
      end)
    end,
    on_exit = function(code)
      if code ~= 0 then
        vim.schedule(function() vim.notify(("mdlp exited with code %d; see :LspLog"):format(code), vim.log.levels.ERROR) end)
      end
    end,
  }, { attach = false })
end

--- `arg`: "on", "off", or "" to toggle whether the preview follows the cursor.
function M.set_sync(arg)
  if arg == "" then M.sync = not M.sync else M.sync = arg == "on" end
  vim.notify("mdlp: preview follows cursor: " .. (M.sync and "on" or "off"))
end

function M.stop()
  for _, client in ipairs(vim.lsp.get_clients({ name = "mdlp" })) do client:stop() end
end

function M.setup(opts)
  M.opts = opts or {}
  local command = vim.api.nvim_create_user_command
  command("MdlpPreview", M.preview, { desc = "Open the Markdown live preview" })
  command("MdlpStop", M.stop, { desc = "Stop the Markdown live preview" })
  command("MdlpSync", function(args) M.set_sync(args.args) end, {
    nargs = "?",
    complete = function() return { "on", "off" } end,
    desc = "Toggle the Markdown preview following the cursor",
  })
end

return M
