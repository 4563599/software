const encode = new TextEncoder();
const decode = new TextDecoder();
export const b64 = bytes => btoa(Array.from(new Uint8Array(bytes),b=>String.fromCharCode(b)).join(''));
export const unb64 = text => Uint8Array.from(atob(text),c=>c.charCodeAt(0));
const hex = bytes => Array.from(new Uint8Array(bytes),b=>b.toString(16).padStart(2,'0')).join('');
export const randomSalt = () => b64(crypto.getRandomValues(new Uint8Array(16)));
export async function derive(master,salt,remember=false) {
  const password=await crypto.subtle.importKey('raw',encode.encode(master),'PBKDF2',false,['deriveBits']);
  const bits=await crypto.subtle.deriveBits({name:'PBKDF2',hash:'SHA-256',salt:unb64(salt),iterations:600000},password,256);
  const root=await crypto.subtle.importKey('raw',bits,'HKDF',false,['deriveKey','deriveBits']);
  new Uint8Array(bits).fill(0);
  const params=label=>({name:'HKDF',hash:'SHA-256',salt:unb64(salt),info:encode.encode('tnotes-v1:'+label)});
  const keyBytes=await crypto.subtle.deriveBits(params('encryption'),root,256);
  const key=await crypto.subtle.importKey('raw',keyBytes,{name:'AES-GCM'},false,['encrypt','decrypt']);
  const material=remember?b64(keyBytes):null;
  new Uint8Array(keyBytes).fill(0);
  const authBytes=await crypto.subtle.deriveBits(params('authentication'),root,256);
  const auth=hex(authBytes);
  new Uint8Array(authBytes).fill(0);
  return {key,auth,material};
}
export async function restore(session) {
  const bytes=unb64(session.encryptionKey);
  try {
    if(bytes.length!==32||!/^[a-f0-9]{64}$/.test(session.auth))throw Error('Invalid remembered login');
    const key=await crypto.subtle.importKey('raw',bytes,{name:'AES-GCM'},false,['encrypt','decrypt']);
    return {key,auth:session.auth};
  } finally {bytes.fill(0);}
}
export async function encrypt(key,vault,id,value) {
  const iv=crypto.getRandomValues(new Uint8Array(12));
  const data=await crypto.subtle.encrypt({name:'AES-GCM',iv,additionalData:encode.encode('tnotes-v1:'+vault+':'+id)},key,encode.encode(JSON.stringify(value)));
  return {iv:b64(iv),data:b64(data)};
}
export async function decrypt(key,vault,id,envelope) {
  const data=await crypto.subtle.decrypt({name:'AES-GCM',iv:unb64(envelope.iv),additionalData:encode.encode('tnotes-v1:'+vault+':'+id)},key,unb64(envelope.data));
  return JSON.parse(decode.decode(data));
}
// All records of the server as {id,rev,envelope}, of which only those not here yet travel. Most checks end with one
// line: a digest stands for the records here, and the server has the same. Otherwise it lists its records by revision and
// nonce (iv), which tells versions apart, as each is encrypted with a nonce of its own. A record that is waiting here with
// a change made to the server's version comes without an envelope: that version is of no use any more.
export async function serverRecords(api,items) {
  const here=items.filter(x=>x.rev&&!x.pending).map(({id,rev,envelope})=>({id,rev,envelope}));
  const known=here.map(x=>x.id+' '+x.rev+' '+x.envelope.iv).sort().join('\n');
  const answer=await api('/v1/records?known='+hex(await crypto.subtle.digest('SHA-256',encode.encode(known))));
  if(answer.same)return here;
  // A server from before this question sends everything.
  if(answer.items)return answer.items;
  const local=new Map(items.map(x=>[x.id,x])),records=[],wanted=new Set();
  for(const [id,rev,iv] of answer.list){
    const item=local.get(id);
    if(item?.envelope.iv===iv)records.push({id,rev,envelope:item.envelope});
    else if(item?.pending&&item.rev===rev)records.push({id,rev});
    else wanted.add(id);
  }
  // The server sends as many as it finds reasonable for one answer.
  while(wanted.size){
    const left=wanted.size;
    for(const item of (await api('/v1/records?'+[...wanted].slice(0,60).map(id=>'id='+id).join('&'))).items)if(wanted.delete(item.id))records.push(item);
    if(wanted.size===left)throw Error('服务器没有返回有变化的记录');
  }
  return records;
}
