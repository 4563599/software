// Shared by the desktop notes window (app.js) and the phone page (mobile/app.js), so both show and paste records the
// same way: web links, Markdown text (tables, code, headings, bold), code with coloured syntax, and rich paste turned
// into Markdown. Everything is built as text nodes, never parsed as HTML.
let measureCanvas=null;
// How a link in a record opens: the desktop asks its local backend to use the default browser; elsewhere a new tab.
let openLinkHandler=href=>window.open(href,'_blank','noopener,noreferrer');
export function setLinkOpener(handler){openLinkHandler=handler;}
// A list that draws its rows as far as they are looked at: some at once, more when the end comes near. So it takes no
// longer with thousands of records than with a few. `scroller` is what scrolls, `ready` finishes rows about to be added.
export function longList(list,{scroller=list,ready=()=>{}}={}){
 let rows=[],drawn=0,shown=null,top=0;
 function more(){
  const part=document.createDocumentFragment();
  for(const end=Math.min(drawn+80,rows.length);drawn<end;drawn++)part.append(rows[drawn]());
  ready(part);list.append(part);
 }
 // Draws as far as this place, and a screen beyond what shows there.
 const reach=place=>{while(drawn<rows.length&&scroller.clientHeight&&scroller.scrollHeight<place+2*scroller.clientHeight+600)more();};
 scroller.addEventListener('scroll',()=>{top=scroller.scrollTop;reach(top);});
 return {reach,
  // `next` holds a function for each row. `shows` says what the list shows: the list keeps its place while that stays the
  // same and starts from the top when it changes.
  fill(shows,next){
   const same=shown===null||shows===shown,before=same&&top?drawn:0;
   shown=shows;rows=next;drawn=0;list.replaceChildren();
   if(!same&&top)scroller.scrollTop=top=0;
   do more();while(drawn<Math.min(before,rows.length));
  },
  clear(){rows=[];drawn=top=0;shown=null;list.replaceChildren();}};
}
// Web addresses in notes become links (see setLinkOpener for how they open).
const linkPattern=/(?:https?:\/\/|www\.)[^\s<>"'`，。；、！？（）【】《》「」]+/gi;
const trailing=/[.,;:!?'"。，；：！？…]+$/u;
function trimLink(text){
 let value=text.replace(trailing,'');
 const count=(s,pattern)=>(s.match(pattern)||[]).length;
 // A closing bracket belongs to the address only when the address also opens one, as in Wikipedia links.
 while(/[)\]}]$/.test(value)&&count(value,/[)\]}]/g)>count(value,/[([{]/g))value=value.slice(0,-1).replace(trailing,'');
 return value;
}
function linkTarget(text){
 const value=(text||'').trim();
 if(!value||/\s/.test(value))return null;
 try{
  const url=new URL(/^https?:\/\//i.test(value)?value:'https://'+value);
  return ['http:','https:'].includes(url.protocol)&&url.hostname.includes('.')&&!url.username&&!url.password?url.href:null;
 }catch{return null;}
}
function firstLink(r){
 // The website field may be a bare domain; in other text only addresses starting with http(s):// or www. count.
 const site=linkTarget(r.site);if(site)return site;
 for(const text of [r.body,r.note,r.title])for(const match of (text||'').matchAll(linkPattern)){const href=linkTarget(trimLink(match[0]));if(href)return href;}
 return null;
}
function linkElement(label,href){
 const a=document.createElement('a');a.className='web-link';a.href=href;a.textContent=label;a.title='用默认浏览器打开：'+href;a.rel='noreferrer';
 const go=event=>{event.preventDefault();openLinkHandler(href);};
 a.addEventListener('click',go);a.addEventListener('auxclick',event=>{if(event.button===1)go(event);});
 return a;
}
function appendLinked(element,text){
 const source=text||'';let last=0;
 for(const match of source.matchAll(linkPattern)){
  const label=trimLink(match[0]),href=linkTarget(label);
  if(!href)continue;
  if(match.index>last)element.append(source.slice(last,match.index));
  element.append(linkElement(label,href));last=match.index+label.length;
 }
 if(last<source.length)element.append(source.slice(last));
}
function renderLinked(element,text){element.replaceChildren();appendLinked(element,text);}
// Rich text in notes, to-dos and 说明 is kept as Markdown and drawn here: tables (also rows of tab-separated cells),
// fenced code, headings, rules, **bold**, `code`, [links](https://…) and <br> inside table cells. Everything else is shown
// as written, line by line, so plain notes look as before. It is all built as text nodes, never parsed as HTML.
const tableRule=line=>line.includes('|')&&line.includes('-')&&/^[\s|:-]+$/.test(line);
const tabCells=line=>/^\S[^\t]*\t/.test(line)?line.split('\t').length:0;
const splitRow=line=>line.trim().replace(/^\|/,'').replace(/(?<!\\)\|$/,'').split(/(?<!\\)\|/).map(cell=>cell.trim().replace(/\\\|/g,'|'));
const inlinePattern=/(`+)(.+?)\1(?!`)|\*\*(?=\S)(.+?)\*\*|\[([^\]\n]+)\]\(([^\s)]+)\)|<br\s*\/?>/gi;
// Answers in the question bank (bank.js) are Markdown throughout, so there *italics* and ~~struck out~~ count too.
const fullPattern=new RegExp(inlinePattern.source+String.raw`|(?<![\w*])\*(?=[^\s*])([^*\n]*[^\s*])\*(?![\w*])|~~(?=\S)(.+?)~~`,'gi');
function renderInline(parent,text,full=false){
 let last=0;
 for(const m of text.matchAll(full?fullPattern:inlinePattern)){
  if(m.index>last)appendLinked(parent,text.slice(last,m.index));
  if(m[1]){const code=document.createElement('code');code.className='md-code';code.textContent=m[2].replace(/^ (.+) $/,'$1');parent.append(code);}
  else if(m[3]){const strong=document.createElement('strong');renderInline(strong,m[3],full);parent.append(strong);}
  else if(m[6]||m[7]){const mark=document.createElement(m[6]?'em':'del');renderInline(mark,m[6]||m[7],full);parent.append(mark);}
  // A link to a web page opens in the browser; one to anything else (a local file, as in Codex answers) shows its name,
  // with where it points when the pointer rests on it.
  else if(m[4]){const href=/^https?:\/\//i.test(m[5])&&linkTarget(m[5]);if(href)parent.append(linkElement(m[4],href));else{const name=document.createElement('span');name.className='md-file';name.textContent=m[4];name.title=m[5];parent.append(name);}}
  else parent.append(document.createElement('br'));
  last=m.index+m[0].length;
 }
 if(last<text.length)appendLinked(parent,text.slice(last));
}
// Markdown reduced to what reads well as plain text: list previews, titles, table labels.
function plainText(text){
 return (text||'').split('\n').filter(line=>!tableRule(line)&&!/^\s*(?:```|~~~)/.test(line))
  .map(line=>line.replace(/^\s*#{1,6}\s+/,'').replace(/^\s*\|.*\|?\s*$/,row=>splitRow(row).filter(Boolean).join(' · ')).replace(/\t+/g,' · '))
  .join('\n').replace(/\*\*(?=\S)(.+?)\*\*/g,'$1').replace(/(`+)(.+?)\1(?!`)/g,'$2').replace(/\[([^\]\n]+)\]\(([^\s)]+)\)/g,'$1').replace(/<br\s*\/?>/gi,' ');
}
// How wide a line of a table cell is drawn: `code` in the smaller fixed-width font with its padding, the rest as text.
function cellLineWidth(line){
 const pen=(measureCanvas||=document.createElement('canvas')).getContext('2d');let width=0;
 line.split(/(`[^`]+`)/).forEach((part,index)=>{
  if(index%2){pen.font='12px "Cascadia Mono","Cascadia Code",Consolas,"Microsoft YaHei",monospace';width+=pen.measureText(part.slice(1,-1)).width+12;}
  else{pen.font='14px "Segoe UI","Microsoft YaHei",sans-serif';width+=pen.measureText(plainText(part)).width;}
 });
 return width;
}
// Each cell carries its column's name, shown above the value when a narrow window stacks the table into cards.
function tableBlock(head,rows,full=false){
 const wrap=document.createElement('div'),table=document.createElement('table'),thead=document.createElement('thead'),tbody=document.createElement('tbody'),top=document.createElement('tr');
 wrap.className='md-table-wrap';table.className='md-table';
 for(const cell of head){const th=document.createElement('th');renderInline(th,cell,full);top.append(th);}
 thead.append(top);
 for(const row of rows){
  const tr=document.createElement('tr');
  head.forEach((name,index)=>{const td=document.createElement('td');td.dataset.label=plainText(name);renderInline(td,index===head.length-1?row.slice(index).join(' | '):row[index]||'',full);tr.append(td);});
  tbody.append(tr);
 }
 // Each column's share of the width follows how wide its longest line is (up to 380 px; longer text wraps anyway), so
 // a column of names or file names keeps them on one line wherever the table is wide enough. The total is what the
 // table window is sized by.
 const colgroup=document.createElement('colgroup'),weights=head.map((name,index)=>{
  const lines=[name,...rows.map(row=>row[index]||'')].flatMap(cell=>cell.split(/<br\s*\/?>/i)).map(cellLineWidth);
  return Math.min(380,Math.max(30,...lines))+40;
 }),total=weights.reduce((sum,weight)=>sum+weight,0);table.dataset.width=String(Math.ceil(total+2));
 // Too much to stand side by side on a phone: there its rows become cards.
 if(head.length>3||head.length>2&&total>760)table.classList.add('wide');
 for(const weight of weights){const col=document.createElement('col');col.style.width=(weight/total*100).toFixed(1)+'%';colgroup.append(col);}
 table.append(colgroup,thead,tbody);wrap.append(table);return wrap;
}
const fenceFormats={json:'json',jsonc:'json',yaml:'yaml',yml:'yaml',ini:'ini',toml:'ini',env:'ini',properties:'ini',xml:'xml',html:'xml',svg:'xml',sh:'shell',bash:'shell',shell:'shell',zsh:'shell',powershell:'powershell',ps1:'powershell',pwsh:'powershell',bat:'bat',cmd:'bat',js:'js',javascript:'js',ts:'js',typescript:'js',jsx:'js',tsx:'js',java:'java',kotlin:'kotlin',kt:'kotlin',kts:'kotlin',gradle:'kotlin',groovy:'java',c:'clike',cpp:'clike','c++':'clike',cs:'clike',csharp:'clike',go:'clike',rust:'clike',swift:'clike',dart:'clike',python:'python',py:'python',sql:'sql',css:'css',scss:'css',nginx:'conf',conf:'conf'};
const codeTokens=(code,lang)=>tokenize(code,grammars[fenceFormats[(lang||'').toLowerCase()]]||[]);
function codeBlock(code,lang){
 const pre=document.createElement('pre');pre.className='md-pre';
 for(const [type,text] of codeTokens(code,lang)){
  if(!type){pre.append(text);continue;}
  const span=document.createElement('span');span.className='tk-'+type;span.textContent=text;pre.append(span);
 }
 return pre;
}
function renderRich(element,text){
 element.replaceChildren();
 const lines=(text||'').replace(/\r\n?/g,'\n').split('\n');let buffer=[];
 // Text between blocks keeps its lines; only the blank lines right next to a table, code block or heading are dropped.
 const flush=(before)=>{
  let chunk=buffer.join('\n');buffer=[];
  if(element.lastChild)chunk=chunk.replace(/^\n+/,'');if(before)chunk=chunk.replace(/\n+$/,'');
  if(!chunk||(element.lastChild||before)&&!chunk.trim())return;
  const block=document.createElement('div');block.className='md-text';renderInline(block,chunk);element.append(block);
 };
 const add=node=>{flush(true);element.append(node);};
 for(let i=0;i<lines.length;){
  const line=lines[i],fence=line.match(/^\s*(`{3,}|~{3,})\s*([\w+#.-]*)\s*$/);
  if(fence){
   let j=i+1;const code=[];while(j<lines.length&&!lines[j].trim().startsWith(fence[1]))code.push(lines[j++]);
   add(codeBlock(code.join('\n'),fence[2]));i=j+1;continue;
  }
  if(line.includes('|')&&tableRule(lines[i+1]||'')){
   let j=i+2;const rows=[];while(j<lines.length&&lines[j].includes('|')&&lines[j].trim())rows.push(splitRow(lines[j++]));
   add(tableBlock(splitRow(line),rows));i=j;continue;
  }
  const cells=tabCells(line);
  if(cells>=2){
   let j=i+1;while(j<lines.length&&tabCells(lines[j])===cells)j++;
   if(j-i>=2){const rows=lines.slice(i,j).map(row=>row.split('\t').map(cell=>cell.trim()));add(tableBlock(rows[0],rows.slice(1)));i=j;continue;}
  }
  const heading=line.match(/^(#{1,6})\s+(.+?)\s*#*\s*$/);
  if(heading){const h=document.createElement('div');h.className='md-h md-h'+Math.min(heading[1].length,3);renderInline(h,heading[2]);add(h);i++;continue;}
  if(/^\s*(?:-{3,}|\*{3,}|_{3,})\s*$/.test(line)){const hr=document.createElement('hr');hr.className='md-hr';add(hr);i++;continue;}
  buffer.push(line);i++;
 }
 flush(false);
}
// Pasting from a page or an answer keeps its structure as Markdown text: tables, code, bold, headings, lists and web
// links (links to anything but a web page keep only their text). Plain text in tab-separated columns, as a table copied
// from a program without rich copy arrives, becomes a table too. Code in a config is always pasted as it is.
const blockTags=new Set(['P','DIV','SECTION','ARTICLE','HEADER','FOOTER','MAIN','ASIDE','NAV','FIGURE','H1','H2','H3','H4','H5','H6','UL','OL','LI','PRE','BLOCKQUOTE','TABLE','HR','DL','DT','DD']);
const blockSelector=[...blockTags].join(',');
function htmlInline(node){
 let out='';
 for(const child of node.childNodes){
  if(child.nodeType===3){out+=child.nodeValue.replace(/\s+/g,' ');continue;}
  if(child.nodeType!==1)continue;
  const tag=child.tagName;
  if(['SCRIPT','STYLE','TEMPLATE','NOSCRIPT','HEAD','TITLE','BUTTON'].includes(tag))continue;
  if(tag==='BR'){out+='\n';continue;}
  if(blockTags.has(tag)||child.querySelector(blockSelector)){out+='\n'+(blockTags.has(tag)?htmlBlock(child):htmlBlocks(child))+'\n';continue;}
  if(['CODE','KBD','SAMP','TT'].includes(tag)){const code=child.textContent.replace(/\s+/g,' '),ticks=code.includes('`')?'`` ':'`';if(code.trim())out+=ticks+code+[...ticks].reverse().join('');continue;}
  if(tag==='STRONG'||tag==='B'){const inner=htmlInline(child).trim();if(inner)out+='**'+inner+'**';continue;}
  if(tag==='A'){const inner=htmlInline(child).trim(),href=child.getAttribute('href')||'';out+=/^https?:\/\//i.test(href)&&inner&&inner!==href?'['+inner.replace(/[[\]]/g,'')+']('+href.replace(/[()\s]/g,c=>encodeURIComponent(c))+')':inner;continue;}
  if(tag==='IMG'){out+=child.getAttribute('alt')||'';continue;}
  out+=htmlInline(child);
 }
 return out;
}
function htmlList(list,depth){
 const lines=[];let number=Number(list.getAttribute('start'))||1;
 for(const item of list.children){
  if(item.tagName!=='LI')continue;
  const marker=list.tagName==='OL'?(number++)+'. ':'- ',pad='  '.repeat(depth),own=[],nested=[];
  for(const child of item.childNodes){if(child.nodeType===1&&(child.tagName==='UL'||child.tagName==='OL'))nested.push(htmlList(child,depth+1));else own.push(child);}
  lines.push(pad+marker+htmlBlocks({childNodes:own}).replace(/\n+/g,'\n'+pad+'  '),...nested);
 }
 return lines.join('\n');
}
function htmlTable(table){
 const rows=[...table.querySelectorAll('tr')].filter(tr=>tr.closest('table')===table).map(tr=>[...tr.children].filter(cell=>cell.tagName==='TD'||cell.tagName==='TH').map(cell=>htmlBlocks(cell).replace(/\n+/g,'<br>').replace(/\|/g,'\\|')));
 if(!rows.length)return '';
 const width=Math.max(...rows.map(row=>row.length)),line=row=>'| '+[...row,...Array(width-row.length).fill('')].join(' | ')+' |';
 return [line(rows[0]),'|'+' --- |'.repeat(width),...rows.slice(1).map(line)].join('\n');
}
function htmlBlock(element){
 const tag=element.tagName;
 if(/^H[1-6]$/.test(tag))return '#'.repeat(Number(tag[1]))+' '+htmlInline(element).trim().replace(/\s*\n\s*/g,' ');
 if(tag==='PRE'){const code=element.querySelector('code'),lang=((code||element).className.match(/(?:language|lang)-([\w+#-]+)/)||[])[1]||codeLabel(element,code);return fenced((code||element).textContent,lang);}
 if(tag==='DIV'&&isCodeBox(element))return fenced(boxText(element),'');
 if(tag==='UL'||tag==='OL')return htmlList(element,0);
 if(tag==='TABLE')return htmlTable(element);
 if(tag==='HR')return '---';
 if(tag==='BLOCKQUOTE')return htmlBlocks(element).split('\n').map(line=>'> '+line).join('\n');
 return htmlBlocks(element);
}
function fenced(code,lang){const text=code.replace(/\r\n?/g,'\n').replace(/\n$/,''),fence=text.includes('```')?'~~~':'```';return fence+lang+'\n'+text+'\n'+fence;}
// Some pages put the language's name beside the code inside the block ("java", "Copy code") instead of in a class.
function codeLabel(pre,code){
 if(!code)return '';
 for(const part of pre.querySelectorAll('div,span'))if(!code.contains(part)&&!part.contains(code)){const name=part.textContent.trim().toLowerCase();if(Object.hasOwn(fenceFormats,name))return name;}
 return '';
}
// Code copied from an editor (VS Code, Android Studio) is a box in a fixed-width font with a line per child.
function isCodeBox(element){
 const style=element.style;
 return /^pre/.test(style?.whiteSpace||'')&&/mono|consolas|menlo|courier|cascadia/i.test(style.fontFamily||'')&&!element.querySelector('pre,table,ul,ol,p,h1,h2,h3,h4');
}
function boxText(node){
 let out='';
 for(const child of node.childNodes){
  if(child.nodeType===3){out+=child.nodeValue;continue;}
  if(child.nodeType!==1)continue;
  if(child.tagName==='BR'){out+='\n';continue;}
  if(child.tagName==='DIV'){if(out&&!out.endsWith('\n'))out+='\n';out+=boxText(child);if(!out.endsWith('\n')||!child.textContent)out+='\n';continue;}
  out+=boxText(child);
 }
 return out;
}
function htmlBlocks(node){
 const parts=[];let line='';
 const flush=()=>{const text=line.replace(/[ \t]*\n[ \t]*/g,'\n').trim();if(text)parts.push(text);line='';};
 for(const child of node.childNodes){
  if(child.nodeType===1&&(blockTags.has(child.tagName)||child.querySelector(blockSelector))){flush();const md=htmlBlock(child);if(md)parts.push(md);}
  else line+=htmlInline({childNodes:[child]});
 }
 flush();return parts.join('\n\n');
}
// A selection that starts inside a table (as copied from Codex) arrives as rows and cells without their <table>; the
// parser would drop those tags and run the cells together, so such a fragment is put back into a table first.
function htmlToMarkdown(html){
 const fragment=html.match(/<!--StartFragment-->([\s\S]*?)<!--EndFragment-->/)?.[1]??html;
 const source=/^\s*<(?:thead|tbody|tfoot|tr|th|td)\b/i.test(fragment)?'<table>'+fragment+'</table>':html;
 return htmlBlocks(new DOMParser().parseFromString(source,'text/html').body).replace(/\n{3,}/g,'\n\n').trim();
}
function tabsToMarkdown(text){
 const lines=text.replace(/\r\n?/g,'\n').split('\n'),out=[];let changed=false;
 for(let i=0;i<lines.length;){
  const cells=tabCells(lines[i]);let j=i+1;
  if(cells>=2)while(j<lines.length&&tabCells(lines[j])===cells)j++;
  if(cells>=2&&j-i>=2){
   const rows=lines.slice(i,j).map(row=>row.split('\t').map(cell=>cell.trim().replace(/\|/g,'\\|')));
   out.push('| '+rows[0].join(' | ')+' |','|'+' --- |'.repeat(cells),...rows.slice(1).map(row=>'| '+row.join(' | ')+' |'));i=j;changed=true;continue;
  }
  out.push(lines[i]);i++;
 }
 return changed?out.join('\n'):null;
}
// The clipboard as Markdown, or null when it is plain text that needs no change.
function richPaste(data){
 if(!data)return null;
 const html=data.getData('text/html'),text=data.getData('text/plain');
 const markdown=html&&/<(?:table|pre|code|strong|b|h[1-6]|ul|ol|blockquote)\b|<a\s[^>]*href\s*=\s*["']?https?:/i.test(html)?htmlToMarkdown(html):text?tabsToMarkdown(text):null;
 return !markdown||markdown===text?null:markdown;
}
function pasteRich(event){
 const markdown=richPaste(event.clipboardData);if(markdown===null)return;
 event.preventDefault();document.execCommand('insertText',false,markdown);
}
function renderSite(element,site){
 const href=linkTarget(site);
 if(href)element.replaceChildren(linkElement(site.trim(),href));else element.textContent=site||'';
}
// Configs: code shown with its syntax coloured and its comments set apart. A small built-in highlighter: each format is
// a list of rules tried in order at every position, and the first that matches takes the text. A rule's type may
// depend on the word it matched (keywords, calls), and a rule may colour the inside of its match with other rules (XML
// tags). The result is drawn as text nodes, never as HTML, so nothing in a record can run as code.
const formats=[['','自动识别'],['json','JSON'],['yaml','YAML'],['ini','INI / TOML / .env'],['xml','XML / HTML'],['shell','Shell / Bash'],['powershell','PowerShell'],['bat','CMD / BAT'],['js','JavaScript / TypeScript'],['clike','Java / Kotlin / C# / Go'],['python','Python'],['sql','SQL'],['css','CSS'],['conf','Nginx / SSH / 其他配置'],['text','纯文本']];
const formatNames=Object.fromEntries(formats);
const rule=(type,source,flags='')=>({type,re:new RegExp(source,'y'+flags)});
const wordSet=text=>new Set(text.split(' '));
const keywordRule=(list,flags='')=>rule('keyword','(?:'+list.split(' ').join('|')+String.raw`)(?![\w$.-])`,flags);
const dq=String.raw`"(?:[^"\\\n]|\\.)*"`,sq=String.raw`'(?:[^'\\\n]|\\.)*'`,num=String.raw`-?(?:0[xX][\da-fA-F_]+|\d[\d_]*(?:\.\d+)?(?:[eE][+-]?\d+)?)(?![\w.])`;
const lineComment=rule('comment','//.*'),blockComment=rule('comment',String.raw`/\*[\s\S]*?(?:\*/|$)`),hashComment=rule('comment',String.raw`(?<=^|\s)#.*`,'m');
const plainWord=rule(null,String.raw`[\w$][\w$.-]*`);
// Words in code: keywords, constants, calls (a word followed by "(") and, where asked, capitalised type names.
function words(keywords,literals,{types=false,fold=false}={}){
 return rule((word,source,end)=>{
  const key=fold?word.toUpperCase():word;
  if(keywords.has(key))return 'keyword';if(literals.has(key))return 'literal';
  if(/^[ \t]*\(/.test(source.slice(end,end+20)))return 'func';
  return types&&/^[A-Z][a-z0-9]*[a-z]/.test(word)?'type':null;
 },String.raw`[A-Za-z_$][\w$]*`);
}
const literalWords=wordSet('true false null undefined NaN nil None');
const jsKeywords=wordSet('const let var function return if else for while do switch case break continue new class extends import export from default async await try catch finally throw typeof instanceof in of this super yield delete void static get set interface type enum implements public private protected readonly as declare namespace abstract keyof satisfies');
const clikeKeywords=wordSet('abstract as break case catch class const continue data default defer do else enum extends final finally for fun func go goto if implements import in interface internal is lateinit let namespace new object open override package private protected public return sealed static struct super switch this throw throws try typealias using val var void when where while yield chan range select fn impl mut pub mod trait use async await suspend companion init by lazy inline reified vararg operator infix tailrec annotation record');
const javaKeywords=wordSet('abstract assert boolean break byte case catch char class const continue default do double else enum extends final finally float for goto if implements import instanceof int interface long native new package permits private protected public record return sealed short static strictfp super switch synchronized this throw throws transient try var void volatile while yield');
const kotlinKeywords=wordSet('abstract actual annotation as break by catch class companion const constructor continue crossinline data do else enum expect external final finally for fun get if import in infix init inline inner interface internal is it lateinit noinline object open operator out override package private protected public reified return sealed set super suspend tailrec this throw try typealias val value var vararg when where while');
const pyKeywords=wordSet('and as assert async await break class continue def del elif else except finally for from global if import in is lambda nonlocal not or pass raise return try while with yield match case self');
const sqlKeywords=wordSet('SELECT FROM WHERE AND OR NOT INSERT INTO VALUES UPDATE SET DELETE CREATE TABLE ALTER DROP INDEX VIEW JOIN LEFT RIGHT INNER OUTER FULL CROSS ON AS GROUP BY ORDER HAVING LIMIT OFFSET UNION ALL DISTINCT CASE WHEN THEN ELSE END IS LIKE IN BETWEEN EXISTS PRIMARY KEY FOREIGN REFERENCES DEFAULT UNIQUE CHECK CONSTRAINT DATABASE SCHEMA GRANT REVOKE COMMIT ROLLBACK BEGIN TRANSACTION IF DESC ASC WITH RETURNING CASCADE AUTO_INCREMENT INT INTEGER BIGINT SMALLINT VARCHAR CHAR TEXT DATE DATETIME TIMESTAMP BOOLEAN DECIMAL NUMERIC FLOAT DOUBLE REAL SERIAL USE SHOW REPLACE TRUNCATE ADD COLUMN RENAME TO EXPLAIN');
const codeNumber=String.raw`(?:0[xXbB][\da-fA-F_]+|\d[\d_]*(?:\.\d+)?(?:[eE][+-]?\d+)?)[fFdDlLuU]*(?![\w.])`;
const kotlinString=[rule('variable',String.raw`\$\{[^{}\n]*\}|\$[A-Za-z_]\w*`),rule('string',String.raw`(?:[^$\\]|\\[\s\S]|\$(?![A-Za-z_{]))+`),rule('string',String.raw`[\s\S]`)];
const xmlInside=[rule('tag',String.raw`<[/?!]?[\w:.-]*|[/?]?>`),rule('attr',String.raw`[\w:.-]+(?=\s*=)`),rule('string',String.raw`"[^"]*"|'[^']*'`),rule('punct','='),plainWord];
const grammars={
 json:[lineComment,blockComment,rule('key',dq+String.raw`(?=\s*:)`),rule('string',dq),rule('literal',String.raw`(?:true|false|null)(?![\w$])`),rule('number',num),rule('punct',String.raw`[{}\[\],:]`),plainWord],
 yaml:[hashComment,rule('keyword',String.raw`^(?:---|\.\.\.)(?=\s|$)`,'m'),
  rule('key',String.raw`(?<=^[ \t]*(?:-[ \t]+){0,3})(?:${dq}|${sq}|[^\s#'"\[\]{},:&*!|>-][^\n#]*?)(?=[ \t]*:(?:\s|$))`,'m'),
  rule('string',dq),rule('string',sq),rule('variable',String.raw`[&*][\w-]+|\$\{[^}\n]*\}`),
  rule('literal',String.raw`(?:true|false|yes|no|on|off|null|~)(?![\w.-])`,'i'),rule('number',num),rule('punct',String.raw`-(?=[ \t]|$)|[:{}\[\],|>]`,'m'),plainWord],
 ini:[rule('comment',String.raw`(?<=^[ \t]*)[;#].*`,'m'),rule('comment',String.raw`(?<=\s)#.*`),rule('type',String.raw`(?<=^[ \t]*)\[\[?[^\]\n]*\]\]?`,'m'),
  rule('keyword',String.raw`(?<=^[ \t]*)export(?=[ \t])`,'m'),rule('key',String.raw`(?<=^[ \t]*(?:export[ \t]+)?)(?:${dq}|[^\s=:#;\[][^=:\n]*?)(?=[ \t]*[=:])`,'m'),
  rule('string',String.raw`"""[\s\S]*?(?:"""|$)|'''[\s\S]*?(?:'''|$)`),rule('string',dq),rule('string',sq),rule('variable',String.raw`\$\{[^}\n]*\}|\$\w+|%\w+%`),
  rule('literal',String.raw`(?:true|false|yes|no|on|off|null)(?![\w.-])`,'i'),rule('number',num),rule('punct','[=:]'),plainWord],
 xml:[rule('comment',String.raw`<!--[\s\S]*?(?:-->|$)`),rule('string',String.raw`<!\[CDATA\[[\s\S]*?(?:\]\]>|$)`),
  {...rule('tag',String.raw`<[/?!]?[\w:.-]+(?:[^<>"']|"[^"]*"|'[^']*')*>`),inside:xmlInside},rule('literal',String.raw`&#?\w+;`),plainWord],
 shell:[rule('comment',String.raw`(?<=^|[\s;|&(])#.*`,'m'),rule('string',String.raw`"(?:[^"\\]|\\[\s\S])*"`),rule('string',String.raw`'[^']*'`),
  rule('variable',String.raw`\$(?:\{[^}\n]*\}|\w+|[@#?$!*0-9-])`),rule('key',String.raw`(?<=^[ \t]*(?:(?:export|local|readonly|declare)[ \t]+)?)[A-Za-z_]\w*(?==)`,'m'),
  keywordRule('if then else elif fi for while until do done case esac in function return exit export local readonly declare source alias unset set shift break continue eval exec trap select'),
  rule('func',String.raw`(?<=(?:^|[|;&(]|\$\(|\b(?:then|do|else|sudo|time|exec|xargs)[ \t])[ \t]*)[\w./~+-]+`,'m'),
  rule('attr',String.raw`(?<=\s)--?[A-Za-z][\w-]*`),rule('number',num),rule('punct',String.raw`&&|\|\||[|&;<>]`),rule(null,String.raw`[\w./~:@%+,-]+`)],
 powershell:[rule('comment',String.raw`<#[\s\S]*?(?:#>|$)`),rule('comment','#.*'),rule('string',String.raw`@"[\s\S]*?(?:\n"@|$)`),rule('string',String.raw`@'[\s\S]*?(?:\n'@|$)`),
  rule('string',String.raw`"(?:[^"\x60]|\x60[\s\S]|"")*"`),rule('string',String.raw`'(?:[^']|'')*'`),rule('literal',String.raw`\$(?:true|false|null)(?![\w:])`,'i'),
  rule('variable',String.raw`\$(?:\{[^}]*\}|[\w:?]+)`),rule('type',String.raw`\[[A-Za-z][\w.]*(?:\[\])?\]`),
  keywordRule('if elseif else foreach for while do until switch function filter param return break continue try catch finally throw trap in begin process end class enum using exit','i'),
  rule('func',String.raw`[A-Za-z]+-[A-Za-z]\w*`),rule('attr',String.raw`(?<![\w)\]])-[A-Za-z]\w*`),rule('number',num),rule('punct','[|;=(){}]'),rule(null,String.raw`[\w.]+`)],
 bat:[rule('comment',String.raw`(?<=^[ \t]*@?)(?:rem(?=[ \t]|$).*|::.*)`,'im'),rule('type',String.raw`(?<=^[ \t]*):[\w.-]+`,'m'),rule('string',String.raw`"[^"\n]*"`),
  rule('variable',String.raw`%%~?\w|%~?\d|%[^%\s]+%|![^!\s]+!`),
  keywordRule('echo set setlocal endlocal if else goto call exit for in do not exist defined errorlevel pause shift start cd pushd popd equ neq lss leq gtr geq','i'),
  rule('attr',String.raw`(?<=\s)/[A-Za-z?]\w*`),rule('number',num),rule('punct','[@=|&<>()]'),rule(null,String.raw`[\w.-]+`)],
 js:[lineComment,blockComment,rule('string',dq),rule('string',sq),rule('string',String.raw`\x60(?:[^\x60\\]|\\[\s\S])*\x60`),rule('attr',String.raw`@[\w.]+`),words(jsKeywords,literalWords,{types:true}),rule('number',num)],
 clike:[lineComment,blockComment,rule('string',String.raw`"""[\s\S]*?(?:"""|$)`),rule('string',dq),rule('string',sq),rule('string',String.raw`\x60[^\x60]*\x60`),rule('attr',String.raw`@[\w.]+`),
  words(clikeKeywords,literalWords,{types:true}),rule('number',String.raw`(?:0[xX][\da-fA-F_]+|\d[\d_]*(?:\.\d+)?(?:[eE][+-]?\d+)?)[fFdDlLuU]*(?![\w.])`)],
 java:[lineComment,blockComment,rule('string',String.raw`"""[\s\S]*?(?:"""|$)`),rule('string',dq),rule('string',sq),rule('attr',String.raw`@[\w.]+`),
  words(javaKeywords,literalWords,{types:true}),rule('number',codeNumber)],
 // What a Kotlin string fills in ("$name", "${user.name}") stands out from the string around it.
 kotlin:[lineComment,blockComment,{...rule('string',String.raw`"""[\s\S]*?(?:"""|$)`),inside:kotlinString},{...rule('string',dq),inside:kotlinString},rule('string',sq),rule('attr',String.raw`@[\w.]+`),
  words(kotlinKeywords,literalWords,{types:true}),rule('number',codeNumber)],
 python:[rule('comment','#.*'),rule('string',String.raw`[rRbBuUfF]{0,2}(?:"""[\s\S]*?(?:"""|$)|'''[\s\S]*?(?:'''|$)|${dq}|${sq})`),rule('attr',String.raw`@[\w.]+`),words(pyKeywords,wordSet('True False None')),rule('number',num)],
 sql:[rule('comment','--.*'),blockComment,rule('string',String.raw`'(?:[^']|'')*'`),rule('key',String.raw`"[^"\n]*"|\x60[^\x60\n]*\x60`),words(sqlKeywords,wordSet('NULL TRUE FALSE'),{fold:true}),rule('number',num)],
 css:[blockComment,rule('string',dq),rule('string',sq),rule('keyword',String.raw`@[\w-]+|!important`),rule('number',String.raw`#[\da-fA-F]{3,8}(?![\w-])`),
  rule('key',String.raw`-{0,2}[A-Za-z][\w-]*(?=\s*:[^;{}]{0,500}[;}])`),rule('type',String.raw`[.#][A-Za-z_-][\w-]*`),
  rule('number',String.raw`-?(?:\d+\.?\d*|\.\d+)(?:%|[a-zA-Z]+)?(?![\w.])`),rule('variable',String.raw`\$[\w-]+`),rule('punct','[{}:;,>+~()]'),rule(null,String.raw`[\w-]+`)],
 conf:[hashComment,rule('comment',String.raw`(?<=^[ \t]*);.*`,'m'),rule('string',dq),rule('string',sq),rule('variable',String.raw`\$\{[^}\n]*\}|\$\w+`),
  rule('type',String.raw`(?<=^[ \t]*)(?:\[[^\]\n]+\]|<\/?[\w-]+[^>\n]*>)`,'m'),rule('key',String.raw`(?<=^[ \t]*)[A-Za-z_][\w.-]*`,'m'),
  rule('literal',String.raw`(?:on|off|true|false|yes|no)(?![\w.-])`,'i'),rule('number',String.raw`-?\d+(?:\.\d+)?[kKmMgGsShHdD%]?(?![\w.])`),rule('punct','[{};=]'),rule(null,String.raw`[\w.-]+`)],
 text:[]
};
// [type, text] pieces; a null type is plain text. Runs of spaces are skipped quickly: no rule starts with one.
function tokenize(code,rules,out=[]){
 const space=/[ \t\n]+/y;let i=0,text='';
 const flush=()=>{if(text){out.push([null,text]);text='';}};
 while(i<code.length){
  space.lastIndex=i;const gap=space.exec(code);if(gap){text+=gap[0];i+=gap[0].length;continue;}
  let hit=null;
  for(const r of rules){r.re.lastIndex=i;const m=r.re.exec(code);if(m&&m[0]){hit=[r,m[0]];break;}}
  if(!hit){text+=code[i++];continue;}
  const [r,match]=hit,end=i+match.length,type=typeof r.type==='function'?r.type(match,code,end):r.type;
  if(r.inside){flush();tokenize(match,r.inside,out);}else if(type){flush();out.push([type,match]);}else text+=match;
  i=end;
 }
 flush();return out;
}
// A guess good enough for the colours; the format can always be chosen by hand. Every pattern stays within one line
// or a bounded stretch, so a long or odd text cannot make the guess slow.
function detectLang(code){
 const s=(code||'').replace(/\r\n?/g,'\n').trim(),has=re=>re.test(s);if(!s)return 'text';
 if(/^[{[]/.test(s)){try{JSON.parse(s);return 'json';}catch{}if(has(/^[ \t]*"[^"\n]+"[ \t]*:/m))return 'json';}
 if(s.startsWith('<'))return 'xml';
 if(has(/^#!.*\b(?:ba|z|da)?sh\b/))return 'shell';
 if(has(/^[ \t]*(?:server|location|http|upstream|events|stream)\b[^\n{]*\{/m)||has(/^[ \t]*(?:Host|HostName|IdentityFile|ProxyCommand)[ \t]+\S/m))return 'conf';
 if(has(/^[ \t]*@echo[ \t]+off\b/im)||has(/^[ \t]*(?:rem[ \t]|::)/im)||has(/%~?\w+%/)&&has(/^[ \t]*(?:set|if|goto|call)[ \t]/im))return 'bat';
 if(has(/\b(?:Get|Set|New|Remove|Add|Start|Stop|Write|Import|Export|Invoke|Test|Copy|Move|Out|Select|Where|ForEach)-[A-Z][A-Za-z]+/)||has(/^[ \t]*\$[\w:]+[ \t]*=/m)||has(/^[ \t]*param[ \t]*\(/im))return 'powershell';
 if(has(/^[ \t]*(?:SELECT|INSERT|UPDATE|DELETE|CREATE|ALTER|DROP|WITH|GRANT)\s[\s\S]{0,2000}?\b(?:FROM|INTO|TABLE|SET|VIEW|INDEX|DATABASE|AS|ON)\b/im))return 'sql';
 if(has(/^[ \t]*(?:package[ \t]+[\w.]+|(?:public|private|internal|protected)[ \t]+(?:static[ \t]+)?(?:class|fun|void|val|interface)\b|fun[ \t]+\w+|val[ \t]+\w+[ \t]*[:=]|func[ \t]+\w+|using[ \t]+System)/m))return 'clike';
 if(has(/^[ \t]*(?:def[ \t]+\w+[ \t]*\(|class[ \t]+\w+.*:[ \t]*$|if[ \t]+__name__)/m)||has(/^[ \t]*(?:from[ \t]+[\w.]+[ \t]+import[ \t]|import[ \t]+[\w.]+[ \t]*$)/m)&&!has(/[{};][ \t]*$/m))return 'python';
 // Commands typed at the start of a line (indented ones may be a YAML script block).
 if(has(/^(?:(?:git|npm|npx|pnpm|yarn|docker|kubectl|curl|wget|ssh|scp|cd|ls|sudo|apt|apt-get|brew|pip|pip3|echo|export|source|chmod|chown|mkdir|cp|mv|rm|systemctl|adb|gradle)(?=[ \t]|$)|\.\/\S)/m))return 'shell';
 if(has(/^[ \t]*(?:(?:const|let|var|function)[ \t]|import[ \t].*[ \t]from[ \t]|import[ \t]*['"{]|export[ \t]+(?:default|const|let|var|function|class|async|type|interface|\{)|module\.exports)|=>/m))return 'js';
 if(has(/^[ \t]*\[[^\]\n]+\][ \t]*$/m)&&has(/^[ \t]*[\w."-]+[ \t]*=/m)||has(/^[ \t]*(?:export[ \t]+)?[A-Z][A-Z0-9_]*=/m))return 'ini';
 if(has(/^[ \t]*(?:-[ \t]+)?[\w"'.-]+[ \t]*:(?:[ \t]|$)/m)&&!has(/[;{][ \t]*$/m))return 'yaml';
 if(has(/\{/)&&has(/(?<![\w-])[\w-]+[ \t]*:[ \t]*[^;{}\n]{1,300};/))return 'css';
 if(has(/^[ \t]*[\w.-]+[ \t]*=/m))return 'ini';
 if(has(/(?:^|\s)#\s/m))return 'conf';
 return 'text';
}
// The format a config is drawn in: the one chosen, or else the guess (kept per record value, since lists redraw often).
const guessed=new WeakMap();
function formatOf(r){
 if(grammars[r.lang])return r.lang;
 if(!guessed.has(r))guessed.set(r,detectLang(r.body));
 return guessed.get(r);
}
// One element per line, so the line numbers (drawn by CSS, never copied) stay beside lines that wrap. Returns the count.
function renderCode(element,code,format){
 const source=(code||'').replace(/\r\n?/g,'\n').replace(/\n+$/,''),lines=[];
 const newLine=()=>{const line=document.createElement('span');line.className='code-line';lines.push(line);return line;};
 let line=newLine();
 for(const [type,text] of tokenize(source,grammars[format]||[]))text.split('\n').forEach((part,index)=>{
  if(index)line=newLine();if(!part)return;
  if(!type){line.append(part);return;}
  const span=document.createElement('span');span.className='tk-'+type;span.textContent=part;line.append(span);
 });
 element.style.setProperty('--gutter',String(lines.length).length+'ch');element.replaceChildren(...lines);
 return lines.length;
}
// 今天 14:30, 昨天 14:30, 11月24日 14:30, or 2025年11月24日 for other years.
function shortTime(ms){
 const d=new Date(ms),now=new Date(),day=x=>new Date(x.getFullYear(),x.getMonth(),x.getDate()).getTime();
 const hm=String(d.getHours()).padStart(2,'0')+':'+String(d.getMinutes()).padStart(2,'0'),days=Math.round((day(now)-day(d))/86400000);
 if(days===0)return '今天 '+hm;if(days===1)return '昨天 '+hm;
 return d.getFullYear()===now.getFullYear()?(d.getMonth()+1)+'月'+d.getDate()+'日 '+hm:d.getFullYear()+'年'+(d.getMonth()+1)+'月'+d.getDate()+'日';
}
function promptVariables(template){return [...new Set([...(template||'').matchAll(/\{\{([^{}]+)\}\}/g)].map(m=>m[1]))];}
// The runs of one repeated character in a selected piece of a line, longest first: all of it from two characters on, or
// the runs of three and more (at most three of them, spaces left out) when the selection holds other characters too.
function sameRuns(text){
 text=text.replace(/^[\r\n]+|[\r\n]+$/g,'');if(/[\r\n]/.test(text))return [];
 const runs=[];
 for(const char of text){const last=runs.at(-1);if(last?.char===char)last.count++;else runs.push({char,count:1});}
 if(runs.length===1)return runs[0].count>1?runs:[];
 return runs.filter(({char,count})=>count>2&&char.trim()).sort((a,b)=>b.count-a.count).slice(0,3);
}
export {sameRuns,codeTokens,detectLang,fenceFormats,firstLink,formatNames,formatOf,formats,htmlToMarkdown,linkTarget,pasteRich,plainText,promptVariables,renderCode,renderInline,renderLinked,renderRich,renderSite,richPaste,shortTime,splitRow,tabCells,tableBlock,tableRule,tabsToMarkdown};
