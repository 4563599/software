// Writing in the notebook: the note looks while written as it does when read. Used by the desktop and the phone page.
// The browser's own editing commands do most of the work. The page's rules keep them from setting styles, so what they
// wrote is set again one by one (see fix). Undo is kept here, since the browser's would not know the other changes.
import {codeTokens,htmlToMarkdown,linkTarget} from './rich.js';
import {codeName,detectCode} from './bank.js';
import {codeLines,copyButton,copyOut,dress,fromMarkdown,h,icon,packed,parse,tidy} from './notedoc.js';

const fonts=[['','默认字体'],['"Microsoft YaHei"','微软雅黑'],['SimSun','宋体'],['SimHei','黑体'],['KaiTi','楷体'],['Arial','Arial'],['"Times New Roman"','Times New Roman'],['Consolas','Consolas']];
const sizes=[12,13,14,15,16,18,20,24,28,32],inks=['','#647078','#c2302e','#c05a00','#8a6d00','#2f7d32','#00796b','#2563eb','#7c3aed','#be185d'],marks=['','#fff1a8','#ffe0c2','#fbd5d5','#d6f0d8','#d3ebf7','#dbe6fd','#eadcfb','#e6eaed'];
const inkNames=['默认','灰色','红色','橙色','土黄','绿色','青色','蓝色','紫色','玫红'],markNames=['不标记','黄色','橙色','红色','绿色','青色','蓝色','紫色','灰色'];
const blockNames={P:'正文',H1:'一级标题',H2:'二级标题',H3:'三级标题',H4:'四级标题',H5:'五级标题',H6:'六级标题'},codeLangs=['kotlin','java','xml','json','bash','powershell','sql','javascript','typescript','html','css','python','yaml','properties','gradle','text'];
const written='p,h1,h2,h3,h4,h5,h6,li,td,th';

export let closePop=()=>{};
// A small panel under (or over) a button; the text keeps its selection while it is used.
export function pop(anchor,content){
 const again=anchor.getAttribute('aria-expanded')==='true';closePop();if(again)return;
 const high=window.visualViewport?.height||innerHeight,box=h('div',{class:'nb-pop',onmousedown:e=>{if(!e.target.closest('input'))e.preventDefault();}},content);document.body.append(box);
 const at=anchor.getBoundingClientRect(),below=at.bottom+6+box.offsetHeight<high-6;
 box.style.left=Math.max(8,Math.min(at.left,innerWidth-box.offsetWidth-8))+'px';box.style.top=(below?at.bottom+5:Math.max(8,at.top-box.offsetHeight-5))+'px';anchor.setAttribute('aria-expanded','true');
 const away=e=>{if(e.type==='keydown'?e.key!=='Escape':box.contains(e.target)||anchor.contains(e.target))return;if(e.type==='keydown'){e.preventDefault();e.stopPropagation();}closePop();};
 closePop=()=>{box.remove();anchor.setAttribute('aria-expanded','false');document.removeEventListener('pointerdown',away,true);document.removeEventListener('keydown',away,true);closePop=()=>{};};
 document.addEventListener('pointerdown',away,true);document.addEventListener('keydown',away,true);
}
export const popItem=(name,label,go,on)=>h('button',{class:'nb-pop-item'+(on?' on':''),onclick:go},name&&icon(name),h('span',{},label),on&&icon('check'));

// What a toolbar button does, with its keys, in a small dark label below it.
let tipBox=null;
if(matchMedia('(hover:hover)').matches){
 const hide=()=>{tipBox?.remove();tipBox=null;};
 document.addEventListener('mouseover',e=>{
  const b=e.target.closest?.('[data-tip]');if(tipBox?.of===b)return;hide();if(!b||b.getAttribute('aria-expanded')==='true')return;
  tipBox=h('div',{class:'nb-tip',role:'tooltip'},b.dataset.tip,b.dataset.key&&h('small',{text:b.dataset.key}));tipBox.of=b;document.body.append(tipBox);
  const at=b.getBoundingClientRect(),up=at.bottom+tipBox.offsetHeight+14>innerHeight;tipBox.classList.toggle('up',up);tipBox.style.left=Math.max(6,Math.min(at.left+at.width/2-tipBox.offsetWidth/2,innerWidth-tipBox.offsetWidth-6))+'px';tipBox.style.top=(up?at.top-tipBox.offsetHeight-9:at.bottom+9)+'px';
 });
 document.addEventListener('mousedown',hide,true);document.addEventListener('keydown',hide,true);
}

