const $=id=>document.getElementById(id);
const HOST='com.eko.linuxdownloadmanager';let tab=null,busy=false,polling=false;
const sendNative=payload=>new Promise(resolve=>chrome.runtime.sendNativeMessage(HOST,payload,result=>resolve(chrome.runtime.lastError?{ok:false,error:chrome.runtime.lastError.message}:result)));
const control=payload=>chrome.runtime.sendMessage({type:'popup-control',tabId:tab?.id,...payload});
function error(message){$('error').hidden=!message;$('error').textContent=message||'';}
function size(n){if(n==null)return '—';let i=0;while(n>=1024&&i<4){n/=1024;i++;}return `${n.toFixed(i?1:0)} ${['B','KB','MB','GB','TB'][i]}`;}
function node(tag,cls,text){const e=document.createElement(tag);if(cls)e.className=cls;if(text!=null)e.textContent=text;return e;}
async function action(payload){busy=true;try{const result=await sendNative(payload);if(!result?.ok)throw new Error(result?.error||'Application unavailable');error('');return true;}catch(e){error(String(e));return false;}finally{busy=false;}}
function transferButton(label, command, id) {
  const button = node('button');
  const ns = 'http://www.w3.org/2000/svg';
  const icon = document.createElementNS(ns, 'svg');
  icon.setAttribute('class', 'glyph');
  icon.setAttribute('aria-hidden', 'true');
  const use = document.createElementNS(ns, 'use');
  use.setAttribute('href', '#' + command + '-icon');
  icon.append(use);
  button.append(icon);
  button.title = label;
  button.setAttribute('aria-label', label);
  button.onclick = async () => {
    button.disabled = true;
    await action({action: command, id});
    button.disabled = false;
    refresh();
  };
  return button;
}

function downloadRow(item) {
  const row = node('div', 'download');
  row.dataset.id = item.id;
  row.dataset.state = item.status;
  const info = node('div', 'info');
  const line = node('div', 'line');
  const name = node('div', 'filename');
  const suffix = item.name.match(/\.[a-z0-9]{1,8}$/i)?.[0] || '';
  name.append(node('span', 'name', item.name.slice(0, item.name.length - suffix.length)), suffix);
  name.title = item.name;
  line.append(name, node('span', 'percent'));

  const bar = node('div', 'bar');
  bar.setAttribute('role', 'progressbar');
  bar.setAttribute('aria-label', item.name);
  bar.append(node('i'));
  info.append(line, bar, node('div', 'meta'));

  const controls = node('div', 'actions');
  const paused = ['paused', 'failed', 'cancelled'].includes(item.status);
  controls.append(
    paused ? transferButton('Resume', 'resume', item.id)
           : transferButton('Pause', 'pause', item.id),
    transferButton('Cancel', 'cancel', item.id)
  );
  row.append(info, controls);
  return row;
}

function renderTransfers(rows) {
  const list = $('download-list');
  $('no-downloads').hidden = rows.length > 0;
  $('summary').hidden = !rows.length;
  $('queue-count').textContent = rows.length + (rows.length === 1 ? ' transfer' : ' transfers');
  const speed = rows.reduce((sum, r) => sum + (Number(r.speedBytesPerSecond) || 0), 0);
  $('speed').textContent = speed ? '↓ ' + size(speed) + '/s' : '';

  // Keep action buttons focused during progress updates.
  const key = JSON.stringify(rows.map(r => [r.id, r.status, r.name]));
  if (list.dataset.ids !== key) {
    list.replaceChildren(...rows.map(downloadRow));
    list.dataset.ids = key;
  }
  rows.forEach((item, index) => {
    const row = list.children[index];
    const bar = row.querySelector('.bar');
    const done = item.downloadedBytes || 0;
    const pct = item.totalBytes ? Math.min(100, Math.floor(100 * done / item.totalBytes)) : null;
    bar.hidden = pct == null;
    if (pct != null) {
      bar.setAttribute('aria-valuenow', pct);
      bar.firstChild.style.width = pct + '%';
    }
    row.querySelector('.percent').textContent = pct == null ? '' : pct + '%';
    const state = item.status === 'in_progress' ? 'Downloading' : item.status.replaceAll('_', ' ').replace(/^./, c => c.toUpperCase());
    const parts = [state, size(done) + (item.totalBytes ? ' / ' + size(item.totalBytes) : '')];
    if (rows.length > 1 && item.speedBytesPerSecond) parts.push(size(item.speedBytesPerSecond) + '/s');
    row.querySelector('.meta').textContent = parts.join(' · ');
  });
}

