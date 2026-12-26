'use strict';
const $=id=>document.getElementById(id);
const call=(method,params={})=>window.__TAURI__.core.invoke('drive',{method,params});
const paths={
 globe:'M21 12a9 9 0 1 1-18 0 9 9 0 0 1 18 0M3 12h18M12 3c5 5 5 13 0 18-5-5-5-13 0-18Z',
 direct:'M5 8h14l-4-4M19 16H5l4 4',
 smart:'M12 3l2.4 6.6L21 12l-6.6 2.4L12 21l-2.4-6.6L3 12l6.6-2.4Z',
 system:'M3 4h18v13H3zM8 21h8m-4-4v4',
 light:'M16 12a4 4 0 1 1-8 0 4 4 0 0 1 8 0M12 2v2m0 16v2M2 12h2m16 0h2M5 5l1.5 1.5m11 11L19 19M5 19l1.5-1.5m11-11L19 5',
 dark:'M20.8 14.1A9 9 0 0 1 9.9 3.2 9 9 0 1 0 20.8 14.1Z',
 share:'M12 3v11m-4-4 4 4 4-4M4 9H3v11h18V9h-1M3 15h5l2 2h4l2-2h5',
 files:'M3 6a2 2 0 0 1 2-2h5l2 3h7a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2zM3 10h18',
 transfers:'M7 3v17m-4-4 4 4 4-4M17 21V4m-4 4 4-4 4 4',
 trash:'M3 6h18M9 6V3h6v3M5 6l1 15h12l1-15M10 10v7m4-7v7',
 search:'M18 10a7.5 7.5 0 1 1-15 0 7.5 7.5 0 1 1 15 0M16 16l5 5',
 refresh:'M20 9a8 8 0 1 0-.6 8M20 3v6h-6',
 settings:'M10 3l-1 2-2 1-2-.3-2 3.5L4.5 11v2L3 15l2 3.5 2-.5 2 1 1 2h4l1-2 2-1 2 .5 2-3.5-1.5-2v-2L21 9l-2-3.5-2 .5-2-1-1-2zM15 12a3 3 0 1 1-6 0 3 3 0 0 1 6 0',
 down:'M12 3v12m-5-5 5 5 5-5M4 16v4h16v-4', up:'M12 16V4M7 9l5-5 5 5M4 16v4h16v-4',
 new:'M3 6a2 2 0 0 1 2-2h5l2 3h9v13H3zM12 10v7m-3.5-3.5h7',
 link:'M9 15l6-6M8 10l-3 3a4.25 4.25 0 0 0 6 6l3-3M16 14l3-3a4.25 4.25 0 0 0-6-6l-3 3',
 close:'M6 6l12 12M6 18L18 6', back:'M20 12H4m6-6-6 6 6 6',
 pause:'M8 5v14m8-14v14', play:'M6 4v16l13-8z', route:'M4 18l5-6 4 3 7-10M13 5h7v7'
};
function el(tag,cls='',text=''){
 const n=document.createElement(tag);n.className=cls;n.textContent=text;return n;
}
function icon(k){
 const s=document.createElementNS('http://www.w3.org/2000/svg','svg');
 s.setAttribute('viewBox','0 0 24 24');s.setAttribute('width',18);s.setAttribute('height',18);
 s.innerHTML='<path d="'+paths[k]+'" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"/>';
 s.setAttribute('aria-hidden','true');return s;
}
function fileIcon(f){
 if(f.dir){
  const s=icon('files');s.setAttribute('width',28);s.setAttribute('height',28);
  s.innerHTML='<path fill="#efab35" d="M1 5q0-2 2-2h7l3 3h8q2 0 2 2v10q0 2-2 2H3q-2 0-2-2Z"/><path fill="#ffc857" d="M1 9h22v10q0 2-2 2H3q-2 0-2-2Z"/>';return s;
 }
 const ext=f.name.includes('.')?f.name.split('.').pop().toUpperCase():'';
 const n=el('span','file',ext.slice(0,3)||'···');
 n.style.background=({PDF:'#ee6461',ZIP:'#dd9440',RAR:'#dd9440','7Z':'#dd9440',MP4:'#8d75e4',MKV:'#8d75e4',MP3:'#e87e99',JPG:'#1cad9c',PNG:'#1cad9c',XLSX:'#38ad83',DOCX:'#367ee4'})[ext]||'#7a9bcd';
 return n;
}
function btn(label,fn,cls='',glyph,title=label){
 const b=el('button',cls,label);b.title=title;
 if(glyph)b.prepend(icon(glyph));
 b.onclick=async e=>{e.stopPropagation();b.disabled=true;try{await fn(e)}catch(err){fail(err)}finally{b.disabled=false}};return b;
}
function bytes(n){
 if(n==null||n<0)return '—';
 let i=0;while(n>=1024&&i<5){n/=1024;i++}
 return Number(n.toFixed(i?2:0))+' '+['B','KB','MB','GB','TB','PB'][i];
}
function date(t){
 if(!t)return '—';
 const d=new Date(t<1e11?t*1000:t), pad=n=>String(n).padStart(2,'0');
 return d.getFullYear()+'-'+pad(d.getMonth()+1)+'-'+pad(d.getDate())+' '+pad(d.getHours())+':'+pad(d.getMinutes());
}
function bar(done,total){const p=el('progress');p.max=total||1;p.value=done||0;return p}
const wait=ms=>new Promise(r=>setTimeout(r,ms));
let notice,modalId=0,locked=false,backToPreview=null;
function toast(msg){clearTimeout(notice);$('toast').textContent=msg;$('toast').hidden=false;notice=setTimeout(()=>$('toast').hidden=true,3500)}
function fail(e){
 if(e.code==='NEED_LOGIN'&&account){signIn('登录已过期，请重新扫码');return}
 const msg=e.message||'操作失败，请重试';
 if($('box').open)$('error').textContent=msg;else toast(msg);
}
function closeBox(){
 if(locked)return;
 if($('body').querySelector('.themes'))applyTheme(prefs.theme);
 modalId++;backToPreview=null;$('box').close();$('body').replaceChildren();$('buttons').replaceChildren();
}
function modal(title,...nodes){
 backToPreview=null;
 $('box').querySelector('h3').textContent=title;$('body').replaceChildren(...nodes);
 $('buttons').replaceChildren();$('error').textContent='';
 if(!$('box').open)$('box').showModal();return ++modalId;
}
function actions(label,fn,cancel='取消',cls='primary'){
 const go=btn(label,async()=>{
  locked=true;$('close').disabled=true;$('error').textContent='';go.textContent='处理中…';
  for(const b of $('buttons').children)b.disabled=true;
  let ok=false;
  try{await fn();ok=true}finally{
   locked=false;$('close').disabled=false;go.textContent=label;
   if(go.isConnected)for(const b of $('buttons').children)b.disabled=false;
   if(ok&&go.isConnected)closeBox();
  }
 },cls);
 $('buttons').replaceChildren(btn(cancel,closeBox),go);return go;
}
function confirmOp(title,body,label,fn,danger=false){
 modal(title,el('p','',body));actions(label,fn,'取消',danger?'danger soft':'primary');
}
function line(a,b){
 if(b instanceof HTMLSelectElement&&typeof a==='string')b.setAttribute('aria-label',a);
 const n=el('div','pair');n.append(typeof a==='string'?el('span','',a):a,typeof b==='string'?el('span','sub',b):b);return n}
