import { useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { ArrowUpRight, Copy } from 'lucide-react';
import { HaloEmblem } from './HaloEmblem';
import type { ChannelMapping, PawnIoStatus } from '../types';

const links = {home:'https://dskun.dev',github:'https://github.com/fahim-dskun',mochi:'https://github.com/iimochiko'} as const;
type Report = {
  version:string;
  channels:ChannelMapping[];
  lighting_error:string|null;
  gpu_diagnostics:string[];
  ram_diagnostics:string[];
  pawnio:PawnIoStatus;
  loaded_plugins?:{id:string;name:string;protocol:string}[];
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
        plugins:report.loaded_plugins??[],
        error:report.lighting_error,
      };
      await navigator.clipboard.writeText(JSON.stringify(summary,null,2));
      setStatus('Copied. Review the report before sharing it.');
    } catch (err) { setStatus('Could not copy diagnostics. '+String(err)); }
    finally { setCopying(false); }
  }
  return <section className="frosted-panel hi-prose-card rounded-xl p-8 space-y-6 text-base leading-relaxed">
    <header className="flex gap-4 items-center">
      <HaloEmblem size={48}/>
      <div><h1 className="hi-title">halo-iro v1.0</h1>
        <p className="hi-note">Created by fahim-dskun and iimochiko</p></div>
    </header>
    <p>We built halo-iro so you can set up your PC and room lights in one place. Arrange your devices on the canvas, choose a scene, then close the window. The lights keep running, and you can switch profiles from the Windows tray.</p>
    <div className="hi-rule"/>
    <div className="space-y-3">
      <h2 className="hi-subhead font-display">Found a bug or a missing device?</h2>
      <p>Tell us which model you use, what you expected and what happened. If the colors look wrong, it helps to know which color you picked and what you saw instead.</p>
      <div className="flex flex-wrap gap-2.5">
        {(['github','mochi','home'] as const).map(link=><a key={link} href={links[link]} className="hi-action"
          target="_blank" rel="noreferrer" onClick={e=>{
            if(!desktop)return;
            e.preventDefault();
            void invoke('open_about_link',{link}).catch(err=>setStatus(String(err)));
          }}>{links[link].slice(8)} <ArrowUpRight size={15} strokeWidth={1.5}/></a>)}
        <button className="hi-action" disabled={!desktop||copying} onClick={()=>void copy()}><Copy size={15} strokeWidth={1.5}/>Copy Diagnostics</button>
      </div>
      <p className="hi-note" role="status">{status|| (desktop?'Copies hardware details and errors to your clipboard. Nothing is sent automatically.':'Diagnostics are available in the desktop app.')}</p>
    </div>
    <footer className="hi-note border-t border-current/15 pt-4">Released under the GNU GPLv3 or later. We used AI to help write parts of the code.</footer>
  </section>
}
