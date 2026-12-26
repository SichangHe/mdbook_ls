const assert = require('node:assert/strict');
const fs = require('node:fs/promises');
const os = require('node:os');
const path = require('node:path');
const {spawn} = require('node:child_process');
const {pathToFileURL} = require('node:url');
const {chromium} = require('playwright');
(async () => {
 const root = await fs.mkdtemp(path.join(os.tmpdir(), 'mdbook-search-browser-'));
 await fs.mkdir(path.join(root,'src'));
 await fs.mkdir(path.join(root,'theme'));
 const bookConfig = '[book]\ntitle="search"\n[output.html]\nadditional-css=["custom.css"]\nadditional-js=["custom.js"]\n';
 await fs.writeFile(path.join(root,'book.toml'), bookConfig);
 const stamp = new Date('2026-01-01T00:00:00Z');
 await fs.utimes(path.join(root,'book.toml'),stamp,stamp);
 await fs.writeFile(path.join(root,'custom.css'), 'body { --asset-version: original; }');
 await fs.writeFile(path.join(root,'custom.js'), 'window.assetVersion = "original";');
 await fs.writeFile(path.join(root,'src/SUMMARY.md'), '# Summary\n\n- [Chapter](<chapter #?.md>)\n');
 const part = path.join(root,'src/part.md');
 await fs.writeFile(part,'first fragment');
 const text = '# heading\n\nparagraph\n\n- list item\n\n```rust\nlet x = 1;\n```\n\n    indented code\n\n---\n\n{{#include part.md}}\n';
 const chapter = path.join(root,'src/chapter #?.md');
 const chapterUri = pathToFileURL(chapter).href;
 const chapterUrl = 'http://127.0.0.1:33029/chapter%20%23%3F.html';
 await fs.writeFile(chapter,text.replace('paragraph','saved disk paragraph'));
 const asset = path.join(root,'src/image.svg');
 await fs.writeFile(asset,'<svg xmlns="http://www.w3.org/2000/svg"><title>original asset</title></svg>');
 const child = spawn(process.env.MDBOOK_LS_BINARY || path.resolve(__dirname,'../../target/debug/mdbook-ls'),[],{stdio:['pipe','pipe','pipe']});
 child.stderr.on('data', x => process.stderr.write(x));
 let buffer=Buffer.alloc(0), id=0; const pending=new Map(), events=[];
 child.stdout.on('data', bytes => {buffer=Buffer.concat([buffer,bytes]);for(;;){const end=buffer.indexOf('\r\n\r\n');if(end<0)break;const n=Number(buffer.subarray(0,end).toString().match(/Content-Length: (\d+)/i)[1]);if(buffer.length<end+4+n)break;const msg=JSON.parse(buffer.subarray(end+4,end+4+n));buffer=buffer.subarray(end+4+n);if(msg.id!==undefined){pending.get(msg.id)?.(msg);pending.delete(msg.id);}else events.push(msg);}});
 const send = (method, params, request=true) => {const msg={jsonrpc:'2.0',method,params};if(request)msg.id=++id;const data=JSON.stringify(msg);child.stdin.write(`Content-Length: ${Buffer.byteLength(data)}\r\n\r\n${data}`);return request?new Promise(resolve=>pending.set(msg.id,resolve)):undefined;};
 let browser;
 try {
  await send('initialize',{rootUri:pathToFileURL(root).href,capabilities:{}});send('initialized',{},false);
  send('textDocument/didOpen',{textDocument:{uri:chapterUri,languageId:'markdown',version:1,text}},false);
  await send('workspace/executeCommand',{command:'open_preview',arguments:['127.0.0.1:33029']});
  browser=await chromium.launch({executablePath:process.env.CHROME_BINARY,headless:true,args:['--no-sandbox']});
  const page=await browser.newPage();
  for(let n=0;n<100;n++){try{await page.goto(chapterUrl);break;}catch(e){await new Promise(r=>setTimeout(r,100));}}
  await page.waitForSelector('main h1');
  await page.waitForFunction(()=>document.querySelector('main > p')?.textContent==='paragraph');
  await page.waitForFunction(()=>document.querySelector('main').textContent.includes('first fragment'));
  const assetUrl = 'http://127.0.0.1:33029/image.svg';
  assert((await (await page.request.get(assetUrl)).text()).includes('original asset'));
  await fs.writeFile(asset,'<svg xmlns="http://www.w3.org/2000/svg"><title>updated asset</title></svg>');
  await page.waitForFunction(async url => (await (await fetch(url)).text()).includes('updated asset'),assetUrl);
  for (const version of ['updated', 'replaced']) {
   await fs.writeFile(path.join(root,'custom.css.tmp'), `body { --asset-version: ${version}; }`);
   await fs.rename(path.join(root,'custom.css.tmp'),path.join(root,'custom.css'));
   await fs.writeFile(path.join(root,'custom.js.tmp'), `window.assetVersion = "${version}";`);
   await fs.rename(path.join(root,'custom.js.tmp'),path.join(root,'custom.js'));
   await page.waitForFunction(async expected => {
    const html = await (await fetch(location.href)).text();
    const doc = new DOMParser().parseFromString(html,'text/html');
    const css = [...doc.querySelectorAll('link[href]')].find(el => el.getAttribute('href').includes('custom'));
    const js = [...doc.querySelectorAll('script[src]')].find(el => el.getAttribute('src').includes('custom'));
    return css && js && (await (await fetch(css.getAttribute('href'))).text()).includes(expected)
      && (await (await fetch(js.getAttribute('src'))).text()).includes(expected);
   },version);
   await page.waitForTimeout(700);
   await page.reload();
   await page.waitForFunction(expected=>getComputedStyle(document.body).getPropertyValue('--asset-version').trim()===expected && window.assetVersion===expected,version);
  }
  await page.waitForTimeout(500);
  for (const [file,rules] of [['.gitignore','drafts/\n'],['.gitignore','private/\n'],['.gitignore',null],['src/.gitignore','drafts/\n']]) {
   const ignore = path.join(root,file);
   const reloaded = page.waitForEvent('load',{timeout:5000});
   if (rules === null) await fs.unlink(ignore);
   else await fs.writeFile(ignore,rules);
   await reloaded;
   await page.waitForFunction(()=>document.querySelector('main > p')?.textContent==='paragraph',null,{timeout:5000});
  }
  await page.waitForTimeout(500);
  await fs.writeFile(part,'second fragment');
  await page.waitForFunction(()=>document.querySelector('main')?.textContent.includes('second fragment'),null,{timeout:5000});
  await page.waitForFunction(()=>document.querySelector('main > p')?.textContent==='paragraph');
  const partUri=pathToFileURL(part).href;
  send('textDocument/didOpen',{textDocument:{uri:partUri,languageId:'markdown',version:1,text:'second fragment'}},false);
  for(const [selector,line] of [['main h1',0],['main > p',2],['main li',4],['main pre',6],['main pre:nth-of-type(2)',10],['main hr',12]]){
   const initial=events.length;await page.locator(selector).first().click({modifiers:['Control']});
   await page.waitForTimeout(100);const event=events.slice(initial).find(x=>x.method==='mdbook/reverseSearch');assert(event,selector);assert.equal(event.params.position.line,line,selector);
  }
  await send('workspace/executeCommand',{command:'forward_search',arguments:[chapter,{line:10,character:0}]});
  await page.waitForFunction(()=>location.hash==='#mdbook-source-line=10');
  assert.equal(await page.locator('main pre:nth-of-type(2)').innerText(),'indented code\n');
  const unsaved='\n\n'+text.replace('paragraph','UNSAVED paragraph');
  send('textDocument/didChange',{textDocument:{uri:chapterUri,version:2},contentChanges:[{text:unsaved}]},false);
  await page.waitForFunction(()=>document.querySelector('main').textContent.includes('UNSAVED'));
  send('textDocument/didChange',{textDocument:{uri:partUri,version:2},contentChanges:[{text:'third fragment'}]},false);
  await fs.writeFile(part,'third fragment');
  await page.waitForFunction(()=>document.querySelector('main')?.textContent.includes('third fragment'),null,{timeout:5000});
  await page.waitForFunction(()=>document.querySelector('main')?.textContent.includes('UNSAVED'));
  const initial=events.length;await page.locator('main > p').first().click({modifiers:['Control']});await page.waitForTimeout(100);
  assert.equal(events.slice(initial).find(x=>x.method==='mdbook/reverseSearch').params.position.line,4);
  await page.reload();
  await page.waitForFunction(()=>document.querySelector('main').textContent.includes('UNSAVED'));
  for (const alias of ['/', '/index.html']) {
   await page.goto('http://127.0.0.1:33029'+alias);
   await page.waitForFunction(()=>document.querySelector('main').textContent.includes('UNSAVED'));
  }
  const replacement = path.join(root,'book.tmp');
  await fs.writeFile(replacement,bookConfig.replace('title="search"','title="edited"'));
  await fs.utimes(replacement,stamp,stamp);
  await fs.rename(replacement,path.join(root,'book.toml'));
  await page.waitForFunction(()=>document.title.includes('edited'),null,{timeout:5000});
  if(process.platform !== 'win32'){
   for(const title of ['first target','second target']){
    const target = path.join(root,title+'.toml');
    await fs.writeFile(target,bookConfig.replace('search',title));
    await fs.symlink(target,replacement);
    await fs.rename(replacement,path.join(root,'book.toml'));
    await page.waitForFunction(t=>document.title.includes(t),title,{timeout:5000});
    await fs.writeFile(target,bookConfig.replace('search',title+' edited'));
    await page.waitForFunction(t=>document.title.includes(t),title+' edited',{timeout:5000});
   }
  }
  await fs.writeFile(path.join(root,'book.toml'),bookConfig.replace('title="search"','title="rebuilt search"'));
  await page.waitForTimeout(700);
  await page.reload();
  await page.waitForFunction(()=>document.querySelector('main').textContent.includes('UNSAVED'));
  send('textDocument/didClose',{textDocument:{uri:chapterUri}},false);
  await page.waitForFunction(()=>document.querySelector('main').textContent.includes('saved disk paragraph'));
  await page.reload();
  await page.waitForFunction(()=>document.querySelector('main').textContent.includes('saved disk paragraph'));
  assert(!await page.locator('main').innerText().then(text=>text.includes('UNSAVED')));
  // Finish the next rebuild between fetching the page and opening its socket.
  const {promise: delayed, resolve, reject} = Promise.withResolvers();
  await page.route('**/websocket_live_patch.js',resolve,{times:1});
  await fs.writeFile(path.join(root,'.gitignore'),'more/\n');
  const timer = setTimeout(()=>reject(new Error('No live patch script request after .gitignore save')),5000);
  const route = await delayed.finally(()=>clearTimeout(timer));
  const template = path.join(root,'theme/index.hbs');
  const logs = require('node:events').on(child.stderr,'data',{signal:AbortSignal.timeout(5000)});
  await fs.writeFile(template,'{{#if}}');
  let log = '';
  for await (const [bytes] of logs) {
   log += bytes;
   if(log.includes('loading and preprocessing the book')) break;
  }
  const previous = await page.request.get(chapterUrl);
  assert.equal(previous.status(),200);
  assert.match(await previous.text(),/third fragment/);
  await fs.unlink(template);
  await fs.writeFile(part,'fourth fragment');
  for(let n=0;n<100;n++){
   const response = await page.request.get(chapterUrl);
   assert.equal(response.status(),200);
   if((await response.text()).includes('fourth fragment')) break;
   await page.waitForTimeout(50);
  }
  assert.match(await (await page.request.get(chapterUrl)).text(),/fourth fragment/);
  await route.continue();
  await page.waitForFunction(()=>document.querySelector('main')?.textContent.includes('fourth fragment'),null,{timeout:5000});
  // Hold a full build after it reads the chapter until a newer disk patch has arrived.
  await fs.writeFile(path.join(root,'hold.cjs'),`
    const fs = require('node:fs');
    if (process.argv[2] === 'supports') process.exit(0);
    const [,book] = JSON.parse(fs.readFileSync(0,'utf8'));
    fs.writeFileSync('started','');
    const deadline = Date.now()+15000;
    const timer = setInterval(()=>{
      if (fs.existsSync('release') || Date.now()>deadline) {
        clearInterval(timer);
        process.stdout.write(JSON.stringify(book));
      }
    },50);
  `);
  await fs.writeFile(path.join(root,'book.toml'),bookConfig.replace('title="search"','title="held"')+
    '\n[preprocessor.hold]\ncommand="node hold.cjs"\n');
  const started = path.join(root,'started');
  for(let n=0;n<100 && !await fs.stat(started).catch(()=>null);n++) await page.waitForTimeout(50);
  await fs.stat(started);
  await fs.writeFile(chapter,'# Latest disk edit');
  await page.waitForFunction(()=>document.querySelector('main').textContent.includes('Latest disk edit'),null,{timeout:5000});
  await fs.writeFile(path.join(root,'release'),'');
  await page.waitForFunction(()=>document.title.includes('held'),null,{timeout:5000});
  await page.waitForFunction(()=>document.querySelector('main').textContent.includes('Latest disk edit'),null,{timeout:5000});
  console.log('browser DOM reverse/forward, unsaved replay and discard passed');
 }finally{await browser?.close();child.kill();await fs.rm(root,{recursive:true,force:true});}
})().catch(e=>{console.error(e);process.exitCode=1;});
