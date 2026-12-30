// A stand-in for the sync server's phone listener: the page's files and the same /v1 rules as server/server.py, which
// needs Python. Used by the tests of the phone page.
const http=require('node:http'),fs=require('node:fs'),path=require('node:path'),crypto=require('node:crypto');
const answer=require('./fake_records.cjs');
const root=path.join(__dirname,'..');
// The same headers server.py sends with the page, so the page is tested under the same rules.
const policy="default-src 'self'; img-src 'self' data: blob: https://webquoteklinepic.eastmoney.com/GetPic.aspx; style-src 'self'; script-src 'self'; connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'; manifest-src 'self'";
const files={'/':'mobile/index.html','/index.html':'mobile/index.html','/app.js':'mobile/app.js','/export.js':'mobile/export.js','/style.css':'mobile/style.css','/manifest.webmanifest':'mobile/manifest.webmanifest','/crypto.js':'client/web/crypto.js','/rich.js':'client/web/rich.js','/grammar.js':'client/web/grammar.js','/bank.js':'client/web/bank.js','/icon.svg':'client/web/icon.svg'};
for(const name of ['stocks.js','folders.js','notebook.js','notedoc.js','noteedit.js','noteicons.js','pictures.js','notebook.css'])files['/'+name]='client/web/'+name;
const types={'.html':'text/html; charset=utf-8','.js':'text/javascript; charset=utf-8','.css':'text/css; charset=utf-8','.svg':'image/svg+xml','.webmanifest':'application/manifest+json'};

function fakeServer(){
 const state={user:null,records:new Map(),sessions:new Map(),puts:0,blobs:new Map(),blobGets:0,answers:[],entries:new Map(),parts:new Map()};
 const send=(res,code,data)=>{const raw=Buffer.from(JSON.stringify(data));res.writeHead(code,{'Content-Type':'application/json; charset=utf-8','Content-Length':raw.length,'Cache-Control':'no-store'});res.end(raw);};
 const server=http.createServer((req,res)=>{
  const url=new URL(req.url,'http://x');
  if(req.method==='GET'&&files[url.pathname]){
   const file=path.join(root,files[url.pathname]),raw=fs.readFileSync(file);
   res.writeHead(200,{'Content-Type':types[path.extname(file)],'Content-Length':raw.length,'Cache-Control':'no-cache','Content-Security-Policy':policy,'X-Content-Type-Options':'nosniff','Referrer-Policy':'no-referrer'});return res.end(raw);
  }
  const chunks=[];req.on('data',chunk=>chunks.push(chunk));req.on('end',()=>{
   try{
    const raw=Buffer.concat(chunks),part=url.pathname==='/v1/files/part',data=raw.length&&!part?JSON.parse(raw):{};
    const owner=()=>{const session=state.sessions.get((req.headers.authorization||'').replace('Bearer ',''));if(!session||session<Date.now())throw [401,'Session expired'];return true;};
    if(req.method==='GET'&&url.pathname==='/v1/profile'){if(!state.user||url.searchParams.get('name')!==state.user.name)throw [404,'Vault not found'];const {id,name,salt,check}=state.user;return send(res,200,{id,name,salt,check,kdf:'pbkdf2-sha256-hkdf-v1'});}
    if(req.method==='POST'&&url.pathname==='/v1/login'){
     if(!state.user||data.name!==state.user.name||crypto.createHash('sha256').update(String(data.auth)).digest('hex')!==state.user.authHash)throw [401,'Invalid credentials'];
     const token=crypto.randomBytes(16).toString('hex');state.sessions.set(token,Date.now()+3600000);return send(res,200,{token});
    }
    if(req.method==='GET'&&url.pathname==='/v1/records'){owner();const found=answer(url.searchParams,state.records.values());state.answers.push(found);return send(res,200,found);}
    if(req.method==='PUT'&&url.pathname==='/v1/records'){
     owner();const row=state.records.get(data.id);state.puts++;
     if(row&&JSON.stringify(row.envelope)===JSON.stringify(data.envelope))return send(res,200,{id:data.id,rev:row.rev});
     if((!row&&data.base!==0)||(row&&row.rev!==data.base))throw [409,'Revision conflict'];
     const rev=(row?row.rev:0)+1;state.records.set(data.id,{id:data.id,rev,envelope:data.envelope,updated:Date.now()});return send(res,200,{id:data.id,rev});
    }
    if(req.method==='GET'&&url.pathname==='/v1/stocks/intraday'){
     owner();
     const day=url.searchParams.get('date');
     if(!day||day===state.market.date)return send(res,200,state.market);
     if(day===state.history?.date)return send(res,200,state.history);
     throw [404,'No market snapshot'];
    }
    // The file store, as the pictures of the notebook use it.
    if(req.method==='PUT'&&url.pathname==='/v1/files'){owner();return send(res,200,{items:data.items.map(({id,base,envelope,object})=>{if(state.entries.has(id)&&base===0)return {id,rev:1,error:409};if(!envelope?.iv||object?.parts!==1)throw [400,'Invalid entry'];state.entries.set(id,object);return {id,rev:1,seq:1};})});}
    if(part){
     owner();const id=url.searchParams.get('object');
     if(req.method==='PUT'){if(state.entries.get(id)?.size!==raw.length)throw [404,'Object not found'];state.parts.set(id,raw);return send(res,200,{have:1,parts:1});}
     if(!state.parts.has(id))throw [425,'Not there yet'];const found=state.parts.get(id);res.writeHead(200,{'Content-Type':'application/octet-stream','Content-Length':found.length,'Cache-Control':'no-store'});return res.end(found);
    }
    // The blob store (AI records and the grammar books); the page only reads it.
    if(req.method==='GET'&&url.pathname==='/v1/blobs'){
     owner();const id=url.searchParams.get('id');
     if(!id)return send(res,200,{items:[...state.blobs].map(([id,row])=>({id,rev:row.rev,size:JSON.stringify(row.envelope).length,updated:0})),used:0,limit:33554432});
     state.blobGets++;const row=state.blobs.get(id);if(!row)throw [404,'Not found'];return send(res,200,{id,rev:row.rev,envelope:row.envelope,updated:0});
    }
    throw [404,'Not found'];
   }catch(e){if(Array.isArray(e))return send(res,e[0],{error:e[1]});send(res,500,{error:String(e.message||e)});}
  });
 });
 return {server,state};
}
module.exports={fakeServer};
