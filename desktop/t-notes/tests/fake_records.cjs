// What server.py answers to GET /v1/records, for the tests that stand in for it: how the records there differ from those
// the page has (known), the ones asked for (id), or, for an older page, all of them.
const crypto=require('node:crypto');
module.exports=(search,rows)=>{
 const known=search.get('known'),ids=search.getAll('id');
 if(known){
  const list=[...rows].sort((a,b)=>a.id<b.id?-1:1).map(row=>[row.id,row.rev,row.envelope.iv]);
  return crypto.createHash('sha256').update(list.map(row=>row.join(' ')).join('\n')).digest('hex')===known?{same:true}:{list};
 }
 if(!ids.length)return {items:[...rows]};
 const byId=new Map([...rows].map(row=>[row.id,row])),items=[];let room=400000;
 for(const row of ids.slice(0,100).map(id=>byId.get(id)).filter(Boolean)){
  room-=JSON.stringify(row.envelope).length;if(items.length&&room<0)break;
  items.push(row);
 }
 return {items};
};
