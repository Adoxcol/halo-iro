import React,{useEffect,useRef,useState} from 'react';
import {sections,parseTransfer,type Section} from '../transfer';
export function TransferPanel({open,calibrationOnly,busy,close,onExport,onImport}:{open:boolean;calibrationOnly:boolean;busy:boolean;close:()=>void;onExport:(ids:Section[])=>Promise<void>;onImport:(data:unknown)=>Promise<void>}){
 const ref=useRef<HTMLDialogElement>(null);
 const [selected,setSelected]=useState<Section[]>([]);
 const [link,setLink]=useState('');
 const [fileName,setFileName]=useState('');
 const [pending,setPending]=useState<unknown>(null);
 const [message,setMessage]=useState('');
 const [running,setRunning]=useState(false);
 useEffect(()=>{if(open){setSelected(calibrationOnly?['color_calibrations']:sections.map(s=>s.id));setMessage('');setPending(null);setLink('');setFileName('');if(!ref.current?.open)ref.current?.showModal()}else ref.current?.close()},[open,calibrationOnly]);
 async function run(fn:()=>Promise<void>){setRunning(true);setMessage('');try{await fn();close()}catch(e){setMessage(String(e))}finally{setRunning(false)}}
 function inspect(text:string,name:string){try{const data=parseTransfer(text);setPending(data);setFileName(name);setMessage('')}catch(e){setPending(null);setMessage('Could not read this file or link: '+String(e))}}
 const available=calibrationOnly?sections.filter(s=>s.id==='color_calibrations'):sections;
 return <dialog ref={ref} className="hi-dialog" style={{maxWidth:530}} aria-labelledby="transfer-title" onCancel={e=>{e.preventDefault();if(!running)close()}}>
  <h2 id="transfer-title" className="hi-subhead font-display">{calibrationOnly?'Color calibration transfer':'Import, export & backup'}</h2>
  <h3 className="hi-subhead mt-4">Export</h3>
  <div className="grid gap-3 my-3">
   {available.map(s=><label key={s.id} className="flex gap-3 items-start"><input type="checkbox" checked={selected.includes(s.id)} onChange={e=>setSelected(v=>e.target.checked?[...v,s.id]:v.filter(x=>x!==s.id))}/><span><span className="block text-sm font-medium">{s.label}</span><small className="hi-note">{s.note}</small></span></label>)}
  </div>
  <button className="hi-action hi-primary" disabled={busy||running||!selected.length} onClick={()=>void run(()=>onExport(selected))}>{selected.length===5?'Save full local backup':'Download selected data'}</button>
  <hr className="my-4 opacity-30"/>
  <h3 className="hi-subhead">Import</h3>
  <p className="hi-note my-2">Importing updates matching names and device IDs. A complete backup replaces the backed-up settings. Only import files you trust.</p>
  <div className="grid gap-2"><label className="hi-action cursor-pointer">Choose JSON file<input type="file" accept=".json,application/json" className="hidden" onChange={e=>{const f=e.target.files?.[0];e.target.value='';if(f){if(f.size>16*1024*1024){setMessage('File too large (16 MB limit).');return}void f.text().then(t=>inspect(t,f.name)).catch(e=>setMessage(String(e)))}}}/></label>
  {!calibrationOnly&&<div className="flex gap-2"><input className="hi-input flex-1 min-w-0" type="text" aria-label="Shared preset link" placeholder="Paste halo-iro preset link" value={link} onChange={e=>{setLink(e.target.value);setPending(null)}}/><button className="hi-action" disabled={!link.trim()} onClick={()=>inspect(link,'Shared preset link')}>Read link</button></div>}
  {pending!==null&&<div className="grid gap-2"><p className="hi-note">Ready to import: {fileName}</p><button className="hi-action hi-primary" disabled={busy||running} onClick={()=>void run(()=>{if(calibrationOnly){const v=pending as any;if(v?.color_calibrations===undefined)throw Error('This file does not contain calibration settings.');return onImport({format:'halo-iro-settings-v1',color_calibrations:v.color_calibrations})}return onImport(pending)})}>Confirm import</button></div>}</div>
  {message&&<p role="alert" className="hi-note my-2">{message}</p>}
  <div className="flex justify-end mt-4"><button className="hi-action" disabled={running} onClick={close}>Close</button></div>
 </dialog>
}
