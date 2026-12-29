local M = {}

--- Why no server runs for this buffer.
local function why_not_running()
    local cmd = vim.lsp.config.mdbook_ls.cmd
    if type(cmd) == 'table' and vim.fn.executable(cmd[1]) == 0 then
        return cmd[1] .. ' not found; install it, put it on PATH, or set cmd in setup()'
    elseif not vim.fs.root(0, 'book.toml') then
        return 'this file is not in an mdBook: no book.toml in its folder or above'
    end
    return 'the server is not running for this file; see :checkhealth vim.lsp'
end

local function execute(command, arguments)
    local clients = vim.lsp.get_clients({ bufnr = 0, name = 'mdbook_ls' })
    if #clients == 0 then
        vim.notify('mdbook-ls: ' .. why_not_running(), vim.log.levels.ERROR)
    end
    for _, client in ipairs(clients) do
        client:request('workspace/executeCommand', {
            command = command,
            arguments = arguments,
        }, function(err)
            if err then
                vim.notify(err.message, vim.log.levels.ERROR)
            end
        end, 0)
    end
end

-- 🧑 "implement forward and reverse searches and integrate with nvim and vscode"
function M.setup(opts)
    opts = opts or {}
    local address = opts.address or '127.0.0.1:33000'
    vim.lsp.config('mdbook_ls', {
        cmd = opts.cmd or { 'mdbook-ls' },
        filetypes = { 'markdown' },
        root_markers = { 'book.toml' },
        workspace_required = true,
        handlers = {
            ['mdbook/reverseSearch'] = function(err, params)
                if err or not params then
                    return
                end
                vim.lsp.util.show_document({
                    uri = params.uri,
                    range = { start = params.position, ['end'] = params.position },
                }, 'utf-16', { focus = true })
            end,
        },
    })
    vim.lsp.enable('mdbook_ls')
    vim.api.nvim_create_user_command('MDBookLSOpenPreview', function()
        execute('open_preview', { address, vim.api.nvim_buf_get_name(0) })
    end, {})
    vim.api.nvim_create_user_command('MDBookLSForwardSearch', function()
        local position = vim.lsp.util.make_position_params(0, 'utf-16').position
        execute('forward_search', { vim.api.nvim_buf_get_name(0), position, address })
    end, {})
    vim.api.nvim_create_user_command('MDBookLSStopPreview', function()
        execute('stop_preview', {})
    end, {})
end

return M
