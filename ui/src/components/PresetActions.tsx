import React, {createContext,useContext,useEffect,useRef,useState} from 'react';
import {createPortal} from 'react-dom';
import {Check, Download, Link2, Palette, Pin, RotateCcw, Trash2} from 'lucide-react';
import {setPaletteColor} from '../effectPalette';
import {PaletteSwatches} from './PaletteSwatches';
import type {SceneProfile} from '../settings';
import {isPresetPinned,PRESET_CATALOG} from '../presets';
import {downloadJson,profileLink} from '../transfer';
type Source='builtin'|'custom';
type Entry={profile:SceneProfile;source:Source;apply:()=>void};
type Actions={catalog:SceneProfile[];open:(e:React.MouseEvent,entry:Entry)=>void;requestDelete:(name:string,source:Source)=>void;restore:()=>void;isAltered:(name:string)=>boolean};
const Context=createContext<Actions|null>(null);
export function usePresetActions(){return useContext(Context)!}
const warnKey=(source:Source)=>'halo.confirmDelete.'+source;
type Props={
  children:React.ReactNode;altered:Record<string,SceneProfile>;pins:string[];deleted:string[];
  pin:(name:string)=>void;unpin:(name:string)=>void;
  remove:(name:string,source:Source)=>Promise<string>;restore:()=>void;
  save:(profile:SceneProfile,source:Source)=>Promise<boolean>;reset:(name:string)=>void;
  notify:(message:string)=>void;
};
export function PresetActionsProvider(p:Props){
  const [menu,setMenu]=useState<(Entry&{x:number;y:number})|null>(null);
  const [dialog,setDialog]=useState<{kind:'delete';name:string;source:Source}|{kind:'restore'}|{kind:'edit';entry:Entry}|null>(null);
  const [draft,setDraft]=useState<SceneProfile|null>(null);
  const [skip,setSkip]=useState(false);
  const [busy,setBusy]=useState(false);
  const ref=useRef<HTMLDialogElement>(null);
  const menuRef=useRef<HTMLDivElement>(null);
  const catalog=PRESET_CATALOG.map(item=>p.altered[item.name]??item);
  function requestDelete(name:string,source:Source){
    setMenu(null);setSkip(false);
    if(localStorage.getItem(warnKey(source))==='true'){void p.remove(name,source);return}
    setDialog({kind:'delete',name,source});
  }
  const restore=()=>{setMenu(null);setDialog({kind:'restore'})};
  function open(e:React.MouseEvent,entry:Entry){
    e.preventDefault();e.stopPropagation();
    setMenu({...entry,x:Math.max(6,Math.min(e.clientX,window.innerWidth-210)),y:Math.max(6,Math.min(e.clientY,window.innerHeight-300))});
  }
  useEffect(()=>{
    if(!menu)return;
    menuRef.current?.querySelector<HTMLButtonElement>('button')?.focus();
    const outside=(e:PointerEvent)=>{if(!menuRef.current?.contains(e.target as Node))setMenu(null)};
    const key=(e:KeyboardEvent)=>{if(e.key==='Escape')setMenu(null);if(e.key==='ArrowDown'||e.key==='ArrowUp'){e.preventDefault();const buttons=Array.from(menuRef.current?.querySelectorAll('button')??[]);const i=buttons.indexOf(document.activeElement as HTMLButtonElement);buttons[(i+(e.key==='ArrowDown'?1:buttons.length-1))%buttons.length]?.focus()}};
    document.addEventListener('pointerdown',outside);document.addEventListener('keydown',key);
    return()=>{document.removeEventListener('pointerdown',outside);document.removeEventListener('keydown',key)};
  },[menu]);
  useEffect(()=>{if(dialog&&!ref.current?.open)ref.current?.showModal();else if(!dialog)ref.current?.close()},[dialog]);
  function edit(entry:Entry){setMenu(null);setDraft(structuredClone(entry.profile));setDialog({kind:'edit',entry})}
  async function confirm(){
    if(!dialog)return;setBusy(true);
    try{
      if(dialog.kind==='restore'){p.restore();setDialog(null)}
      if(dialog.kind==='delete'){
        if(await p.remove(dialog.name,dialog.source)==='ok'){if(skip)localStorage.setItem(warnKey(dialog.source),'true');setDialog(null)}
      }
      if(dialog.kind==='edit'&&draft){
        if(await p.save(draft,dialog.entry.source))setDialog(null);
      }
    }catch(e){p.notify(String(e))}finally{setBusy(false)}
  }
  function share(entry:Entry,link:boolean){
    setMenu(null);
    if(link)void navigator.clipboard.writeText(profileLink(entry.profile)).then(()=>p.notify('Preset link copied. Paste it into Import link to use it on another device.')).catch(e=>p.notify(String(e)));
    else void downloadJson(entry.profile.name,{format:'halo-iro-profile-v1',profile:entry.profile}).then(path=>p.notify('Saved to '+path)).catch(e=>p.notify(String(e)));
  }
  return <Context.Provider value={{catalog,open,requestDelete,restore,isAltered:n=>!!p.altered[n]}}>
    {p.children}
    {menu&&createPortal(<div ref={menuRef} className="preset-context-menu" role="menu" aria-label={menu.profile.name+' actions'} style={{left:menu.x,top:menu.y}} onContextMenu={e=>e.preventDefault()}>
      <button role="menuitem" onClick={()=>{menu.apply();setMenu(null)}}><Check size={15}/>Set preset</button>
      <button role="menuitem" onClick={()=>{(isPresetPinned(p.pins,menu.profile.name)?p.unpin:p.pin)(menu.profile.name);setMenu(null)}}><Pin size={15}/>{isPresetPinned(p.pins,menu.profile.name)?'Unpin':'Pin'}</button>
      <button role="menuitem" onClick={()=>edit(menu)}><Palette size={15}/>Customize</button>
      {menu.source==='builtin'&&p.altered[menu.profile.name]&&<button role="menuitem" onClick={()=>{p.reset(menu.profile.name);setMenu(null)}}><RotateCcw size={15}/>Reset to default</button>}
      {(menu.source==='custom'||p.altered[menu.profile.name])&&<>
        <button role="menuitem" onClick={()=>share(menu,true)}><Link2 size={15}/>Copy share link</button>
        <button role="menuitem" onClick={()=>share(menu,false)}><Download size={15}/>Export preset file</button>
      </>}
      <button role="menuitem" className="danger" onClick={()=>requestDelete(menu.profile.name,menu.source)}><Trash2 size={15}/>Delete</button>
    </div>,document.body)}
    <dialog ref={ref} className="hi-dialog preset-dialog" onCancel={e=>{e.preventDefault();if(!busy)setDialog(null)}} aria-labelledby="preset-action-title">
      {dialog&&<>
        <h3 id="preset-action-title" className="hi-subhead font-display">{dialog.kind==='delete'?'Delete '+dialog.name+'?':dialog.kind==='restore'?'Restore deleted default presets?':'Customize '+dialog.entry.profile.name}</h3>
        {dialog.kind==='delete'&&<>
          <p className="hi-note my-3">{dialog.source==='custom'?'This permanently deletes your custom preset. You cannot recover it unless you previously exported it.':<>You can bring this default preset back with <RotateCcw size={14} className="inline" aria-hidden="true"/> Restore above the preset collection.</>}</p>
          <label className="flex items-center gap-2 text-sm"><input type="checkbox" checked={skip} onChange={e=>setSkip(e.target.checked)}/>Do not show again</label>
        </>}
        {dialog.kind==='restore'&&<p className="hi-note my-3">This will restore {p.deleted.length} deleted default preset(s). Your custom presets and saved alterations will be kept.</p>}
        {dialog.kind==='edit'&&draft&&<div className="grid gap-3 my-4">
          <PaletteSwatches profile={draft} change={(index,color)=>setDraft(current=>current?setPaletteColor(current,index,color):current)}/>
          {draft.effect.kind==='ambient_screen'&&<p className="hi-note">Edit a tint to recolor the live display while retaining its motion and brightness.</p>}
          <label className="grid gap-1 text-sm">Brightness {Math.round(draft.brightness*100)}%<input type="range" min="0" max="1" step=".01" value={draft.brightness} onChange={e=>setDraft({...draft,brightness:Number(e.target.value)})}/></label>
          <label className="grid gap-1 text-sm">Speed {draft.speed.toFixed(1)}×<input type="range" min=".1" max="3" step=".1" value={draft.speed} onChange={e=>setDraft({...draft,speed:Number(e.target.value)})}/></label>
        </div>}
        <div className="flex gap-2 justify-end mt-4"><button className="hi-action" disabled={busy} onClick={()=>setDialog(null)}>Cancel</button><button className={'hi-action '+(dialog.kind==='delete'?'bt-remove':'hi-primary')} disabled={busy} onClick={()=>void confirm()}>{dialog.kind==='delete'?'Delete':dialog.kind==='restore'?'Restore defaults':'Save & apply'}</button></div>
      </>}
    </dialog>
  </Context.Provider>
}