function select(options,value,glyphs){
 const s=el('select','pref-select');
 const rich=glyphs&&'HTMLSelectedContentElement' in window&&CSS.supports('appearance','base-select');
 if(rich){
  const face=el('button');face.type='button';
  face.append(el('selectedcontent'));s.append(face);
 }
 options.forEach((text,i)=>{
  const opt=new Option(text,i);
  if(rich)opt.prepend(icon(glyphs[i]));
  s.add(opt);
 });
 s.value=value;
 return s;
}
const home={fid:'0',name:'全部文件',dir:true}, views={files:'我的文件',transfers:'传输记录',trash:'回收站'};
let account=null,prefs={},view='files',trail=[home],rows=[],chosen=new Set(),page=1,keyword='',sort='updated_at:desc',request=0,loginId=0;
let jobs=[],cloud=[],syncing=false,filter='all';
const here=()=>trail.at(-1);
function identity(a){
 account=a;const name=a.nickname||'夸克用户';
 $('nickname').textContent=name;$('avatar').textContent=Array.from(name)[0];$('tier').textContent=a.memberLabel||'已登录';
}
async function capacity(){
 const id=loginId;
 try{
  const q=await call('auth.quota'),a=await call('auth.status');
  if(id!==loginId||!a.loggedIn)return;
  identity(a);
  if(q.total>0&&q.used>=0)$('quota').replaceChildren(el('span','','网盘空间'),bar(q.used,q.total),bytes(q.used)+' / '+bytes(q.total));
 }catch{}
}
async function enter(a){
 loginId++;$('code').replaceChildren();identity(a);
 $('login').hidden=true;$('shell').hidden=false;
 capacity();navigate('files');restoreCloud();sync();
}
async function signIn(reason=''){
 DrivePreview.close();
 const id=++loginId;request++;account=null;locked=false;closeBox();
 cloud=[];jobs=[];samples.clear();rows=[];chosen.clear();trail=[home];keyword='';filter='all';$('query').value='';
 $('list').replaceChildren();$('quota').replaceChildren();$('shell').hidden=true;$('login').hidden=false;
 $('code').textContent='正在获取二维码…';$('hint').textContent=reason;$('refreshQR').hidden=true;
 try{
  const {token,flowId,requestId,qrSvg,expiresInSec}=await call('auth.qrStart');
  if(id!==loginId)return;
  const img=el('img');img.src='data:image/svg+xml;charset=utf-8,'+encodeURIComponent(qrSvg);img.alt='请用夸克扫码';
  $('code').replaceChildren(img);$('hint').textContent=reason||'打开手机夸克，扫码后确认登录';
  $('refreshQR').hidden=false;
  const until=Date.now()+expiresInSec*1000;
  while(Date.now()<until){
   await wait(1550);if(id!==loginId)return;
   const result=await call('auth.qrPoll',{token,flowId,requestId});if(id!==loginId)return;
   if(result.state==='ok')return enter(await call('auth.status'));
   if(result.state!=='waiting')break;
  }
  $('code').textContent='二维码已过期';$('hint').textContent='请刷新二维码';
 }catch(e){if(id===loginId){$('code').textContent='暂时无法登录';$('hint').textContent=e.message;$('refreshQR').hidden=false}}
}
async function boot(){
 $('refreshQR').hidden=true;
 try{
  prefs=await call('prefs');applyTheme(prefs.theme);
  const a=await call('auth.verify',{force:true});
  $('refreshQR').onclick=()=>signIn();
  if(a.loggedIn)await enter(a);else await signIn();
 }catch(e){
  $('code').textContent='连接失败';$('hint').textContent=e.message||'无法连接网盘';
  $('refreshQR').hidden=false;$('refreshQR').textContent='重新连接';$('refreshQR').onclick=()=>{$('refreshQR').textContent='刷新二维码';boot()};
 }
}
function applyTheme(mode){
 document.documentElement.dataset.theme=['light','dark'].includes(mode)?mode:'system';
}
function themePicker(){
 const modes=el('div','themes');
 modes.setAttribute('role','radiogroup');modes.ariaLabel='外观';
 for(const [mode,text] of Object.entries({system:'跟随系统',light:'浅色',dark:'深色'})){
  const radio=el('input'),label=el('label');
  radio.type='radio';radio.name='theme';radio.value=mode;
  radio.checked=mode===document.documentElement.dataset.theme;
  radio.onchange=()=>applyTheme(mode);
  label.append(radio,icon(mode),text);modes.append(label);
 }
 return modes;
}
function preferences(){
 const themes=themePicker();
 const route=select(['智能选路','跟随系统代理'],prefs.smartDirect===false?1:0,['smart','system']);
 const routeTip=el('p','');
 route.onchange=()=>{routeTip.textContent=route.value==='0'?'分片下载比较网卡 IPv6、IPv4、系统解析和系统代理。可绕过 TUN，也可能消耗代理流量。必要时向阿里 DNS 查询下载域名，夸克可见出口 IP。':'网盘请求遵循系统代理和例外规则，下载可能消耗代理流量。'};
 route.onchange();
 const seg=select(['自动','1 片','2 片','3 片','4 片'],prefs.downloadSegments);
 const count=select(['1 个','2 个','3 个','4 个','5 个'],prefs.downloadConcurrency-1);
 const path=el('p','',prefs.downloadDir);
 let downloadDir;
 const id=modal('设置',line('外观',themes),line('下载位置',btn('更改',async()=>{
  if(locked)return;
  save.disabled=true;
  try{
   const picked=await call('pickDir');
   if(id===modalId&&picked?.downloadDir){downloadDir=picked.downloadDir;path.textContent=downloadDir}
  }catch(err){if(id===modalId)throw err}
  finally{if(id===modalId)save.disabled=false}
 },'text')),path,
  line('网络模式',route),routeTip,
  line('单文件分片',seg),line('同时下载的文件数',count),
  el('p','','下载设置对新任务生效。关闭窗口会暂停传输，下次打开可在传输记录中继续。'));
 const save=actions('保存',async()=>{
  prefs=await call('settings',{downloadDir,theme:themes.querySelector(':checked').value,smartDirect:route.value==='0',downloadConcurrency:+count.value+1,downloadSegments:+seg.value});
  if(view==='transfers')transferBar();toast('设置已保存');
 });
}
function userPanel(){
 modal('我的账号',line(account.nickname||'夸克用户',account.memberLabel||'已登录'),el('p','','此电脑会记住登录状态。退出登录会暂停传输并清除本地登录凭据。'));
 $('buttons').append(btn('退出登录',()=>confirmOp('退出登录','再次使用时需要重新扫码。','退出登录',async()=>{await call('auth.logout');signIn()},true),'danger'),btn('完成',closeBox,'primary'));
}
function navigate(v){
 view=v;keyword='';$('query').value='';page=1;
 $('heading').textContent=views[v];$('search').hidden=v!=='files';
 for(const b of $('nav').children)b.classList.toggle('active',b.dataset.view===v);
 refresh();
}
function empty(msg,k='files',retry){
 const div=el('div','empty');div.append(icon(k),msg);if(retry)div.append(btn('重新加载',retry,'text'));$('list').replaceChildren(div);
}
function folder(path){trail=path;navigate('files')}
function crumbs(){
 const c=$('crumbs');c.replaceChildren();
 if(view==='trash'){c.textContent='选中文件可还原到原位置';return}
 if(keyword){c.append(btn('返回',()=>folder(trail),'','back'),el('span','cut','搜索结果  /  '+keyword));return}
 if(trail.length>1)c.append(btn('',()=>folder(trail.slice(0,-1)),'','back','上一级'));
 trail.forEach((f,i)=>{
  if(i&&i<trail.length-3){if(i===1)c.append('…');return}
  if(i)c.append(' / ');
  const b=btn('',()=>folder(trail.slice(0,i+1)),'','',f.name);b.append(el('span','cut',f.name));c.append(b);
 });
}
function checkbox(label,fn){
 const c=el('input');c.type='checkbox';c.title=label;c.ariaLabel=label;c.onclick=e=>{e.stopPropagation();fn(c.checked)};return c;
}
function pick(i,yes){
 if(yes)chosen.add(i);else chosen.delete(i);
 const r=$('list').children[i];r.classList.toggle('selected',yes);r.firstChild.checked=yes;
}
function all(yes){rows.forEach((_,i)=>pick(i,yes));tools()}
function tools(){
 const toolbar=$('tools'),items=[...chosen].map(i=>rows[i]),num=items.length,trash=view==='trash';
 toolbar.replaceChildren();
 const head=$('cols').firstChild;
 if(head){head.checked=num>0&&num===rows.length;head.indeterminate=num>0&&num<rows.length}
 if(!num){
  if(trash){toolbar.append(el('span','sub','回收站中的文件会按夸克的保留期限自动清理。'));return}
  if(keyword){toolbar.append(el('span','sub','选择搜索结果进行操作'));return}
  toolbar.append(btn('上传',upload,'primary','up'),btn('新建文件夹',()=>naming(),'soft','new'),btn('磁链离线',magnet,'soft','link'),btn('分享转存',()=>openShare(),'soft','share'));return;
 }
 toolbar.append(btn('已选 '+num,()=>all(false),'','close','取消选择'));
 if(trash){toolbar.append(btn('还原',()=>confirmOp('还原文件','将选中的 '+num+' 项还原到原位置？','还原',()=>mutate('recycle.recover',{recordIds:items.map(x=>x.recordId)})),'primary'));return}
 if(num===1&&!items[0].dir)toolbar.append(btn('预览',()=>DrivePreview.open(items[0],rows),'soft'));
 toolbar.append(btn('下载',()=>download(items),'primary','down'),btn('移动',()=>destination(items,false)),btn('复制',()=>destination(items,true)));
 if(num===1)toolbar.append(btn('重命名',()=>naming(items[0])));
 toolbar.append(btn('删除',()=>confirmOp('移到回收站',num===1?'确定将「'+items[0].name+'」移到回收站？':'确定将选中的 '+num+' 项移到回收站？','移到回收站',()=>mutate('fs.remove',{fids:items.map(x=>x.fid)}),true),'danger','trash'));
}
function fileRows(data){
 rows=data.list||[];const trash=view==='trash';
 const cols=$('cols');cols.replaceChildren(checkbox('选择当前页',all));
 for(const [key,label] of [['file_name','文件名'],['size','大小'],['updated_at',trash?'删除时间':'修改时间']]){
  const active=sort.startsWith(key+':'),desc=sort.endsWith('desc');
  cols.append(trash||keyword?el('span','',label):btn(label+(active?(desc?' ↓':' ↑'):''),()=>{sort=key+':'+(active&&desc?'asc':'desc');page=1;refresh()}));
 }
 $('list').replaceChildren();
 rows.forEach((f,i)=>{
  const r=el('div','row');
  const toggle=()=>{pick(i,!chosen.has(i));tools()};
  const check=checkbox(f.name,toggle);
  r.onclick=toggle;
  const open=()=>trash?toggle():f.dir?folder(keyword?[home,f]:[...trail,f]):DrivePreview.open(f,rows);
  const name=btn('',open,'name','',f.dir||trash?f.name:'预览 · '+f.name);
  name.append(fileIcon(f),el('span','cut',f.name));
  r.append(check,name,el('span','sub',f.dir?'—':bytes(f.size)),el('span','sub',date(trash?f.deletedAt:f.updatedAt)));
  if(!trash)r.append(btn('',()=>download([f]),'quick','down','下载到 '+prefs.downloadDir));
  $('list').append(r);
 });
 if(!rows.length)empty(trash?'回收站为空':keyword?'没有匹配的文件':'文件夹为空',trash?'trash':'files');
 tools();
 const foot=$('foot');foot.replaceChildren(data.total>=0?'共 '+data.total+' 项':'本页 '+rows.length+' 项',el('span','spacer'));
 if(page>1)foot.append(btn('上一页',()=>{page--;refresh()}));
 if(data.hasMore||page>1)foot.append('第 '+page+' 页');
 if(data.hasMore)foot.append(btn('下一页',()=>{page++;refresh()}));
}
async function refresh(){
 const id=++request;chosen.clear();rows=[];
 for(const key of ['cols','tools','foot','crumbs','list'])$(key).replaceChildren();
 $('cols').hidden=view==='transfers';$('list').scrollTop=0;
 if(view==='transfers'){transferBar();renderJobs();return sync()}
 crumbs();empty('正在读取…');
 const method=view==='trash'?'recycle.list':keyword?'fs.search':'fs.list';
 try{
  const data=await call(method,{pdirFid:here().fid,keyword,page,size:100,sort:keyword?undefined:'file_type:asc,'+sort});
  if(id===request)fileRows(data);
 }catch(e){if(id===request){empty(e.message,'refresh',refresh);if(e.code==='NEED_LOGIN')fail(e)}}
}
async function mutate(method,p){
 const t=await call(method,p);
 if(t?.taskId&&!t.done){
  try{await call('fs.waitTask',{taskIds:[t.taskId],timeout:12000,interval:550})}
  catch(e){toast(e.message);refresh();return}
 }
 toast('操作完成');capacity();
 const version=request+1;
 await refresh();
 // The directory index sometimes lags a successful write.
 const stale=()=>method==='fs.mkdir'? !rows.some(r=>r.dir&&r.name===p.name)
  :method==='fs.rename'? rows.some(r=>r.fid===p.fid&&r.name!==p.name)
  :method==='recycle.recover'? rows.some(r=>p.recordIds.includes(r.recordId))
  :['fs.remove','fs.move'].includes(method)&&rows.some(r=>p.fids.includes(r.fid));
 const retry=async()=>{
  let expected=version;
  for(const delay of [850,1800]){
   if(!stale())break;
   await wait(delay);
   if(request!==expected||chosen.size||$('box').open||$('list').scrollTop)break;
   expected++;
   await refresh();
  }
 };
 retry().catch(fail);
}
function naming(f){
 const field=el('input');field.type='text';field.maxLength=255;field.value=f?.name||'';field.placeholder='输入名称';
 modal(f?'重命名':'新建文件夹',field);
 const go=actions(f?'保存':'创建',async()=>{
  const name=field.value.trim();if(!name||/[\\/]/.test(name))throw Error('请输入有效名称');
  await mutate(f?'fs.rename':'fs.mkdir',{name,fid:f?.fid,pdirFid:here().fid});
 });
 field.onkeydown=e=>{if(e.key==='Enter'&&!e.isComposing)go.click()};field.focus();field.select();
}
function destination(items,copy,picker=null){
 const inside=el('div','scroll'),where=el('div','flex');
 const id=modal(picker?'选择网盘文件夹':copy?'复制到':'移动到',where,inside);let path=[home],seq=0;
 const go=actions(picker?'保存到此目录':copy?'复制到这里':'移动到这里',()=>picker?picker.choose(path):mutate(copy?'fs.copy':'fs.move',{fids:items.map(f=>f.fid),toFid:path.at(-1).fid}));
 if(picker){
  backToPreview=picker.back;
  $('buttons').firstChild.replaceWith(btn('返回',picker.back));
  $('buttons').prepend(btn('新建文件夹',()=>createFolder(),'text','new'));
 }
 function createFolder(){
  const field=el('input');field.type='text';field.maxLength=255;field.placeholder='输入文件夹名称';
  const save=btn('创建',async()=>{
   const name=field.value.trim();
   if(!name||/[\\/]/.test(name))throw Error('请输入有效名称');
   const parent=path;
   const res=await call('fs.mkdir',{pdirFid:parent.at(-1).fid,name});
   if(id!==modalId||parent!==path)return;
   if(res.fid)await browse([...parent,{name,fid:res.fid,dir:true}]);
   else{await wait(850);if(id===modalId&&parent===path)await browse(parent)}
  },'text');
  const edit=el('div','flex');edit.append(field,save,btn('',()=>edit.remove(),'','close','取消创建'));
  $('body').querySelector('.newdir')?.remove();edit.classList.add('newdir');where.after(edit);
  field.onkeydown=e=>{if(e.key==='Enter'&&!e.isComposing)save.click()};field.focus();
 }
 async function browse(next,n=1){
  const key=++seq;go.disabled=true;inside.textContent='正在读取…';$('body').querySelector('.newdir')?.remove();$('error').textContent='';
  if(picker)$('buttons').firstChild.disabled=true;
  let data;
  try{data=await call('fs.list',{pdirFid:next.at(-1).fid,page:n,size:100})}
  catch(e){
   if(id!==modalId||seq!==key)return;
   inside.replaceChildren(btn('重试',()=>browse(next,n)),btn('返回根目录',()=>browse([home])));fail(e);return;
  }
  if(id!==modalId||seq!==key)return;
  path=next;where.replaceChildren();inside.replaceChildren();
  if(next.length>1)where.append(btn('',()=>browse(path.slice(0,-1)),'','back','上一级'));
  if(picker&&next.length>1)where.append(btn('根目录',()=>browse([home]),'text'));
  const caption=el('b','cut',path.at(-1).name);caption.title=path.map(f=>f.name).join(' / ');where.append(caption);
  for(const f of data.list.filter(f=>f.dir&&!items.some(x=>x.fid===f.fid))){
   const b=btn('',()=>browse([...path,f]));b.append(fileIcon(f),el('span','cut',f.name));inside.append(b);
  }
  if(!inside.children.length)inside.textContent='没有可选的子文件夹';
  if(n>1)inside.append(btn('上一页',()=>browse(path,n-1)));
  if(data.hasMore)inside.append(btn('下一页',()=>browse(path,n+1)));
  go.disabled=false;if(picker)$('buttons').firstChild.disabled=false;
 }
 browse(picker?.path||path).catch(e=>{if(id===modalId)fail(e)});
}
function upload(){
 modal('上传到「'+here().name+'」',el('p','','选择本地文件或整个文件夹。'));
 for(const folder of [false,true])$('buttons').append(btn(folder?'选择文件夹':'选择文件',async()=>{
  const id=loginId;const result=await call('upload',{folder,pdirFid:here().fid});
  if(result&&loginId===id){closeBox();filter='all';navigate('transfers')}
 },folder?'soft':'primary',folder?'files':'up'));
}
async function download(items){
 const id=loginId;
 const ids=await call('download',{items});
 if(id!==loginId)return;
 if(!ids?.length)throw Error('没有新任务，请检查传输记录');
 filter='all';navigate('transfers');
}
let pendingOpen=null,readingOpen=false;
async function handleOpen(){
 if(DrivePreview.active)return;
 if(!account||readingOpen||locked||$('box').open||$('shell').hidden)return;
 readingOpen=true;
 try{
  pendingOpen??=await call('nextOpen');
  if(!pendingOpen||!account||locked||$('box').open||$('shell').hidden)return;
  const item=pendingOpen;pendingOpen=null;
  if(item.error){
   modal('无法打开离线任务',el('p','',item.error));
   $('buttons').append(btn('知道了',closeBox,'primary'));return;
  }
  magnet(item);
 }catch(e){fail(e)}finally{readingOpen=false}
}
function magnet(item){
 const external=typeof item?.magnet==='string';
 const field=el('textarea');field.rows=4;field.maxLength=16384;field.placeholder='粘贴 magnet:?xt=urn:btih:…';
 const note=item?.private?'私有种子。点击解析会将种子标识发送给夸克。不会上传种子文件或 Tracker。':'解析后可勾选文件并更改保存位置，确认后才会提交。';
 modal(item?.file?'打开种子文件':'磁链离线',field,el('p','',note));
 if(external)field.value=item.magnet;
 if(item?.file)$('body').prepend(el('p','',item.file));
 const go=actions('解析磁链',async()=>{
  const link=field.value.trim();
  if(!/^magnet:\?/i.test(link))throw Error('请输入 magnet 开头的磁链');
  const info=await call('offline.inspect',{magnet:link});
  confirmOffline(info,link,item);
 });
 field.focus();field.onkeydown=e=>{if(e.key==='Enter'&&!e.shiftKey){e.preventDefault();go.click()}};
 if(external&&!item.private)go.click();
}
function confirmOffline(info,link,item){
 const files=info.files||[],title=info.title||files[0]?.name||'磁链任务';
 if(!files.length)throw Error('夸克暂未返回文件清单，请稍后再解析');
 // Go omits the zero-valued file number. A row position is not a file number.
 const ids=files.map(f=>f.index??0);
 if(!info.manifest||new Set(ids).size!==files.length||ids.some(n=>!Number.isSafeInteger(n)||n<0))throw Error('文件编号异常，请重新解析');
 const list=el('div','scroll offline-list'),all=el('input'),quick=el('input'),total=el('b','text');
 all.type=quick.type='checkbox';
 const checks=files.map(f=>{
  const check=el('input');check.type='checkbox';check.checked=true;check.onchange=update;
  const path=files.length===1&&f.path===f.name+'/'+f.name?f.name:f.path||f.name;
  const row=el('label','flex'),name=el('span','spacer',path);name.title=name.textContent;
  row.append(check,name,el('small','',bytes(f.size||0)));list.append(row);return check;
 });
 const heading=el('b','cut spacer',title);heading.title=item?.file||title;
 const header=el('div','flex');header.append(heading,el('span','sub',info.instant?'支持秒存':'需要云端下载'));
 const options=el('div','flex offline-options'),toggle=el('label','flex'),extra=el('label','flex sub');
 toggle.append(all,'全选');extra.append(quick,'秒存成功后同时下载到电脑');
 all.onchange=()=>{for(const c of checks)c.checked=all.checked;update()};
 options.append(toggle,btn('反选',()=>{for(const c of checks)c.checked=!c.checked;update()},'text'),el('span','spacer'),total);
 let dest=trail,submit;
 function update(){
  const selected=[];let size=0;
  checks.forEach((c,i)=>{if(c.checked){selected.push(ids[i]);size+=files[i].size||0}});
  all.checked=selected.length===files.length;all.indeterminate=!!selected.length&&!all.checked;
  extra.hidden=selected.length!==1||!info.instant;
  if(extra.hidden)quick.checked=false;
  total.textContent='已选 '+selected.length+' / '+files.length+' 个 · '+bytes(size);
  submit.disabled=!selected.length||selected.length>10000;
  $('error').textContent=selected.length>10000?'一次最多选择 10000 个文件':'';
  return {selected,size};
 }
 function draw(){
  const pos=list.scrollTop,place=el('div','flex destination'),path=el('span','cut spacer',dest.map(f=>f.name).join(' / '));
  path.title=path.textContent;
  place.append(fileIcon(home),'保存到',path,btn('更改',()=>destination([],false,{path:dest,choose:next=>{dest=next;draw()},back:draw}),'soft'));
  modal('确认离线下载',header,options,list,place,extra);
  submit=actions('保存到网盘',save);
  $('buttons').prepend(el('small','spacer','可能占用离线额度'));
  update();list.scrollTop=pos;
 }
 async function save(){
  const {selected,size}=update();
  if(!selected.length||selected.length>10000)throw Error('请选择要保存的文件');
  const id=loginId,accelerate=quick.checked,dirPath=dest.map(({fid,name})=>({fid,name,dir:true}));
  const name=selected.length===1?files[ids.indexOf(selected[0])].name||title:title;
  let result;
  $('body').inert=true;submit.disabled=true;
  try{
   result=await call('offline.save',{magnet:link,folder:dirPath.at(-1).fid,dirPath,title:name,selectedSize:size,selected,manifest:info.manifest,confirm:true,accelerate});
  }catch(e){
   if(id!==loginId)return;
   if(e.code==='SELECTION_CHANGED'){
    modal('请重新解析',el('p','',e.message));
    $('buttons').append(btn('取消',closeBox),btn('重新解析',()=>magnet({magnet:link,file:item?.file}),'primary'));return;
   }
   if(e.code==='NEED_LOGIN')throw e;
   modal('未确认保存结果',el('p','',e.message+'。请先检查目标文件夹，避免重复提交。'));
   $('buttons').append(btn('查看目标目录',()=>{closeBox();folder(dirPath)},'primary'));return;
  }finally{$('body').inert=false}
  if(id!==loginId)return;
  const t={task:result.task,state:result.state,percent:result.percent,root:result.root,parent:result.parent,
   name,dirPath,size,count:selected.length,kind:'cloud',createdAt:Date.now(),nextPoll:Date.now()+5000};
  if(!t.task||result.historySaved===false)t.unsaved=true;
  if(t.task)cloud=cloud.filter(x=>x.task!==t.task);
  cloud.unshift(t);capacity();filter='cloud';navigate('transfers');
  if(accelerate){
   const f=result.files?.[0];
   if(result.state==='succeeded'&&result.files?.length===1&&f?.remote_id){
    try{await download([{fid:f.remote_id,name:f.name||name,size:f.size}])}
    catch{toast('已保存，下载未启动。请从文件夹下载。')}
   }else toast('等待云端就绪后，请从文件夹下载');
  }
  if(t.unsaved)toast('已提交，但本机未能记录任务，请查看目标目录');
 }
 draw();
}
async function restoreCloud(){
 const id=loginId;
 try{
  const saved=await call('offline.history');
  if(id!==loginId)return;
  const known=new Set(cloud.map(t=>t.task));
  cloud.push(...saved.filter(t=>!known.has(t.task)).map(t=>({...t,kind:'cloud',nextPoll:0})));
  if(view==='transfers')renderJobs();
 }catch(e){if(id===loginId)toast('读取离线记录失败，'+e.message)}
}
function forgetCloud(t){
 confirmOp('移除离线记录','仅移除本机的「'+t.name+'」记录，不会取消云端任务或删除网盘文件。','移除记录',async()=>{
  if(t.task)await call('offline.forget',{task:t.task});
  cloud=cloud.filter(r=>r!==t);if(view==='transfers')renderJobs();
 });
}
const stateNames={running:'传输中',pending:'排队中',paused:'已暂停',error:'失败',done:'已完成',canceled:'已取消',succeeded:'已存入网盘',failed:'离线失败',queued:'云端排队中'};
function ended(t){return ['succeeded','failed','canceled'].includes(t.state)}
async function pollCloud(t){
 if(!t.task||t.checking||ended(t)||!cloud.includes(t))return;
 const id=loginId;t.checking=true;
 try{
  const update=await call('offline.status',{task:t.task,root:t.root,parent:t.parent||t.dirPath.at(-1).fid});
  if(id!==loginId||!cloud.includes(t))return;
  t.state=update.state;t.percent=update.percent;t.warning=update.historySaved===false?'进度未能保存':'';
  if(ended(t))capacity();
 }catch(e){t.warning='暂时无法刷新，显示上次进度'}
 finally{t.nextPoll=Date.now()+(t.warning?30000:10000);t.checking=false;if(id===loginId&&view==='transfers')renderJobs()}
}
function transferBar(){
 $('tools').replaceChildren();
 for(const [key,title] of Object.entries({all:'全部',download:'下载',upload:'上传',cloud:'磁链离线'}))
  $('tools').append(btn(title,()=>{filter=key;transferBar();renderJobs()},filter===key?'soft':''));
 $('tools').append(el('span','spacer'),btn('下载目录',()=>call('openDir'),'','files'));
 $('crumbs').replaceChildren(btn(prefs.smartDirect?'智能选路':'跟随系统代理',preferences,'text','route'),el('span','cut',prefs.downloadDir));
}
async function control(t,action){
 await call('transfer.'+action,{id:t.id});await sync();
}
// Smooth short bursts over recent progress, independently per active download.
const samples=new Map();
function duration(seconds){
 const s=Math.max(1,Math.ceil(seconds));
 if(s<60)return s+' 秒';
 if(s<3600)return Math.floor(s/60)+' 分'+(s%60?' '+s%60+' 秒':'');
 if(s<86400)return Math.floor(s/3600)+' 小时'+(Math.floor(s/60)%60?' '+Math.floor(s/60)%60+' 分':'');
 return Math.floor(s/86400)+' 天'+(Math.floor(s/3600)%24?' '+Math.floor(s/3600)%24+' 小时':'');
}
function estimateDownloads(data,now=performance.now()){
 const active=new Set();
 for(const t of data){
  if(t.kind!=='download'||t.status!=='running'||t.verifyTotal>0||!(t.size>t.transferred))continue;
  active.add(t.id);
  let history=samples.get(t.id)||[];
  const last=history.at(-1);
  if(last&&(last.bytes>t.transferred||last.attempt!==t.attempts||now-last.time>5000))history=[];
  const moved=!history.length||last.bytes!==t.transferred;
  history.push({time:now,bytes:t.transferred,attempt:t.attempts,lastMove:moved?now:last.lastMove});
  while(history[0].time<now-8000)history.shift();
  samples.set(t.id,history);
  const elapsed=now-history[0].time;
  const stalled=now-history.at(-1).lastMove>=5000;
  const rate=elapsed>=1500?(t.transferred-history[0].bytes)*1000/elapsed:t.speed;
  t.remainingLabel=stalled?'等待数据':rate>0?'预计剩余 '+duration((t.size-t.transferred)/rate):'正在估算…';
  if(stalled)t.speed=0;
 }
 for(const key of samples.keys())if(!active.has(key))samples.delete(key);
}
function jobRow(t){
 const cloudJob=t.kind==='cloud', row=el('div','task'),info=el('div','spacer'),name=el('div','cut',t.name);
 const status=cloudJob?t.state:t.status;
 name.title=t.name;info.append(name);
 const verifying=t.verifyTotal>0;
 const amount=verifying?t.verifyDone:t.transferred, total=verifying?t.verifyTotal:t.size;
 if(!['done','succeeded','canceled'].includes(status))info.append(cloudJob?bar(t.percent,100):bar(amount,total));
 const msg=cloudJob?[t.count+' 个文件',bytes(t.size),date(t.createdAt),'保存到 '+t.dirPath.map(f=>f.name).join(' / '),t.unsaved?'本机记录未保存':t.warning].filter(Boolean).join('  ·  '):
  (t.kind==='download'?'下载':'上传')+'  ·  '+(status==='done'?bytes(t.size):bytes(amount)+' / '+bytes(total))+(t.speed&&status==='running'&&!verifying?'  ·  '+bytes(t.speed)+'/s':'')+(t.remainingLabel?'  ·  '+t.remainingLabel:'');
 const detail=el('small','cut',t.error||(t.kind==='download'&&t.channel?t.channel+'  ·  ':'')+msg);detail.title=detail.textContent;if(t.error)detail.classList.add('danger');info.append(detail);
 const label=cloudJob&&!ended(t)&&t.state!=='queued'?'云端下载 '+Number((t.percent||0).toFixed(1))+'%':stateNames[status]||status;
 row.append(icon(cloudJob?'link':t.kind==='download'?'down':'up'),info,el('span','sub',verifying?'校验中':label));
 if(cloudJob){
  if(!ended(t)&&t.task)row.append(btn('',()=>pollCloud(t),'','refresh','查询进度'));
  row.append(btn('所在目录',()=>folder(t.dirPath),'text'),btn('',()=>forgetCloud(t),'','close','移除离线记录'));
 }else{
  if(['pending','running'].includes(status))row.append(btn('',()=>control(t,'pause'),'','pause','暂停'));
  if(status==='paused')row.append(btn('继续',()=>control(t,'resume'),'text','play'));
  if(status==='error')row.append(btn('重试',()=>control(t,'retry'),'text','refresh'));
  if(status==='done'&&t.kind==='download')row.append(btn('',()=>call('openDir',{id:t.id}),'','files','打开所在目录'));
  if(['done','canceled'].includes(status))row.append(btn('',()=>control(t,'clear'),'','close','移除记录'));
  else row.append(btn('',()=>confirmOp('取消传输','取消「'+t.name+'」的传输并放弃进度？','取消传输',()=>control(t,'cancel'),true),'','close','取消传输'));
 }
 return row;
}
function renderJobs(){
 const entries=[...cloud,...jobs].filter(t=>filter==='all'||filter===t.kind);
 const list=$('list'),pos=list.scrollTop;
 list.replaceChildren(...entries.map(jobRow));list.scrollTop=pos;
 if(!entries.length)empty(filter==='cloud'?'暂无离线任务':'暂无传输记录','transfers');
 $('foot').replaceChildren('共 '+entries.length+' 项',el('span','spacer'),filter==='cloud'?'关闭窗口后云端继续下载，重启后自动刷新进度':'关闭窗口将暂停本地传输');
}
async function sync(){
 if(!account||syncing)return;
 const id=loginId;syncing=true;
 try{
  const data=await call('tasks');if(id!==loginId)return;
  estimateDownloads(data);
  if(data.some(t=>t.status==='done'&&t.kind==='upload'&&jobs.some(old=>old.id===t.id&&old.status!=='done'))){
   capacity();if(view==='files'&&!chosen.size&&!DrivePreview.active&&!$('box').open)refresh();
  }
  const changed=JSON.stringify(jobs)!==JSON.stringify(data);jobs=data;
  if(changed&&view==='transfers')renderJobs();
  const active=jobs.filter(t=>['pending','running'].includes(t.status)).length+cloud.filter(t=>!ended(t)).length;
  $('nav').children[1].lastChild.textContent=views.transfers+(active?'  ·  '+active:'');
  const due=cloud.filter(t=>t.task&&Date.now()>=t.nextPoll&&!t.checking&&!ended(t)).sort((a,b)=>a.nextPoll-b.nextPoll);
  if(due.length&&cloud.filter(t=>t.checking).length<2)pollCloud(due[0]);
 }catch(e){if(view==='transfers')fail(e)}finally{syncing=false}
}
for(const [key,title] of Object.entries(views)){
 const b=btn(title,()=>{if(key==='files')trail=[home];navigate(key)},'',key);b.dataset.view=key;$('nav').append(b);
}
$('settings').append(icon('settings'));$('settings').onclick=preferences;
$('refresh').append(icon('refresh'));$('refresh').onclick=()=>{if(view==='transfers')cloud.forEach(t=>t.nextPoll=0);refresh();capacity()};
$('search').prepend(icon('search'));$('account').onclick=userPanel;
function dismiss(){if(!locked)(backToPreview||closeBox)()}
$('close').append(icon('close'));$('close').onclick=dismiss;
$('box').oncancel=e=>{e.preventDefault();dismiss()};
$('query').onkeydown=e=>{if(e.key==='Enter'&&!e.isComposing){keyword=e.target.value.trim();page=1;refresh()}};
$('query').oninput=e=>{if(!e.target.value&&keyword){keyword='';page=1;refresh()}};
document.addEventListener('keydown',e=>{
 if(DrivePreview.active){if(e.key==='F5')e.preventDefault();return}
 if(view==='files'&&e.code==='Space'&&!e.repeat&&!e.ctrlKey&&!e.altKey&&chosen.size===1&&!$('box').open&&!e.target.closest('button,input,textarea,select')){
  const file=rows[[...chosen][0]];
  if(file&&!file.dir){e.preventDefault();DrivePreview.open(file,rows);return}
 }
 if(e.key==='F5'){e.preventDefault();if(account&&!$('box').open)refresh()}
 if(!account||$('box').open||e.target.tagName==='INPUT')return;
 if(e.ctrlKey&&e.key==='f'&&view==='files'){e.preventDefault();$('query').focus()}
 if(view==='transfers'||!rows.length)return;
 if(e.ctrlKey&&e.key==='a'){e.preventDefault();all(true)}
 if(e.key==='Escape')all(false);
 if(e.key==='F2'&&view==='files'&&chosen.size===1)naming(rows[[...chosen][0]]);
});
setInterval(sync,1000);setInterval(handleOpen,700);window.addEventListener('focus',handleOpen);boot().then(handleOpen);
