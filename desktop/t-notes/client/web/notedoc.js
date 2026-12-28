// What a note of the notebook is made of, for the desktop and the phone page. Its text is a small set of HTML tags and
// styles, everything else is dropped (tidy). Styles are stored as data-s: the page's rules forbid style attributes in
// parsed HTML, so they are read from there and set one by one. Pictures are named by id (pictures.js holds them), code
// keeps its language and file name.
import {codeTokens,linkTarget} from './rich.js';
import {codeName,detectCode,renderAnswer} from './bank.js';
import {icon} from './noteicons.js';

export {icon};
export function h(tag,props={},...children){
 const e=document.createElement(tag);
 for(const [key,value] of Object.entries(props)){
  if(value===undefined||value===null||value===false)continue;
  if(key.startsWith('on'))e.addEventListener(key.slice(2),value);
  else if(key==='class')e.className=value;else if(key==='text')e.textContent=value;else if(key==='style')e.style.cssText=value;
  else if(key in e&&key!=='list')e[key]=value;else e.setAttribute(key,value);
 }
 if(tag==='button'&&!props.type)e.type='button';
 e.append(...children.flat().filter(child=>child!==null&&child!==undefined&&child!==false));return e;
}

const keep={P:'p',DIV:'p',H1:'h1',H2:'h2',H3:'h3',H4:'h4',H5:'h5',H6:'h6',UL:'ul',OL:'ol',LI:'li',BLOCKQUOTE:'blockquote',HR:'hr',TABLE:'table',THEAD:'thead',TBODY:'tbody',TR:'tr',TD:'td',TH:'th',B:'strong',STRONG:'strong',I:'em',EM:'em',U:'u',S:'s',STRIKE:'s',DEL:'s',CODE:'code',A:'a',SPAN:'span',FONT:'span',BR:'br',IMG:'img',PRE:'pre'};
const styleNames=['font-family','font-size','color','background-color','text-align','line-height','margin-left'],blocks='p,h1,h2,h3,h4,h5,h6,ul,ol,li,blockquote,hr,table,pre';
export const isPicture=id=>/^[\da-f]{8}(?:-[\da-f]{4}){3}-[\da-f]{12}$/.test(id||''),isWidth=width=>/^\d{1,3}(?:\.\d+)?%$/.test(width);
const scratch=document.createElement('i');
function styleOf(node){if(!node.style.length)scratch.style.cssText=node.dataset.s||node.getAttribute('style')||'';return node.style.length?node.style:scratch.style;}
export function tidy(from,into){
 for(const node of from.childNodes){
  if(node.nodeType===3){const text=node.data.replace(/\u200b/g,'');if(text)into.append(text);continue;}
  if(node.nodeType!==1)continue;
  if(node.readCode){const {code,lang,file}=node.readCode();into.append(h('pre',{'data-lang':lang,'data-file':file||null,text:code}));continue;}
  const tag=node.tagName==='DIV'&&node.querySelector('div,'+blocks)?null:keep[node.tagName];if(!tag){if(!['SCRIPT','STYLE','TEMPLATE'].includes(node.tagName))tidy(node,into);continue;}
  const e=document.createElement(tag);
  if(tag==='pre'){e.dataset.lang=node.dataset.lang||'';if(node.dataset.file)e.dataset.file=node.dataset.file;e.textContent=node.textContent;into.append(e);continue;}
  if(tag==='img'){if(!isPicture(node.dataset.img))continue;const {width}=styleOf(node);e.dataset.img=node.dataset.img;e.alt=node.alt;if(isWidth(width))e.style.width=width;into.append(e);continue;}
  if(tag==='a'){const href=linkTarget(node.getAttribute('href')||'');if(!href){tidy(node,into);continue;}e.setAttribute('href',href);}
  if(tag==='ul'&&node.classList.contains('check'))e.className='check';
  if(tag==='li'&&node.hasAttribute('data-done'))e.setAttribute('data-done','');
  const style=styleOf(node);
  for(const name of styleNames){const value=style.getPropertyValue(name);if(value&&!/url|expression/i.test(value)&&value!=='transparent')e.style.setProperty(name,value);}
  tidy(node,e);
  if(tag==='span'&&!e.style.length){into.append(...e.childNodes);continue;}
  if(['strong','em','u','s','code','span','a'].includes(tag)&&!e.childNodes.length)continue;
  into.append(e);
 }
 return into;
}
// Tidied elements as they are stored.
export function packed(box){
 for(const e of box.querySelectorAll('[style]')){const text=e.getAttribute('style');e.removeAttribute('style');if(text)e.dataset.s=text;}
 return box.innerHTML;
}
export const parse=doc=>{const t=document.createElement('template');t.innerHTML=doc;return t.content;};
export const picturesIn=doc=>[...new Set([...doc.matchAll(/ data-img="([^"]+)"/g)].map(m=>m[1]).filter(isPicture))];

export function fromMarkdown(text){
 const box=h('div'),heads=[...text.matchAll(/^\s*(`{3,}|~{3,})([^\n]*)\n[\s\S]*?(?:^\s*\1|$(?![\s\S]))/gm)].map(m=>m[2].trim());
 renderAnswer(box,text.replace(/^\s*!\[(.*?)\]\(img:([\w-]+)\)\s*$/gm,'\n\u0001$2\u0001$1\n'));
 [...box.querySelectorAll('.bank-code')].forEach((old,i)=>{const [lang='',...file]=(heads[i]||'').split(/\s+/),code=old.querySelector('pre').textContent;old.replaceWith(h('pre',{'data-lang':lang||detectCode(code),'data-file':file.join(' ')||null,text:code}));});
 for(const head of box.querySelectorAll('.md-h'))head.replaceWith(h('h'+Math.min(6,head.getAttribute('aria-level')||2),{},[...head.childNodes]));
 for(const e of box.querySelectorAll('colgroup'))e.remove();
 const walk=document.createTreeWalker(box,NodeFilter.SHOW_TEXT),texts=[];while(walk.nextNode())texts.push(walk.currentNode);
 for(const t of texts)if(!t.parentElement.closest('pre')&&t.data.includes('\n'))t.replaceWith(...t.data.split('\n').flatMap((line,i)=>i?[h('br'),line]:[line]));
 for(const p of [...box.querySelectorAll('.bank-p')]){
  if(p.textContent.startsWith('\u0001')){const [,id,name]=p.textContent.split('\u0001');p.replaceWith(h('p',{},h('img',{'data-img':id,alt:name})));continue;}
  if(p.parentElement.tagName==='LI'){const next=p.nextElementSibling;p.replaceWith(...p.childNodes,...(next?.classList.contains('bank-p')?[h('br')]:[]));}
 }
 for(const li of box.querySelectorAll('li')){const mark=/^\s*([☐☑]) ?/.exec(li.firstChild?.data||'');if(!mark)continue;li.firstChild.data=li.firstChild.data.slice(mark[0].length);li.parentElement.classList.add('check');if(mark[1]==='☑')li.setAttribute('data-done','');}
 return packed(tidy(box,h('div')));
}

// What the lists and the search know of a note; worked out once per version of it.
const known=new WeakMap();
export function about(r){
 let n=known.get(r);if(n)return n;
 const box=h('div');box.append(parse(r.body||''));const codes=[...box.querySelectorAll('pre')];n={};
 n.langs=[...new Set(codes.map(pre=>codeName(pre.dataset.lang||'text')))];n.firstCode=codes[0]?.textContent.split('\n').find(line=>line.trim())||'';
 const parts=[...box.querySelectorAll('p,h1,h2,h3,h4,h5,h6,li,td,th,pre')].filter(e=>!e.querySelector('p,li'));
 n.lines=parts.flatMap(e=>e.textContent.split('\n')).map(line=>line.trim()).filter(Boolean);n.all=(r.title+'\n'+(r.tag||'')+'\n'+n.lines.join('\n')).toLowerCase();
 n.letters=box.textContent.replace(/\s/g,'').length;n.pictures=box.querySelectorAll('img').length;for(const pre of codes)pre.remove();
 n.plain=[...box.querySelectorAll('p,h1,h2,h3,h4,h5,h6,li,tr')].filter(e=>!e.querySelector('p,li')).map(e=>e.tagName==='TR'?[...e.children].map(c=>c.textContent).join(' · '):e.textContent).join(' ').replace(/\s+/g,' ').trim();
 known.set(r,n);return n;
}
// Tidied elements as plain text, for the clipboard.
export function plainOf(box,depth=0){
 const out=[],inline=node=>node.nodeName==='BR'?'\n':node.nodeType===3?node.data:[...node.childNodes].map(inline).join('');let line='';
 const flush=()=>{if(line.trim())out.push(line);line='';};
 for(const node of box.childNodes){
  if(node.nodeType===3||!node.matches(blocks)){line+=inline(node);continue;}
  flush();
  if(node.matches('ul,ol'))[...node.children].forEach((li,i)=>{const mark=node.className==='check'?(li.hasAttribute('data-done')?'☑ ':'☐ '):node.tagName==='OL'?i+1+'. ':'- ';out.push('  '.repeat(depth)+mark+plainOf(li,depth+1));});
  else if(node.tagName==='TABLE')for(const row of node.rows)out.push([...row.cells].map(cell=>plainOf(cell).replace(/\n/g,' ')).join('\t'));
  else if(node.matches('blockquote,li'))out.push(plainOf(node,depth));
  else if(node.tagName==='PRE')out.push(node.textContent);
  else if(node.tagName==='HR')out.push('---');
  else out.push(inline(node));
 }
 flush();return out.join('\n');
}
export const noteText=r=>[r.title,plainOf(parse(r.body||''))].filter(Boolean).join('\n\n');
// Copying a part of a note keeps its looks, code and pictures when it is pasted into another note.
export function copyOut(event,root){
 const selection=getSelection();if(event.target.closest?.('textarea,input')||!selection.rangeCount||selection.isCollapsed)return false;
 const range=selection.getRangeAt(0),part=range.cloneContents(),cards=[...root.querySelectorAll('.nb-code')].filter(card=>range.intersectsNode(card));
 // Within one block of code the plain text is what is wanted.
 if(cards.length===1&&cards[0].contains(range.commonAncestorContainer))return false;
 [...part.querySelectorAll('.nb-code')].forEach((copy,i)=>{if(cards[i])copy.readCode=cards[i].readCode;});
 const box=tidy(part,h('div',{'data-tnotes-note':''}));
 event.clipboardData.setData('text/html',box.outerHTML);event.clipboardData.setData('text/plain',plainOf(box));event.preventDefault();return true;
}

export function codeLines(pre,code,name){
 const lines=[];let line;const next=()=>{line=h('span',{class:'nb-line'});lines.push(line);};next();
 for(const [type,text] of codeTokens(code,name))text.split('\n').forEach((part,i)=>{if(i)next();if(part)line.append(type?h('span',{class:'tk-'+type,text:part}):part);});
 pre.style.setProperty('--gutter',String(lines.length).length+'ch');pre.replaceChildren(...lines);return lines.length;
}
export function copyButton(read,copy){
 const label=h('span',{text:'复制'});
 return h('button',{onclick:async()=>{await copy(read());label.textContent='已复制';setTimeout(()=>{label.textContent='复制';},1400);}},icon('copy'),label);
}
function codeBlock(code,lang,file,copy){
 const name=lang||detectCode(code),pre=h('pre',{class:'nb-pre',tabIndex:0,'aria-label':'代码'}),count=codeLines(pre,code,name),long=count>18,box=h('div',{class:'nb-code'+(long?' folded':'')});
 const wrap=h('button',{title:'长行自动换行','aria-label':'长行自动换行','aria-pressed':'false',onclick:()=>wrap.setAttribute('aria-pressed',String(box.classList.toggle('wrap')))},icon('wrap-text'));
 box.append(h('div',{class:'nb-code-head'},h('b',{text:codeName(name)}),file&&h('span',{class:'file',text:file,title:file}),h('span',{class:'lines',text:count+' 行'}),h('span',{class:'gap'}),wrap,copyButton(()=>code,copy)),pre);
 box.readCode=()=>({code,lang,file});
 if(long){const more=h('button',{class:'nb-unfold'}),label=()=>{const folded=box.classList.contains('folded');more.replaceChildren(icon(folded?'chevron-down':'chevron-up'),folded?`展开全部 ${count} 行`:'收起');};more.onclick=()=>{box.classList.toggle('folded');label();if(box.classList.contains('folded'))box.scrollIntoView({block:'nearest'});};label();box.append(more);}
 return box;
}
// What reading and writing share.
export function dress(element,pictures){
 for(const img of element.querySelectorAll('img'))if(!img.src)pictures.show(img);
 for(const code of element.querySelectorAll('code'))code.className='md-code';
 return element;
}
// A picture made small in the note, in full.
function enlarge(img){
 if(!img.src)return;
 const box=h('dialog',{class:'nb-large','aria-label':img.alt||'图片',onclick:()=>box.close(),onclose:()=>box.remove()},h('img',{src:img.src,alt:img.alt}));
 document.body.append(box);box.showModal();
}
// The note as it is read. `tick` gets the text with a box of a list ticked.
export function drawBody(element,doc,{pictures,copy,openLink,tick}){
 element.replaceChildren();tidy(parse(doc),element);dress(element,pictures);
 for(const pre of element.querySelectorAll('pre'))pre.replaceWith(codeBlock(pre.textContent,pre.dataset.lang,pre.dataset.file,copy));
 for(const table of element.querySelectorAll('table')){
  const names=[...table.querySelectorAll('thead th')].map(th=>th.textContent);table.className='md-table';for(const row of table.querySelectorAll('tbody tr'))[...row.children].forEach((cell,i)=>{if(names[i])cell.dataset.label=names[i];});
  const box=h('div',{class:'md-table-wrap'});table.replaceWith(box);box.append(table);
 }
 for(const a of element.querySelectorAll('a')){a.className='web-link';a.target='_blank';a.rel='noopener noreferrer';}
 element.oncopy=event=>copyOut(event,element);
 element.onclick=event=>{
  const a=event.target.closest?.('a');if(a&&openLink){event.preventDefault();openLink(a.href);return;}
  if(event.target.tagName==='IMG'){enlarge(event.target);return;}
  const li=event.target.closest?.('ul.check>li');if(!tick||!li||event.clientX>li.getBoundingClientRect().left+24)return;
  const at=[...element.querySelectorAll('ul.check>li')].indexOf(li),box=h('div');box.append(parse(doc));
  box.querySelectorAll('ul.check>li')[at].toggleAttribute('data-done');li.toggleAttribute('data-done');doc=box.innerHTML;tick(doc);
 };
}
