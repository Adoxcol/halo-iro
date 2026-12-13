import { useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { ArrowUpRight, Copy } from 'lucide-react';
import { HaloEmblem } from './HaloEmblem';
import type { ChannelMapping, PawnIoStatus } from '../types';

const links = {home:'https://dskun.dev',github:'https://github.com/fahim-dskun'} as const;
type Report = {
  version:string;
  channels:ChannelMapping[];
  lighting_error:string|null;
  gpu_diagnostics:string[];
  ram_diagnostics:string[];
  pawnio:PawnIoStatus;
};

export function About({desktop}:{desktop:boolean}) {
  const [status,setStatus]=useState('');
  const [copying,setCopying]=useState(false);
  async function copy() {
    setCopying(true);
    try {
      const report=await invoke<Report>('rpc',{method:'export_diagnostics',params:{}});
      // Omit configuration, user labels, raw HID lists and the write history.
      const summary={
        version:report.version,
        channels:report.channels.map(({category,bus,led_count,sync_mode})=>
          ({category,bus,led_count,sync_mode})),
        pawnio:report.pawnio.state,
        gpu:report.gpu_diagnostics,
        ram:report.ram_diagnostics,
        error:report.lighting_error,
      };
      await navigator.clipboard.writeText(JSON.stringify(summary,null,2));
      setStatus('Copied. Review the report before sharing it.');
    } catch (err) { setStatus('Could not copy diagnostics. '+String(err)); }
    finally { setCopying(false); }
  }
  return <section className="frosted-panel rounded-xl max-w-2xl mx-auto p-7 space-y-6 text-sm leading-relaxed">
    <header className="flex gap-4 items-center">
      <HaloEmblem size={50}/>
      <div><h2 className="font-display text-2xl">halo-iro v0.5 (Beta)</h2>
        <p className="hi-note">RGB lighting for Windows</p></div>
    </header>
    <p>Arrange your devices on the canvas the way they sit on your desk. Pick one scene for everything, or give individual devices their own colors. You can close the window and change scenes from the tray.</p>
    <div className="hi-rule"/>
    <div className="space-y-3">
      <h3 className="font-display text-lg">Found a bug or a missing device?</h3>
      <p>If a device is missing or a color looks wrong in this beta, tell me which model you use, what you expected and what happened. You can include a short diagnostic report.</p>
      <div className="flex flex-wrap gap-2">
        {(['home','github'] as const).map(link=><a key={link} href={links[link]} className="hi-action"
          target="_blank" rel="noreferrer" onClick={e=>{
            if(!desktop)return;
            e.preventDefault();
            void invoke('open_about_link',{link}).catch(err=>setStatus(String(err)));
          }}>{links[link].slice(8)} <ArrowUpRight size={14}/></a>)}
        <button className="hi-action" disabled={!desktop||copying} onClick={()=>void copy()}><Copy size={14}/>Copy Diagnostics</button>
      </div>
      <p className="hi-note" role="status">{status|| (desktop?'Copies hardware details and errors to your clipboard. Nothing is sent automatically.':'Diagnostics are available in the desktop app.')}</p>
    </div>
    <footer className="hi-note border-t pt-4">Released under the GNU GPLv3 or later. Built with AI assistance.</footer>
  </section>
}