// `hooks`: pictures (pictures.js), copy(text), say(text), ask(title,value) and changed(), which hears of every change.
export function richEditor(doc,{pictures,copy,say,ask,changed},phone=false){
 const root=h('div',{class:'nb-body nb-write',contentEditable:'true',role:'textbox','aria-multiline':'true','aria-label':'内容'}),frame=h('div',{class:'nb-frame'},root);
 const exec=(name,value=null,css=true)=>{document.execCommand('styleWithCSS',false,css);document.execCommand(name,false,value);hydrate();};
 root.spellcheck=false;
 let range=null,past=[],future=[],shot,timer,size=0,painter=null,tableBar=null,picked=null,composing=false,adding=Promise.resolve();
 // ---- What is written, and where the caret is: in which paragraph, item or cell, and after how many characters.
 const read=()=>{const box=tidy(root,h('div'));while(box.lastChild?.nodeName==='P'&&!box.lastChild.textContent.trim()&&!box.lastChild.querySelector('img'))box.lastChild.remove();return packed(box);};
 const parts=()=>[...root.querySelectorAll(written)].filter(b=>!b.closest('.nb-code'));
 const spot=()=>{if(!range)return null;const all=parts(),one=(node,offset)=>{const i=all.findLastIndex(b=>b.contains(node));if(i<0)return [0,0];const r=document.createRange();r.setStart(all[i],0);r.setEnd(node,offset);return [i,r.toString().length];};return [one(range.startContainer,range.startOffset),one(range.endContainer,range.endOffset)];};
 const goTo=place=>{
  if(!place)return;const all=parts(),r=document.createRange(),one=([i,chars],set)=>{const b=all[Math.min(i,all.length-1)];if(!b)return;const walk=document.createTreeWalker(b,NodeFilter.SHOW_TEXT);let last=null;while(walk.nextNode()){last=walk.currentNode;if(chars<=last.length){r[set](last,chars);return;}chars-=last.length;}last?r[set](last,last.length):r[set](b,0);};
  one(place[0],'setStart');one(place[1],'setEnd');choose(r);
 };
 // The same selection after its nodes were moved.
 const hold=()=>{if(!range)return ()=>{};const {startContainer:a,startOffset:i,endContainer:b,endOffset:j}=range,at=spot();return ()=>{if(!root.contains(a)||!root.contains(b)){goTo(at);return;}const r=document.createRange();r.setStart(a,Math.min(i,a.length??a.childNodes.length));r.setEnd(b,Math.min(j,b.length??b.childNodes.length));choose(r);};};
 const choose=r=>{const s=getSelection();s.removeAllRanges();s.addRange(r);range=r.cloneRange();};
 const follow=()=>{const s=getSelection();if(s.rangeCount&&root.contains(s.anchorNode))range=s.getRangeAt(0).cloneRange();};
 const into=(node,end=false)=>{const r=document.createRange();r.selectNodeContents(node);r.collapse(!end);root.focus({preventScroll:true});choose(r);node.scrollIntoView?.({block:'nearest'});};
 const element=()=>{const node=range?.startContainer;return node&&(node.nodeType===1?node:node.parentElement);},inside=selector=>{const found=element()?.closest(selector);return found&&root.contains(found)&&found!==root?found:null;};
 const top=()=>{let node=range?.startContainer;while(node&&node.parentNode!==root)node=node.parentNode;return node;};
 // Every paragraph, heading, list item or cell the selection touches.
 const blocks=()=>{const all=parts().filter(b=>range?.intersectsNode(b)&&!b.querySelector('p,li'));return all.length?all:[top()].filter(node=>node?.nodeType===1);};
 // ---- Drawing and history
 function load(text){
  root.replaceChildren();tidy(parse(text),root);dress(root,pictures);
  for(const pre of root.querySelectorAll('pre'))pre.replaceWith(codeCard(pre.textContent,pre.dataset.lang,pre.dataset.file));
  room();
 }
 const room=()=>{if(!root.lastElementChild||root.lastElementChild.matches('.nb-code,table,hr'))root.append(h('p',{},h('br')));root.classList.toggle('blank',root.children.length===1&&root.firstElementChild.tagName==='P'&&!root.textContent&&!root.querySelector('img'));};
 const note=()=>{clearTimeout(timer);timer=0;room();const text=read();if(text!==shot.doc){past.push(shot);if(past.length>200)past.shift();future=[];}shot={doc:text,at:spot()};if(picked&&!picked.img.isConnected)hideBars();else placeBars();show();changed();};
 const later=()=>{clearTimeout(timer);room();timer=setTimeout(note,350);changed();};
 const back=next=>{shot=next;load(next.doc);root.focus({preventScroll:true});goTo(next.at);hideBars();show();changed();};
 const undo=()=>{note();const next=past.pop();if(next){future.push(shot);back(next);}},redo=()=>{if(timer)note();const next=future.pop();if(next){past.push(shot);back(next);}};
 // Every command: the selection back into the text, the change, one step of history.
 const run=change=>{closePop();if(timer)note();root.focus({preventScroll:true});if(range)choose(range);else into(root.lastElementChild,true);change();follow();fix();note();};
 // Styles the browser wrote but was not allowed to apply: the attribute says one thing, the element still wears another.
 function hydrate(){for(const e of root.querySelectorAll('[style]')){const text=e.getAttribute('style');if(text!==e.style.cssText)e.style.cssText=text;}}
 // The browser writes a new size as <font size=7>, and "default" as a marker: here they become what they mean.
 function fix(){
  hydrate();const odd=root.querySelectorAll('font[size="7"],[style*="nb-default"],[style*="rgb(1, 2, 3)"],[style*="transparent"],[style*="rgba(0, 0, 0, 0)"]');if(!odd.length)return;
  const restore=hold();
  for(const f of odd){
   if(f.style.fontFamily.includes('nb-default'))f.style.fontFamily='';if(f.style.color==='rgb(1, 2, 3)')f.style.color='';if(/transparent|rgba\(0, 0, 0, 0\)/.test(f.style.backgroundColor))f.style.backgroundColor='';
   if(f.tagName==='FONT'){const s=h('span');s.append(...f.childNodes);for(const old of s.querySelectorAll('[style]'))old.style.fontSize='';if(size)s.style.fontSize=size+'px';f.replaceWith(s);}
  }
  restore();
 }
 // ---- Blocks
 // At the caret: an empty paragraph gives way, one with text is parted there.
 function insert(node){
  const now=top();
  if(!now)root.append(node);
  else if(/^(P|H[1-6])$/.test(now.nodeName)){
   if(!range.collapsed)range.deleteContents();
   const r=document.createRange();r.setStart(range.startContainer,range.startOffset);r.setEnd(now,now.childNodes.length);
   const rest=now.cloneNode(false);rest.append(r.extractContents());const empty=e=>!e.textContent.trim()&&!e.querySelector('img');
   now.after(node);if(!empty(rest))node.after(rest);if(empty(now))now.remove();
  }else now.after(node);
  if(!node.nextElementSibling)node.after(h('p',{},h('br')));dress(root,pictures);return node;
 }
 function table(rows,columns){
  const cell=tag=>h(tag,{},h('br')),row=tag=>h('tr',{},Array.from({length:columns},()=>cell(tag)));
  run(()=>{const made=insert(h('table',{},h('thead',{},row('th')),h('tbody',{},Array.from({length:rows-1},()=>row('td')))));into(made.querySelector('th'));});
 }
 function codeCard(code='',lang='',file=''){
  let chosen=lang;const pre=h('pre',{class:'nb-pre','aria-hidden':'true'}),area=h('textarea',{value:code,'aria-label':'代码',placeholder:'把代码粘贴到这里',wrap:'off'}),name=h('input',{class:'file',value:file||'',placeholder:'文件名（可不填）','aria-label':'文件名',maxLength:80,oninput:()=>later()}),auto=h('option',{value:''});
  const pick=h('select',{'aria-label':'代码语言',onchange:()=>{chosen=pick.value;draw();later();}},auto,codeLangs.map(id=>h('option',{value:id,text:codeName(id)})));if(lang&&!codeLangs.includes(lang))pick.append(h('option',{value:lang,text:codeName(lang)}));pick.value=lang;area.spellcheck=false;
  const known=()=>chosen||detectCode(area.value)||'text',draw=()=>{codeLines(pre,area.value||'',known());area.style.setProperty('--gutter',pre.style.getPropertyValue('--gutter'));auto.textContent=area.value.trim()&&!chosen?`自动（${codeName(known())}）`:'自动识别';};
  const leave=()=>{if(!box.nextElementSibling)box.after(h('p',{},h('br')));into(box.nextElementSibling);};
  const box=h('div',{class:'nb-code writing',contentEditable:'false'},h('div',{class:'nb-code-head'},pick,name,h('span',{class:'gap'}),copyButton(()=>area.value,copy),h('button',{title:'删除代码块','aria-label':'删除代码块',onclick:()=>{const next=box.nextElementSibling;box.remove();note();if(next)into(next);}},icon('trash-2'))),h('div',{class:'nb-code-scroll'},h('div',{class:'nb-code-sheet'},pre,area)));
  area.addEventListener('input',()=>{draw();later();});
  area.addEventListener('keydown',k=>{
   if(k.isComposing)return;
   if((k.ctrlKey||k.metaKey)&&k.key.toLowerCase()==='z'||(k.ctrlKey||k.metaKey)&&k.key.toLowerCase()==='y'){k.stopPropagation();return;}
   if(k.key==='Tab'){
    k.preventDefault();const {selectionStart:a,selectionEnd:b,value}=area,from=value.lastIndexOf('\n',a-1)+1,old=value.slice(from,b);
    if(!k.shiftKey&&!value.slice(a,b).includes('\n'))document.execCommand('insertText',false,'    ');
    else{const text=k.shiftKey?old.replace(/^ {1,4}/gm,''):old.replace(/^/gm,'    ');if(text===old)return;area.setSelectionRange(from,b);document.execCommand('insertText',false,text);area.setSelectionRange(a===b?from+text.length:from,from+text.length);}
   }
   if(k.key==='Enter'&&!k.ctrlKey){k.preventDefault();const from=area.value.lastIndexOf('\n',area.selectionStart-1)+1,line=area.value.slice(from,area.selectionStart);document.execCommand('insertText',false,'\n'+/^\s*/.exec(line)[0]+(/[{([]\s*$/.test(line)?'    ':''));}
   if(k.key==='Escape'||k.key==='Enter'&&k.ctrlKey||k.key==='ArrowDown'&&area.selectionStart===area.value.length){k.preventDefault();k.stopPropagation();leave();}
  });
  box.readCode=()=>({code:area.value.replace(/\s+$/,''),lang:known(),file:name.value.trim()});box.start=()=>area.focus();draw();return box;
 }
 // With text selected, those paragraphs become the code.
 function code(text='',lang=''){
  let card;run(()=>{
   const chosen=text||range.collapsed?[]:blocks(),tops=new Set(chosen.map(b=>{while(b.parentNode!==root)b=b.parentNode;return b;}));
   if(tops.size){text=chosen.map(b=>b.innerText.replace(/\n$/,'')).join('\n');card=codeCard(text,lang||detectCode(text));[...tops][0].before(card);for(const b of tops)b.remove();if(!card.nextElementSibling)card.after(h('p',{},h('br')));}
   else card=insert(codeCard(text,lang));
  });card.start();
 }
 // Pictures come in one after another; `finish` waits for them.
 const addPictures=files=>adding=adding.then(async()=>{
  for(const file of files)try{
   const id=await pictures.add(file),img=h('img',{'data-img':id,alt:file.name&&!/^image\.\w+$/.test(file.name)?file.name:'截图'});
   run(()=>{const cell=inside('td,th,li');if(cell){range.deleteContents();range.insertNode(img);dress(root,pictures);into(cell,true);}else into(insert(h('p',{},img)).nextElementSibling);});
   if(!img.complete)await new Promise(done=>{img.onload=img.onerror=done;});
   if(files.length===1&&img.isConnected){pictureTools(img);img.scrollIntoView({block:'nearest'});}
  }catch(e){say(e.message);}
 });
 const files=h('input',{type:'file',accept:'image/*',multiple:true,hidden:true,onchange:()=>{addPictures([...files.files]);files.value='';}});
 async function link(){
  const at=range?.cloneRange(),old=inside('a'),text=at?.toString()||'';closePop();const typed=await ask('链接地址',old?.getAttribute('href')||'');if(!typed)return;const href=linkTarget(typed)||linkTarget('https://'+typed);if(!href){say('这不像一个网页地址');return;}
  range=at;run(()=>{if(old)old.setAttribute('href',href);else if(text)exec('createLink',href);else{const a=h('a',{href,text:typed});range.insertNode(a);into(a,true);}});
 }
 function list(kind){
  const now=inside('ul,ol'),check=now?.classList.contains('check');
  if(kind==='check'){if(check){now.classList.remove('check');exec('insertUnorderedList');return;}if(now?.tagName!=='UL')exec('insertUnorderedList');}
  else if(kind==='ul'&&check){now.classList.remove('check');return;}else{now?.classList.remove('check');exec(kind==='ul'?'insertUnorderedList':'insertOrderedList');}
  follow();
  const made=inside('ul,ol');if(made?.parentElement.tagName==='P'){const restore=hold();made.parentElement.replaceWith(made);restore();}
  if(kind==='check')inside('ul')?.classList.add('check');
 }
 const block=tag=>{const quote=inside('blockquote');exec('formatBlock',quote&&tag==='blockquote'?'p':tag);follow();if(quote&&tag==='blockquote'){const restore=hold();quote.replaceWith(...quote.childNodes);restore();}};
 const indent=by=>{if(inside('li')){exec(by>0?'indent':'outdent');return;}for(const b of blocks()){const next=Math.max(0,(parseFloat(b.style.marginLeft)||0)+by*2);b.style.marginLeft=next?next+'em':'';}};
 const setSize=px=>{size=px;exec('fontSize',7,false);};
 const clear=()=>{exec('removeFormat');for(const b of blocks())b.removeAttribute('style');};
 const own=name=>{for(let node=element();node&&node!==root;node=node.parentElement)if(node.style[name])return node.style[name];return '';};
 const look=()=>({on:['bold','italic','underline','strikeThrough'].filter(name=>document.queryCommandState(name)),size:parseFloat(getComputedStyle(element()).fontSize),font:own('fontFamily'),ink:own('color'),mark:own('backgroundColor')});
 const plainSize=()=>parseFloat(getComputedStyle(root).fontSize);
 const paint=style=>{exec('removeFormat');for(const name of style.on)exec(name,null,false);if(style.font)exec('fontName',style.font);if(style.ink)exec('foreColor',style.ink);if(style.mark)exec('hiliteColor',style.mark);if(style.size!==plainSize()&&!inside('h1,h2,h3,h4,h5,h6'))setSize(style.size);};
 // ---- The toolbar
 const button=(name,label,go,key)=>h('button',{'data-tip':label,'data-key':key,'aria-label':label.split('：')[0],onmousedown:m=>m.preventDefault(),onclick:go},icon(name));
 const cmd=(name,label,exe,key)=>{const b=button(name,label,()=>run(()=>exec(exe,null,false)),key);b.dataset.state=exe;return b;};
 const drop=(cls,label,fill,...inner)=>{const b=h('button',{class:'drop '+cls,'data-tip':label,'aria-label':label,'aria-expanded':'false',onmousedown:m=>m.preventDefault(),onclick:()=>pop(b,fill(b))},...inner,icon('chevron-down'));return b;};
 const blockLabel=h('span',{text:'正文'}),fontLabel=h('span',{text:'默认字体'}),sizeLabel=h('span',{text:'15'}),inkBar=h('i',{class:'ink'}),markBar=h('i',{class:'ink'});let ink='#c2302e',mark='#fff1a8';
 const grid=(list,names,go)=>h('div',{class:'nb-colors'},list.map((value,i)=>h('button',{title:names[i],'aria-label':names[i],class:value?'':'none',style:value?'background:'+value:null,onclick:()=>go(value)})));
 const setInk=value=>{if(value)ink=value;run(()=>exec('foreColor',value||'rgb(1, 2, 3)'));},setMark=value=>{if(value)mark=value;run(()=>exec('hiliteColor',value||'transparent'));};
 const sizeGrid=()=>{
  const label=h('div',{class:'nb-size-label',text:'选几行几列'}),box=h('div',{class:'nb-size'}),light=(r,c)=>{[...box.children].forEach((b,i)=>b.classList.toggle('on',Math.floor(i/8)<r&&i%8<c));label.textContent=r?`${r} 行 ${c} 列`:'选几行几列';};
  for(let r=1;r<=6;r++)for(let c=1;c<=8;c++)box.append(h('button',{'aria-label':`${r} 行 ${c} 列`,onmouseenter:()=>light(r,c),onfocus:()=>light(r,c),onclick:()=>table(r,c)}));return h('div',{},label,box);
 };
 const plus=drop('plus','插入',anchor=>h('div',{class:'nb-insert'},popItem('image','图片',()=>{closePop();files.click();}),popItem('table','表格',()=>{closePop();pop(anchor,sizeGrid());}),popItem('code-xml','代码块',()=>code()),h('div',{class:'nb-pop-line'}),popItem('link','链接',link),popItem('quote','引用',()=>run(()=>block('blockquote'))),popItem('minus','水平线',()=>run(()=>{into(insert(h('hr')).nextElementSibling);}))),icon('circle-plus'),'插入');
 const type=drop('wide','正文和标题',()=>h('div',{class:'nb-types'},Object.entries(blockNames).map(([tag,label])=>{const b=popItem(null,label,()=>run(()=>block(tag.toLowerCase())),blockLabel.textContent===label);b.firstElementChild.className='as-'+tag.toLowerCase();return b;})),blockLabel);
 const font=drop('wide','字体',()=>h('div',{},fonts.map(([family,label])=>{const b=popItem(null,label,()=>run(()=>exec('fontName',family||'nb-default')),fontLabel.textContent===label);if(family)b.firstElementChild.style.fontFamily=family;return b;})),fontLabel);
 const scale=drop('num','字号',()=>h('div',{class:'nb-sizes'},sizes.map(px=>popItem(null,String(px),()=>run(()=>setSize(px)),sizeLabel.textContent===String(px)))),sizeLabel);
 const inkButton=button('baseline','文字颜色',()=>setInk(ink)),markButton=button('highlighter','标记颜色',()=>setMark(mark));inkButton.append(inkBar);markButton.append(markBar);
 const inkMore=drop('only','选文字颜色',()=>grid(inks,inkNames,setInk)),markMore=drop('only','选标记颜色',()=>grid(marks,markNames,setMark));
 const align=drop('icon','对齐',()=>h('div',{},[['align-left','左对齐','left'],['align-center','居中','center'],['align-right','右对齐','right']].map(([name,label,side])=>popItem(name,label,()=>run(()=>{for(const b of blocks())b.style.textAlign=side==='left'?'':side;}),(own('textAlign')||'left')===side))),icon('align-left'));
 const spacing=drop('icon','行距',()=>h('div',{},[['','默认'],['1.2','1.2'],['1.5','1.5'],['2','2.0'],['2.5','2.5']].map(([value,label])=>popItem(null,label,()=>run(()=>{for(const b of blocks())b.style.lineHeight=value;}),(blocks()[0]?.style.lineHeight||'')===value))),icon('list-chevrons-up-down'));
 const undoButton=button('undo-2','撤销',undo,'Ctrl+Z'),redoButton=button('redo-2','重做',redo,'Ctrl+Y'),brush=button('paint-roller','格式刷：点它，再选要套用的文字',()=>{painter=painter||!element()?null:look();show();}),eraser=button('eraser','清除格式',()=>run(clear));
 const bold=cmd('bold','加粗','bold','Ctrl+B'),italic=cmd('italic','斜体','italic','Ctrl+I'),under=cmd('underline','下划线','underline','Ctrl+U'),strike=cmd('strikethrough','删除线','strikeThrough');
 const inline=button('code','行内代码',()=>run(()=>{const old=inside('code');if(old){old.replaceWith(...old.childNodes);return;}const text=range.toString();if(!text||text.includes('\n'))return;const c=h('code',{class:'md-code',text});range.deleteContents();range.insertNode(c);into(c,true);}));
 const check=button('square-check','勾选清单',()=>run(()=>list('check'))),bullets=button('list','列表',()=>run(()=>list('ul'))),numbers=button('list-ordered','编号列表',()=>run(()=>list('ol'))),inset=drop('icon','缩进',()=>h('div',{},popItem('indent-increase','增加缩进',()=>run(()=>indent(1))),popItem('indent-decrease','减少缩进',()=>run(()=>indent(-1)))),icon('indent-increase'));
 const gap=()=>h('i',{class:'line'});
 const bar=h('div',{class:phone?'nb-tools touch':'nb-tools',role:'toolbar','aria-label':'格式'},phone?[plus,undoButton,redoButton,gap(),bold,inkButton,inkMore,markButton,markMore,scale,type,font,gap(),check,bullets,numbers,align,inset,italic,under,strike,inline,eraser]:[undoButton,redoButton,brush,eraser,gap(),plus,gap(),type,font,scale,gap(),bold,italic,under,strike,inkButton,inkMore,markButton,markMore,inline,gap(),check,bullets,numbers,align,inset,spacing],files);
 const plainName=text=>text.replace(/["']/g,'').split(',')[0].trim().toLowerCase();
 function show(){
  undoButton.disabled=!past.length&&!timer;redoButton.disabled=!future.length;brush.setAttribute('aria-pressed',String(!!painter));root.classList.toggle('painting',!!painter);inkBar.style.background=ink;markBar.style.background=mark;
  if(!range||!element()||!root.isConnected)return;const {size:px,font:family,on}=look(),press=(b,yes)=>b.setAttribute('aria-pressed',String(!!yes));
  for(const b of [bold,italic,under,strike])press(b,on.includes(b.dataset.state));
  blockLabel.textContent=blockNames[inside('h1,h2,h3,h4,h5,h6')?.tagName]||'正文';sizeLabel.textContent=String(Math.round(px));fontLabel.textContent=fonts.find(([name])=>name&&plainName(name)===plainName(family))?.[1]||'默认字体';
  const l=inside('ul,ol');press(check,l?.classList.contains('check'));press(bullets,l?.tagName==='UL'&&!l.classList.contains('check'));press(numbers,l?.tagName==='OL');press(inline,inside('code'));
 }
 // ---- Small bars over the table or the picture in use
 function hideBars(){tableBar?.remove();tableBar=null;dropPicture();}
 function dropPicture(){if(!picked)return;picked.bar.remove();picked.grip.remove();picked.img.classList.remove('on');watchSize.unobserve(picked.img);picked=null;}
 const over=(target,b)=>{const a=target.getBoundingClientRect(),f=frame.getBoundingClientRect();b.style.top=Math.max(-6,a.top-f.top-38)+'px';b.style.left=Math.max(0,Math.min(a.left-f.left,f.width-b.offsetWidth))+'px';};
 const barOver=(target,...items)=>{const b=h('div',{class:'nb-bar',onmousedown:m=>m.preventDefault()},items);frame.append(b);over(target,b);return b;};
 function placeBars(){
  if(tableBar)over(tableBar.table,tableBar);if(!picked)return;
  const {img,bar:b,grip}=picked,a=img.getBoundingClientRect(),f=frame.getBoundingClientRect();over(img,b);
  Object.assign(grip.style,{left:a.left-f.left+'px',top:a.top-f.top+'px',width:a.width+'px',height:a.height+'px'});
 }
 const watchSize=new ResizeObserver(()=>placeBars());watchSize.observe(root);
 function tableTools(){
  const cell=inside('td,th'),t=cell?.closest('table');if(!t){tableBar?.remove();tableBar=null;return;}if(tableBar?.table===t)return;tableBar?.remove();
  const at=()=>{const c=inside('td,th');return {cell:c,row:c.parentElement,column:c.cellIndex,rows:[...t.rows]};},act=change=>()=>{if(!inside('td,th'))return;run(()=>change(at()));tableBar?.remove();tableBar=null;tableTools();},b=(label,change,cls)=>h('button',{class:cls,text:label,onclick:act(change)});
  const away=()=>{const next=t.nextElementSibling||t.previousElementSibling;t.remove();room();into(next?.isConnected&&!next.matches('.nb-code')?next:root.lastElementChild);};
  tableBar=barOver(t,b('加一行',({row,cell})=>{const made=h('tr',{},[...row.children].map(()=>h('td',{},h('br'))));if(row.parentElement.tagName==='THEAD'){(t.tBodies[0]||t.appendChild(h('tbody'))).prepend(made);}else row.after(made);into(made.children[cell.cellIndex]);}),b('加一列',({rows,column})=>{for(const row of rows)(row.children[column]||row.lastElementChild).after(h(row.children[0].tagName.toLowerCase(),{},h('br')));}),
   b('删这行',({row,rows})=>{if(rows.length<2){away();return;}const next=rows[rows.indexOf(row)+1]||rows[rows.indexOf(row)-1];row.remove();if(t.tHead&&!t.tHead.rows.length)t.tHead.remove();into(next.children[0]);}),b('删这列',({rows,row,column})=>{if(rows[0].children.length<2){away();return;}for(const each of rows)each.children[column]?.remove();into(row.children[Math.max(0,column-1)]);}),b('删除表格',away,'danger'));tableBar.table=t;
 }
 // The picture in use has a corner to drag on each side and a bar with a few sizes. Its width is a share of the text's, so
 // it fits on the phone too; without one it is as wide as it is.
 const holder=img=>img.closest('td,th,li,blockquote')||img.closest('p,h1,h2,h3,h4,h5,h6')||root;
 const fullWidth=img=>{const box=holder(img),cs=getComputedStyle(box);return box.clientWidth-parseFloat(cs.paddingLeft)-parseFloat(cs.paddingRight);};
 function pictureTools(img){
  hideBars();img.classList.add('on');
  const width=value=>()=>{img.style.width=value;note();pictureTools(img);},now=img.style.width;
  const sized=[['小','30%'],['中','50%'],['大','75%'],['占满','100%'],['原图',''] ].map(([label,value])=>h('button',{class:now===value?'on':'',text:label,title:value?'':'图片本来的大小',onclick:width(value)}));
  const b=h('div',{class:'nb-bar',onmousedown:m=>m.preventDefault()},sized,h('button',{class:'danger',text:'删除图片',onclick:()=>{const p=img.closest(written);img.remove();hideBars();if(p&&!p.textContent.trim()&&!p.querySelector('img,br'))p.append(h('br'));note();if(p)into(p);}}));
  const grip=h('div',{class:'nb-grip'},['nw','ne','sw','se'].map(corner=>h('i',{class:corner,title:'拖动改变大小',onpointerdown:p=>resize(p,img,corner),onmousedown:m=>m.preventDefault()})),h('b',{hidden:true}));
  frame.append(grip,b);picked={img,bar:b,grip,at:range?.startContainer};watchSize.observe(img);placeBars();
 }
 function resize(p,img,corner){
  if(p.button)return;p.preventDefault();p.stopPropagation();
  const knob=p.currentTarget,label=picked.grip.querySelector('b'),before=img.style.width,start=img.getBoundingClientRect(),full=fullWidth(img),ratio=start.width/Math.max(1,start.height);
  // Centred, a picture grows to both sides.
  const both=getComputedStyle(holder(img)).textAlign==='center'?2:1,across=corner.includes('w')?-1:1,down=corner.includes('n')?-1:1;
  knob.setPointerCapture(p.pointerId);picked.bar.hidden=true;label.hidden=false;frame.classList.add('sizing');
  const move=m=>{
   const dx=(m.clientX-p.clientX)*across*both,dy=(m.clientY-p.clientY)*down*ratio,wide=Math.max(Math.min(48,full),Math.min(full,start.width+(Math.abs(dx)>=Math.abs(dy)?dx:dy)));
   img.style.width=Math.round(wide/full*1000)/10+'%';const now=img.getBoundingClientRect();label.textContent=Math.round(now.width)+' × '+Math.round(now.height);placeBars();
  };
  const end=(m,undone)=>{
   for(const [name,run_] of [['pointermove',move],['pointerup',up],['pointercancel',stop]])knob.removeEventListener(name,run_);document.removeEventListener('keydown',escape,true);frame.classList.remove('sizing');
   if(undone)img.style.width=before;else if(img.style.width!==before)note();
   if(img.isConnected)pictureTools(img);
  };
  const up=m=>end(m,false),stop=m=>end(m,true),escape=k=>{if(k.key==='Escape'){k.preventDefault();k.stopPropagation();end(k,true);}};
  knob.addEventListener('pointermove',move);knob.addEventListener('pointerup',up);knob.addEventListener('pointercancel',stop);document.addEventListener('keydown',escape,true);
 }
 // ---- Typing
 const next=(from,backwards)=>{const cells=[...from.closest('table').querySelectorAll('td,th')],to=cells[cells.indexOf(from)+(backwards?-1:1)];if(to){into(to);const r=document.createRange();r.selectNodeContents(to);choose(r);}else if(!backwards){const row=h('tr',{},[...from.parentElement.children].map(()=>h('td',{},h('br')))),t=from.closest('table');(t.tBodies[0]||t.appendChild(h('tbody'))).append(row);into(row.children[0]);note();}};
 const before=()=>{const b=blocks()[0];if(!b||!range?.collapsed)return null;const r=document.createRange();r.setStart(b,0);r.setEnd(range.startContainer,range.startOffset);return {b,text:r.toString().replace(/\u00a0/g,' ')};};
 root.addEventListener('keydown',k=>{
  if(k.isComposing||k.target!==root)return;const mod=(k.ctrlKey||k.metaKey)&&!k.altKey,key=k.key.toLowerCase();
  if(mod&&key==='z'){k.preventDefault();k.shiftKey?redo():undo();}else if(mod&&key==='y'){k.preventDefault();redo();}
  else if(mod&&{b:1,i:1,u:1}[key]){k.preventDefault();run(()=>exec({b:'bold',i:'italic',u:'underline'}[key],null,false));}
  else if(k.key==='Escape'&&(picked||painter)){k.preventDefault();k.stopPropagation();painter=null;dropPicture();show();}
  else if(k.key==='Tab'){const cell=inside('td,th');k.preventDefault();if(cell)next(cell,k.shiftKey);else run(()=>indent(k.shiftKey?-1:1));}
  else if(k.key==='Enter'&&!k.shiftKey){
   const now=before(),fence=now&&/^```([\w+#-]*)$/.exec(now.text);if(fence&&now.b.textContent.length===now.text.length){k.preventDefault();now.b.replaceChildren(h('br'));into(now.b);code('',fence[1]);}
   else if(inside('blockquote')&&now&&!now.b.textContent.trim()){k.preventDefault();run(()=>{const quote=inside('blockquote'),p=h('p',{},h('br'));quote.after(p);if(now.b!==quote)now.b.remove();if(!quote.textContent.trim())quote.remove();into(p);});}
  }
 });
 // "## ", "- ", "1. ", "> " and "[] " at the start of a line, as in Markdown.
 const starts={'# ':()=>block('h1'),'## ':()=>block('h2'),'### ':()=>block('h3'),'#### ':()=>block('h4'),'- ':()=>list('ul'),'* ':()=>list('ul'),'1. ':()=>list('ol'),'> ':()=>block('blockquote'),'[] ':()=>list('check')};
 root.addEventListener('compositionstart',()=>{composing=true;clearTimeout(timer);root.classList.remove('blank');});
 root.addEventListener('compositionend',()=>{composing=false;follow();fix();later();});
 root.addEventListener('input',i=>{
  if(i.target!==root||composing)return;follow();fix();
  const now=i.data===' '&&before();if(now&&now.b.tagName==='P'&&starts[now.text]){const r=document.createRange();r.setStart(now.b,0);r.setEnd(range.startContainer,range.startOffset);r.deleteContents();if(!now.b.textContent)now.b.replaceChildren(h('br'));into(now.b);run(starts[now.text]);return;}
  dropPicture();later();
 });
 root.addEventListener('beforeinput',b=>{if(b.target===root&&/^history/.test(b.inputType)){b.preventDefault();b.inputType==='historyUndo'?undo():redo();}});
 // ---- Copying, pasting and dropping
 const place=(nodes,at)=>{let last=at;for(const node of nodes){const made=node.nodeName==='PRE'?codeCard(node.textContent,node.dataset.lang,node.dataset.file):node;last?last.after(made):insert(made);last=made;}dress(root,pictures);if(last){if(!last.nextElementSibling)last.after(h('p',{},h('br')));into(last.nextElementSibling);}};
 // Pictures inside pasted text: those that come along are taken, addresses on the web are not (nothing is fetched).
 async function taken(page){
  let missing=0;
  for(const img of page.querySelectorAll('img')){
   const data=/^data:(image\/[\w.+-]+);base64,([\s\S]+)$/.exec(img.getAttribute('src')||'');let id=null;
   if(data)try{id=await pictures.add(new Blob([Uint8Array.from(atob(data[2].replace(/\s/g,'')),c=>c.charCodeAt(0))],{type:data[1]}));}catch{}
   if(id)img.replaceWith(h('p',{text:`![${(img.alt||'图片').replace(/[[\]\n]/g,' ')}](img:${id})`}));else{if(!(parseFloat(img.getAttribute('width'))<=2))missing++;img.remove();}
  }
  return missing;
 }
 async function paste(html,text,shots){
  text=text.replace(/\r\n?/g,'\n');const page=html?new DOMParser().parseFromString(html,'text/html').body:null,mine=page?.querySelector('[data-tnotes-note]');
  if(mine){
   const box=tidy(mine,h('div')),whole=[...box.childNodes].some(node=>node.nodeType===1&&node.matches('p,h1,h2,h3,h4,h5,h6,ul,ol,blockquote,hr,table,pre'));
   run(()=>{if(whole&&!inside('td,th')){for(const node of box.childNodes)if(node.nodeType===3)node.replaceWith(h('p',{},node.data));place([...box.childNodes]);return;}range.deleteContents();const last=box.lastChild;if(whole){exec('insertText',text);return;}range.insertNode(h('span',{'data-part':''},...box.childNodes));const part=root.querySelector('[data-part]');part.replaceWith(...part.childNodes);dress(root,pictures);if(last){const r=document.createRange();r.setStartAfter(last);r.collapse(true);choose(r);}});return;
  }
  // Word and Excel add a picture of the text to the text itself.
  if(shots.length&&!page?.textContent.trim()){await addPictures(shots);return;}
  const lang=text.trim().includes('\n')&&!text.includes('```')&&!/[\u3400-\u9fff].*[，。]/.test(text.split('\n')[0])&&!/<table|<img/i.test(html)&&detectCode(text);
  if(lang){code(text.replace(/^\n+|\s+$/g,''),lang);say(`认出是 ${codeName(lang)}，已放进代码块`);return;}
  let source=text;
  if(page){const missing=await taken(page);source=htmlToMarkdown(page.innerHTML)||text;if(missing)say(`有 ${missing} 张图片没有带过来，请单独复制图片再粘贴`);}
  if(!source.trim())return;
  if(!source.includes('\n')&&!/^\s*(?:#{1,6} |!\[)/.test(source)||inside('td,th')){run(()=>exec('insertText',text||source));return;}
  run(()=>place([...parse(fromMarkdown(source)).childNodes].map(node=>{const box=h('div');box.append(node);return tidy(box,h('div')).firstChild;}).filter(Boolean)));
 }
 const pictureFiles=data=>[...data.files].filter(f=>f.type.startsWith('image/'));
 root.addEventListener('paste',p=>{if(p.target.closest?.('.nb-code'))return;p.preventDefault();const data=p.clipboardData;follow();void paste(data.getData('text/html'),data.getData('text/plain'),pictureFiles(data)).catch(e=>say(e.message));});
 root.addEventListener('copy',c=>copyOut(c,root));
 root.addEventListener('cut',c=>{if(copyOut(c,root))run(()=>exec('delete'));});
 frame.addEventListener('dragover',d=>{if([...d.dataTransfer.items].some(item=>item.kind==='file')){d.preventDefault();d.dataTransfer.dropEffect='copy';}});
 frame.addEventListener('drop',d=>{
  if(!d.dataTransfer.files.length)return;d.preventDefault();const shots=pictureFiles(d.dataTransfer);if(!shots.length){say('这里只能放图片');return;}
  const at=document.caretRangeFromPoint?.(d.clientX,d.clientY);if(at&&root.contains(at.startContainer)&&!at.startContainer.parentElement?.closest('.nb-code'))range=at;void addPictures(shots);
 });
 root.addEventListener('dragstart',d=>{if(d.target.tagName==='IMG')d.preventDefault();});
 root.addEventListener('click',c=>{
  const li=c.target.closest('ul.check>li');if(li&&c.clientX<li.getBoundingClientRect().left+24){li.toggleAttribute('data-done');note();return;}
  if(c.target.tagName==='IMG'){const r=document.createRange();r.selectNode(c.target);choose(r);pictureTools(c.target);return;}dropPicture();if(c.target.closest('a'))c.preventDefault();
 });
 // With the painter in hand the next selection takes the format.
 const painted=()=>setTimeout(()=>{follow();if(painter&&range&&!range.collapsed){const style=painter;painter=null;run(()=>paint(style));}});
 root.addEventListener('pointerup',painted);
 frame.addEventListener('click',c=>{if(c.target===frame)into(root.lastElementChild,true);});
 const watch=()=>{
  if(!root.isConnected){if(range){document.removeEventListener('selectionchange',watch);watchSize.disconnect();}return;}const s=getSelection();if(!s.rangeCount||!root.contains(s.anchorNode)||document.activeElement!==root)return;range=s.getRangeAt(0).cloneRange();show();tableTools();
  // A finger on a corner moves the caret as well; the picture stays in use until it is let go.
  if(picked&&!frame.classList.contains('sizing')&&range.startContainer!==picked.at&&!range.intersectsNode(picked.img))dropPicture();
 };
 document.addEventListener('selectionchange',watch);
 load(doc);shot={doc:read(),at:null};const first=shot.doc;show();
 return {
  root,frame,bar,read,touched:()=>composing||!!timer||shot.doc!==first,
  // The text as it is now, with the pictures still on their way.
  finish:async()=>{await adding;if(timer)note();return read();},
  start:()=>{document.execCommand('defaultParagraphSeparator',false,'p');into(root.firstElementChild);},
  close:()=>{clearTimeout(timer);closePop();document.removeEventListener('selectionchange',watch);watchSize.disconnect();}
 };
}
