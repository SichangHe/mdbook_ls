local root = vim.fn.tempname() .. ' book'
vim.fn.mkdir(root .. '/src', 'p')
vim.fn.writefile({ '[book]', 'title = "Editor search"', 'src = "src"' }, root .. '/book.toml')
vim.fn.writefile({ '# Summary', '', '- [Chapter](chapter.md)' }, root .. '/src/SUMMARY.md')
vim.fn.writefile({ '# Heading', '', 'Hello editor', '', 'Last paragraph' }, root .. '/src/chapter.md')
local path = root .. '/src/chapter.md'
-- stands in for the browser: records each page the server opens
local opened = root .. '/opened'
vim.fn.mkdir(root .. '/bin')
vim.fn.writefile({ '#!/bin/sh', 'echo "$1" >> "' .. opened .. '"' }, root .. '/bin/xdg-open')
vim.fn.setfperm(root .. '/bin/xdg-open', 'rwxr-xr-x')
vim.env.PATH = root .. '/bin:' .. vim.env.PATH
local function n_opened()
    return vim.fn.filereadable(opened) == 1 and #vim.fn.readfile(opened) or 0
end
local module = dofile('editors/nvim/lua/mdbook_ls.lua')
local notified
vim.notify = function(message) notified = message end
local function expect_error(what)
    notified = nil
    vim.cmd.MDBookLSOpenPreview()
    assert(vim.wait(5000, function() return (notified or vim.fn.execute('messages')):find(what, 1, true) ~= nil end),
        ('no error with "%s", got: %s'):format(what, notified or vim.fn.execute('messages')))
end
module.setup({ cmd = { 'mdbook-ls-missing' } })
vim.cmd.edit(vim.fn.fnameescape(path))
vim.bo.filetype = 'markdown'
expect_error('mdbook-ls-missing not found')

module.setup({ cmd = { vim.fn.getcwd() .. '/target/debug/mdbook-ls' }, address = '127.0.0.1:33020' })
vim.fn.writefile({ '# Notes' }, root .. '/../mdbook-ls-notes.md')
vim.cmd.edit(vim.fn.fnameescape(root .. '/../mdbook-ls-notes.md'))
vim.bo.filetype = 'markdown'
expect_error('not in an mdBook')
vim.fn.delete(root .. '/../mdbook-ls-notes.md')

local other = vim.uv.new_tcp()
other:bind('127.0.0.1', 33020)
other:listen(1, function() end)
module.setup({
    cmd = { vim.fn.getcwd() .. '/target/debug/mdbook-ls' },
    address = '127.0.0.1:33020',
})
vim.cmd.edit(vim.fn.fnameescape(path))
vim.bo.filetype = 'markdown'
assert(vim.wait(10000, function()
    local clients = vim.lsp.get_clients({ bufnr = 0, name = 'mdbook_ls' })
    return #clients == 1 and clients[1].initialized
end), 'language server did not attach')
expect_error('Cannot listen on 127.0.0.1:33020')
assert(n_opened() == 0, 'opened the browser at another program')
other:close()
vim.wait(100)

local summary = root .. '/src/SUMMARY.md'
vim.fn.rename(summary, summary .. '.away')
expect_error('Cannot build the book')
assert(n_opened() == 0, 'opened the browser without a book')
vim.fn.rename(summary .. '.away', summary)
vim.api.nvim_win_set_cursor(0, { 5, 0 })
vim.cmd.MDBookLSForwardSearch()
assert(vim.wait(15000, function() return n_opened() > 0 end), 'forward search did not open the browser')
local reverse_done = false
local browser_error
local browser = [[
(async () => {
    const WebSocket = require(process.argv[2]);
    for (let i = 0; i < 100; i++) {
        try {
            const response = await fetch('http://127.0.0.1:33020/chapter.html');
            if (response.ok) break;
        } catch {}
        if (i === 99) throw new Error('preview never became ready');
        await new Promise(resolve => setTimeout(resolve, 100));
    }
    const ws = new WebSocket('ws://127.0.0.1:33020/__mdbook_source_search', {
        origin: 'http://127.0.0.1:33020',
    });
    await new Promise((resolve, reject) => { ws.onopen = resolve; ws.onerror = reject; });
    const revealed = new Promise((resolve, reject) => {
        ws.onmessage = event => resolve(JSON.parse(event.data).url);
        setTimeout(() => reject(new Error('forward search did not reach the open preview')), 8000);
    });
    ws.send(JSON.stringify({path: process.argv[1], line: 2}));
    const url = await revealed;
    if (!url.endsWith('#mdbook-source-line=2')) throw new Error(`wrong place: ${url}`);
    await new Promise(resolve => setTimeout(resolve, 500));
    ws.close();
})().catch(error => { console.error(error); process.exitCode = 1; });
]]
vim.system({ 'node', '-e', browser, path, vim.fn.getcwd() .. '/editors/vscode/node_modules/ws' }, { text = true }, function(result)
    browser_error = result.code ~= 0 and result.stderr or nil
    reverse_done = true
end)
assert(vim.wait(15000, function()
    return reverse_done or vim.api.nvim_win_get_cursor(0)[1] == 3
end) and not browser_error, browser_error or 'reverse search did not move the Neovim cursor')
vim.cmd.MDBookLSForwardSearch()
assert(vim.wait(15000, function() return reverse_done end), 'browser did not finish')
assert(not browser_error, browser_error)
assert(n_opened() == 1, ('forward search opened %d browser tabs instead of 1'):format(n_opened()))
vim.cmd.MDBookLSStopPreview()
for _, client in ipairs(vim.lsp.get_clients({ name = 'mdbook_ls' })) do
    client:stop(true)
end
vim.fn.delete(root, 'rf')
vim.cmd.quitall()