async function refresh() {
  if (polling || busy) return;
  polling = true;
  try {
    const result = await sendNative({action: 'status'});
    if (!result?.ok) throw new Error(result?.error || 'Application unavailable');
    renderTransfers(result.downloads || []);
    $('connection').textContent = 'Connected';
    $('connection').className = 'online';
  } catch (e) {
    $('connection').textContent = 'Offline · Restart the app';
    $('connection').className = '';
    $('summary').hidden = true;
    $('no-downloads').hidden = true;
    $('download-list').replaceChildren();
    delete $('download-list').dataset.ids;
  } finally {
    polling = false;
  }
}

async function media(){const data=await control({});if(!data?.ok){error(data?.error||'Could not read extension state');return;}const list=$('media-list');list.replaceChildren();const rows=data.media||[];$('no-media').hidden=rows.length>0;for(const m of rows){const row=node('div','media-row');const name=node('div','info');
try {
  const url = new URL(m.url);
  name.append(node('strong','name',url.hostname), node('div','name',url.pathname.split('/').pop() || 'Media stream'));
} catch {
  name.textContent = 'Media stream';
}
const button=node('button','','Download');button.onclick=async event=>{if(event.isTrusted!==true)return;button.disabled=true;const cookies=await chrome.cookies.getAll({url:m.url}).catch(()=>[]);const ok=await action({url:m.url,streamManifest:m.streamManifest,sourcePageUrl:m.referrerUrl||tab?.url,httpHeaders:{referer:m.referrerUrl||tab?.url||'',cookie:cookies.map(c=>c.name+'='+c.value).join('; ')}});button.disabled=false;if(ok)button.textContent='Added';};row.append(name,button);list.append(row);}}
let defaultExtensions=[];
function parseExtensions(text){const parts=text.toLowerCase().split(/[\s,;]+/).filter(Boolean).map(x=>x.replace(/^\./,''));if(parts.some(x=>! /^[a-z0-9]{1,20}$/.test(x)))throw new Error('Enter extensions such as zip, mp4, pdf.');const values=[...new Set(parts)];if(values.length>300)throw new Error('You can add up to 300 file types.');return values;}
function updateTypeCount(){try{$('extension-count').textContent=parseExtensions($('extensions').value).length+' file types';}catch{$('extension-count').textContent='The list contains an invalid extension.';}}
function addExtensions(){const values=parseExtensions($('extensions').value+' '+$('custom').value);$('extensions').value=values.join(', ');$('custom').value='';updateTypeCount();}
async function loadMediaPreferences(){const result=await sendNative({action:'media_preferences'});if(!result?.ok){$('save-media').disabled=true;error(result?.error||'Could not load preferences. Update and restart LDM.');return;}const p=result.preferences;$('media-container').value=p.container;$('media-height').value=String(p.maxHeight);updateMediaFields();$('save-media').disabled=false;}
function updateMediaFields(){$('media-height').disabled=['mp3','m4a'].includes($('media-container').value);}
$('media-container').onchange=updateMediaFields;
$('save-media').onclick=async()=>{const b=$('save-media');b.disabled=true;try{const result=await sendNative({action:'media_preferences',preferences:{container:$('media-container').value,maxHeight:Number($('media-height').value)}});if(!result?.ok)throw new Error(result?.error||'Could not save');$('media-saved').textContent='Saved. Choose “Use saved preferences” in the video download menu.';error('');}catch(e){error(String(e));}finally{b.disabled=false;}};
async function init(){[tab]=await chrome.tabs.query({active:true,currentWindow:true});const data=await control({});if(data?.ok){$('capture-enabled').checked=data.settings.enabled;defaultExtensions=data.defaults||Object.entries(data.groups).filter(([k])=>k!=='image').flatMap(([,v])=>v.extensions||[]);$('extensions').value=(data.settings.extensions||parseExtensions((data.settings.groups||[]).flatMap(g=>data.groups[g]?.extensions||[]).join(',')+','+(data.settings.custom||''))).join(', ');updateTypeCount();}else error(data?.error||'Could not load capture settings');await loadMediaPreferences();await media();await refresh();}
$('extensions').oninput=()=>{updateTypeCount();$('saved').textContent='Unsaved changes';};
$('add-extension').onclick=()=>{try{addExtensions();error('');$('saved').textContent='Added to the list. Click Save to apply.';}catch(e){error(String(e));}};
$('custom').onkeydown=e=>{if(e.key==='Enter'){e.preventDefault();$('add-extension').click();}};
$('reset-types').onclick=()=>{$('extensions').value=defaultExtensions.join(', ');$('custom').value='';updateTypeCount();$('saved').textContent='Default list restored. Click Save to apply.';error('');};
document.querySelectorAll('[data-tab]').forEach(b=>b.onclick=()=>{document.querySelectorAll('[data-tab]').forEach(x=>{x.classList.toggle('active',x===b);x.setAttribute('aria-pressed',String(x===b));$(x.dataset.tab).hidden=x!==b;});if(b.dataset.tab==='media')media();});
$('save').onclick=async()=>{const button=$('save');button.disabled=true;try{addExtensions();const extensions=parseExtensions($('extensions').value);const data=await control({settings:{enabled:$('capture-enabled').checked,extensions,groups:[],custom:''}});if(!data?.ok)throw new Error(data?.error||'Could not save settings');error('');$('saved').textContent='Saved. Applies immediately to new downloads.';}catch(e){error(String(e));}finally{button.disabled=false;}};
$('browse').onclick = () => document.querySelector('[data-tab="media"]').click();
$('capture-enabled').onchange = () => { $('saved').textContent = 'Unsaved changes'; };
$('open').onclick=()=>action({action:'show'});
$('page-video').onclick=async event=>{if(event.isTrusted!==true)return;if(!tab?.url||!/^https?:/.test(tab.url)){error('Open a video page first.');return;}let transfer;
if(/(^|\.)youtube\.com$/.test(new URL(tab.url).hostname)){
 const selected=await chrome.tabs.sendMessage(tab.id,{type:'selected-audio-language'}).catch(()=>null);
 if(!selected?.language){error('Could not read the selected audio language. Reload YouTube and select an audio track.');return;}
 const prefs=await sendNative({action:'media_preferences'});if(!prefs?.ok){error(prefs?.error||'Could not load preferences');return;}
 transfer={...prefs.preferences,audioLanguage:selected.language};
}
const ok=await action({url:tab.url,forceYtdlp:true,sourcePageUrl:tab.url,sourceTitle:tab.title,transfer});if(ok)$('page-video').textContent='Added to downloads';};
init().catch(e=>error(String(e)));const timer=setInterval(()=>{if(!document.hidden)refresh();},2000);window.addEventListener('unload',()=>clearInterval(timer));

// This setting belongs to the browser, even when the native host is offline.
async function setupVideoVisibility() {
  const toggle = $('video-buttons');
  let changed = false;
  chrome.storage.onChanged.addListener((changes, area) => {
    if (area !== 'local' || !changes.showVideoButtons) return;
    changed = true;
    toggle.checked = changes.showVideoButtons.newValue !== false;
  });
  const saved = await chrome.storage.local.get('showVideoButtons');
  if (!changed) toggle.checked = saved.showVideoButtons !== false;
  toggle.closest('label').hidden = false;
  toggle.disabled = false;
  toggle.onchange = async () => {
    const enabled = toggle.checked;
    toggle.disabled = true;
    try {
      await chrome.storage.local.set({showVideoButtons: enabled});
    } catch {
      toggle.checked = !enabled;
      error('Could not save video button visibility.');
    } finally {
      toggle.disabled = false;
    }
  };
}
if (chrome.storage?.local) setupVideoVisibility().catch(() => error('Could not load video button visibility.'));
