'use strict';
// Only the local parser sees the pasted prose. No clipboard reads or saved tokens.
function openShare(initial=''){
 const input=el('textarea'),code=el('input'),links=el('select'),note=el('small','spacer','提取码可自动识别，也可手动填写');
 input.rows=4;input.placeholder='粘贴夸克分享链接或整段分享文案';input.ariaLabel='分享文案';input.value=initial;
 code.type='text';code.maxLength=32;code.placeholder='提取码';code.ariaLabel='提取码';code.autocomplete='off';
 links.hidden=true;links.ariaLabel='选择分享链接';links.className='share-links';
 const row=el('div','flex share-code');row.append(code,note);
 const id=modal('分享转存',input,links,row);
 let hits=[],lastText=null,parsing,manual=false;
 function populate(){
  const hit=hits[links.selectedIndex];
  if(!manual)code.value=hit?.passcode||'';
  note.textContent=hits.length>1?'发现多个分享，请选择一个链接':hit?.passcode?'已识别提取码，可修改':'无提取码可留空';
 }
 links.onchange=()=>{manual=false;populate()};
 code.oninput=()=>{manual=true};
 async function parse(){
  const text=input.value.trim();
  if(lastText===text)return parsing;
  parsing=null;lastText=text;links.hidden=true;links.replaceChildren();hits=[];
  if(!manual)code.value='';
  $('error').textContent='';
  if(new TextEncoder().encode(text).length>16384)throw Error('分享文案过长，请只粘贴链接和提取码');
  parsing=call('share.parse',{text}).then(({items})=>{
   if(id!==modalId||lastText!==text)return;
   hits=items;
   for(const h of hits)links.add(new Option(h.url,h.pwdId));
   links.hidden=hits.length<2;populate();
  });
  return parsing;
 }
 input.oninput=()=>{manual=false;parse().catch(fail)};
 const go=actions('查看分享',async()=>{
  input.readOnly=code.readOnly=links.disabled=true;
  try{
   await parse();
   const hit=hits[links.selectedIndex];
   if(!hit)throw Error('未找到夸克分享链接，请粘贴 pan.quark.cn/s/ 开头的链接');
   const auth=await call('share.token',{pwdId:hit.pwdId,passcode:code.value.trim()});
   if(id!==modalId)return;
   const data=await call('share.detail',{pwdId:hit.pwdId,stoken:auth.stoken,pdirFid:'0',page:1,size:100,_expectedSessionGeneration:auth.generation});
   if(id===modalId)previewShare(auth,data,()=>openShare(input.value));
  }catch(e){
   if(['SHARE_NEED_PASSCODE','SHARE_BAD_PASSCODE'].includes(e.code))code.focus();
   throw e;
  }finally{input.readOnly=code.readOnly=links.disabled=false}
 });
 code.onkeydown=e=>{if(e.key==='Enter'&&!e.isComposing)go.click()};
 input.onkeydown=e=>{if(e.key==='Enter'&&e.ctrlKey&&!e.isComposing)go.click()};
 input.focus();if(initial)input.oninput();
}
function previewShare(auth,first,back){
 const {pwdId,stoken,generation}=auth;
 const session={pwdId,stoken,_expectedSessionGeneration:generation},selected=new Map();
 const title=first.share?.title||auth.title||'分享文件';
 const root={fid:'0',name:'分享根目录',page:1};
 let path=[root],dest=[...trail],data=first,quick=false,offset=0;
 const owner=auth.isOwner||first.isOwner||first.share?.isOwner;
 function draw(){
  const current=path.at(-1),items=data.items;
  const heading=el('b','cut spacer',title);heading.title=title;
  const header=el('div','flex');header.append(heading,btn('更换链接',back,'text'));
  const nav=el('div','flex share-nav'),list=el('div','share-list'),options=el('div','flex share-opts');
  const place=el('div','flex destination'),label=el('label','flex sub'),summary=el('b','text spacer');
  const id=modal('分享转存',header,nav,options,list,place,label);
  async function browse(next){
   if(locked)return;
   const entry=next.at(-1);
   list.inert=nav.inert=options.inert=place.inert=true;go.disabled=true;$('error').textContent='';
   try{
    const page=await call('share.detail',{...session,pdirFid:entry.fid,page:entry.page,size:100});
    if(id===modalId){path=next;data=page;offset=0;draw()}
   }catch(e){if(id===modalId){update();throw e}}
   finally{list.inert=nav.inert=options.inert=place.inert=false}
  }
  if(path.length>1){
   nav.append(btn('',()=>browse(path.slice(0,-1)),'','back','上一级'));
   if(path.length>2)nav.append(btn('根目录',()=>browse([root]),'text'));
  }
  const caption=el('span','cut spacer',path.map(d=>d.name).join(' / '));caption.title=caption.textContent;nav.append(caption);
  const jump=n=>browse([...path.slice(0,-1),{...current,page:n}]);
  if(current.page>1)nav.append(btn('上一页',()=>jump(current.page-1)));
  if(current.page>1||data.hasMore)nav.append(el('small','','第 '+current.page+' 页'));
  if(data.hasMore)nav.append(btn('下一页',()=>jump(current.page+1)));
  const nested=path.some(d=>selected.has(d.fid));
  const allowed=f=>!!(f.fid&&f.shareFidToken)&&!owner&&!nested;
  function toggle(f,yes){
   if(!allowed(f))return;
   if(yes){
    if(f.dir)for(const [key,v] of selected)if(v.parents.includes(f.fid))selected.delete(key);
    selected.set(f.fid,{...f,parents:path.map(d=>d.fid)});
   }else selected.delete(f.fid);
  }
  const all=checkbox('全选本页',yes=>{for(const f of items)toggle(f,yes);update()});
  const top=el('label','flex');top.append(all,'全选本页');
  options.append(top,btn('反选',()=>{for(const f of items)toggle(f,!selected.has(f.fid));update()},'text'),summary,
   btn('清空',()=>{selected.clear();offset=list.scrollTop;draw()},'text'));
  const checks=items.map(f=>{
   const check=checkbox(f.name,yes=>{toggle(f,yes);update()});check.disabled=!allowed(f);
   const row=el('div','flex share-file');
   const name=btn('',()=>f.dir?browse([...path,{fid:f.fid,name:f.name,page:1}]):check.click(),'spacer','',f.name);
   name.append(fileIcon(f),el('span','cut',f.name));if(f.dir)name.append(el('small','','›'));
   row.append(check,name,el('small','',!f.shareFidToken?'不可转存':f.dir?'文件夹':bytes(f.sizeKnown===false?null:f.size)));
   list.append(row);return check;
  });
  if(!items.length)list.append(el('p','','这个目录暂时没有文件'));
  const destinationName=el('span','cut spacer',dest.map(f=>f.name).join(' / '));destinationName.title=destinationName.textContent;
  place.append(fileIcon(home),'保存到',destinationName,btn('更改',()=>{
   offset=list.scrollTop;destination([],false,{path:dest,back:draw,choose:next=>{dest=next;draw()}});
  },'soft'));
  const direct=checkbox('转存后下载到电脑',yes=>{quick=yes});direct.checked=quick;
  const local=el('span','cut spacer',prefs.downloadDir);local.title=prefs.downloadDir;
  label.append(direct,'转存后下载到电脑',local);
  const go=actions('确认转存',async()=>{
   if(!selected.size||owner)throw Error('请勾选要转存的文件或文件夹');
   const picks=Array.from(selected.values());
   $('body').inert=true;
   try{await saveShare(session,picks,dest,quick,go)}finally{$('body').inert=false}
  });
  const hint=el('small','spacer');$('buttons').prepend(hint);
  function update(){
   const available=items.filter(allowed),n=available.filter(f=>selected.has(f.fid)).length;
   all.disabled=!available.length;all.checked=nested||!!n&&n===available.length;all.indeterminate=!nested&&n>0&&n<available.length;
   checks.forEach((c,i)=>{c.checked=nested||selected.has(items[i].fid)});
   const picks=Array.from(selected.values());
   const known=picks.every(f=>!f.dir&&f.sizeKnown!==false);
   summary.textContent='已选 '+picks.length+' 项'+(known&&picks.length?' · '+bytes(picks.reduce((n,f)=>n+f.size,0)):'');
   hint.textContent=owner?'这是你自己的分享':nested?'已勾选上级文件夹，包含本页全部内容':picks.some(f=>f.parents.at(-1)!==current.fid)?'含其他目录的选择，将一并转存到目标目录':'';
   go.disabled=owner||!picks.length;
  }
  update();list.scrollTop=offset;
 }
 draw();
}

// A server-issued destination fid wins. If absent, require a complete before/after
// directory diff with exactly one unambiguous match for every selected item.
async function readDestination(fid,generation){
 const list=[];
 for(let page=1;page<=5;page++){
  const data=await call('fs.list',{pdirFid:fid,page,size:100,sort:'updated_at:desc',_expectedSessionGeneration:generation});
  list.push(...data.list);
  if(!data.hasMore)return {list,complete:(data.total==null||data.total<0||data.total===list.length)&&new Set(list.map(f=>f.fid)).size===list.length};
 }
 return {list,complete:false};
}
function resolveSaved(picks,ids,before,after){
 const old=new Set(before.list.map(f=>f.fid));
 const fresh=after.list.filter(f=>f.fid&&!old.has(f.fid));
 if(ids.length){
  if(ids.length!==picks.length||new Set(ids).size!==ids.length)return null;
  const saved=ids.map(id=>fresh.find(f=>f.fid===id));
  if(saved.some(f=>!f)||saved.filter(f=>f.dir).length!==picks.filter(f=>f.dir).length)return null;
  return saved;
 }
 if(!before.complete||!after.complete||fresh.length!==picks.length)return null;
 const result=[];
 for(const f of picks){
  const matches=fresh.filter(v=>v.name===f.name&&v.dir===f.dir&&(v.dir||(v.sizeKnown!==false&&f.sizeKnown!==false&&v.size===f.size)));
  if(matches.length!==1||result.includes(matches[0]))return null;
  result.push(matches[0]);
 }
 return result;
}
async function saveShare(session,picks,dest,quick,go){
 const id=loginId,toPdirFid=dest.at(-1).fid,generation=session._expectedSessionGeneration;
 const groups=new Map(),ids=[];
 for(const f of picks){
  const parent=f.parents.at(-1);
  if(!groups.has(parent))groups.set(parent,[]);
  groups.get(parent).push(f);
 }
 function report(title,msg){
  modal(title,el('p','',msg));
  $('buttons').append(btn('关闭',closeBox),btn('查看目标目录',()=>{closeBox();folder(dest)},'primary'));
 }
 const before=quick?await readDestination(toPdirFid,generation):null;
 let count=0;
 try{
  for(const [pdirFid,files] of groups){
   if(id!==loginId)return;
   go.textContent='正在转存…';
   const res=await call('share.save',{...session,pdirFid,toPdirFid,confirm:true,fidList:files.map(f=>f.fid),fidTokenList:files.map(f=>f.shareFidToken)});
   if(!res.done)throw Error('转存任务仍在处理中');
   if(Array.isArray(res.savedFids))ids.push(...res.savedFids);
   count+=files.length;
  }
 }catch(e){
  if(id!==loginId)return;
  if(!count&&['SHARE_STOKEN_EXPIRED','SHARE_FORBIDDEN','NEED_LOGIN','QUOTA_EXCEEDED','NO_SPACE','SHARE_EXPIRED','FORBIDDEN','SHARE_INVALID','INVALID_ARG'].includes(e.code))throw e;
  capacity();
  report('转存结果待确认',(count?'已有 '+count+' 项完成转存。':'')+e.message+'。请检查目标目录，避免重复转存。');return;
 }
 if(id!==loginId)return;
 capacity();
 if(!quick){
  folder(dest);toast('已转存 '+count+' 项');
  const version=request;await wait(850);
  if(id===loginId&&version===request&&!chosen.size)refresh();
  return;
 }
 go.textContent='正在核对文件…';
 try{
  let files;
  for(const delay of [0,650,1300,2400]){
   if(delay)await wait(delay);
   if(id!==loginId)return;
   files=resolveSaved(picks,ids,before,await readDestination(toPdirFid,generation));
   if(files)break;
  }
  if(!files)throw Error('暂时无法唯一确认新文件，请在目标目录核对后下载。');
  const queued=await call('download',{items:files,_expectedSessionGeneration:generation});
  if(id!==loginId)return;
  if(!queued?.length)throw Error('没有新增下载任务，请检查传输记录。');
  filter='download';navigate('transfers');toast('转存完成，已加入下载队列');
 }catch(e){if(id===loginId)report('已转存，未能确认下载',e.message||'请在目标目录检查文件。')}
}

