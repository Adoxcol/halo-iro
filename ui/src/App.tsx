import {About} from './components/About';
import {CardMenu,DeviceStudio,type Overlay} from './components/DeviceStudio';
import {LedPreview, type Preview} from './components/LedPreview';
import type {Effect} from './settings';
import {listen} from '@tauri-apps/api/event';
import {DeviceIcon, Inspector, SetupWizard, label} from './components/DevicePanel';
import React, { useEffect, useState } from 'react';
import { invoke as tauriInvoke, isTauri } from '@tauri-apps/api/core';
import { DetectedConflict, effects, HaloConfig, SceneProfile } from './settings';
import {
  Sun,
  Moon,
  Sparkles,
  ShieldAlert,
  Cpu,
  Info,
  Sliders,
  Wand2,
  CheckCircle2,
} from 'lucide-react';
import { HaloEmblem } from './components/HaloEmblem';
import { IdentifyWizardModal } from './components/IdentifyWizardModal';
import { ChannelMapping, ConflictItem, DeviceSyncMode, EffectKind, PawnIoStatus } from './types';

const channelKey = (dev: ChannelMapping) => `${dev.device_id}::${dev.channel_index}`;
const syncMode = (dev: ChannelMapping) => dev.sync_mode ?? dev.default_sync_mode ?? 'full_dynamic';

const INITIAL_DEVICES: ChannelMapping[] = [
  {
    device_id: 'virtual::argb',
    channel_index: 0,
    nickname: 'Case fans',
    hardware_label: 'ARGB header 1',
    bus: 'USB HID',
    template: 'mirrored_fan_hub',
    category:'case_fans', auto_classified:false, resizable:true, max_led_count:120,
    led_count: 12,
    mirrored_copies: 8,
    position: { x: 0.22, y: 0.36 },
    requires_pawnio: false,
    needs_mapping: true,
    enabled: true,
  },
  {
    device_id: 'virtual::graphics',
    channel_index: 0,
    nickname: 'Graphics card',
    hardware_label: 'Shroud & Side Bar',
    bus: 'NVAPI I2C (User-Mode)',
    template: 'gpu',
    category:'gpu', auto_classified:true,
    led_count: 16,
    mirrored_copies: 1,
    position: { x: 0.54, y: 0.44 },
    requires_pawnio: false,
    needs_mapping: false,
    enabled: true,
  },
  {
    device_id: 'virtual::keyboard',
    default_sync_mode: 'static_only', is_webhid_peripheral:true,
    channel_index: 0,
    nickname: 'Keyboard',
    hardware_label: 'Per-Key Matrix',
    bus: 'USB HID',
    template: 'keyboard',
    category:'keyboard', auto_classified:true,
    led_count: 82,
    mirrored_copies: 1,
    position: { x: 0.48, y: 0.78 },
    requires_pawnio: false,
    needs_mapping: false,
    enabled: true,
  },
  {
    device_id: 'virtual::memory',
    channel_index: 0,
    nickname: 'RGB memory 1',
    hardware_label: 'ENE DDR5 SMBus',
    bus: 'SMBus (Opt-In PawnIO)',
    template: 'ram_stick',
    category:'ram', auto_classified:true,
    led_count: 8,
    mirrored_copies: 1,
    position: { x: 0.78, y: 0.30 },
    requires_pawnio: true,
    needs_mapping: false,
    enabled: true,
  },
  {
    device_id: 'virtual::memory',
    channel_index: 1,
    nickname: 'RGB memory 2',
    hardware_label: 'ENE DDR5 SMBus',
    bus: 'SMBus (Opt-In PawnIO)',
    template: 'ram_stick',
    category:'ram', auto_classified:true,
    led_count: 8,
    mirrored_copies: 1,
    position: { x: 0.85, y: 0.30 },
    requires_pawnio: true,
    needs_mapping: false,
    enabled: true,
  },
];

type PreviewColor = { r: number; g: number; b: number };
type PreviewGlobals = {
  brightness: number;
  speed: number;
  primary: PreviewColor;
  secondary: PreviewColor;
};

function hexToRgb(hex: string): PreviewColor {
  const m = /^#?([0-9a-f]{6})$/i.exec(hex.trim());
  if (!m) return { r: 200, g: 191, b: 224 };
  const v = parseInt(m[1], 16);
  return { r: (v >> 16) & 255, g: (v >> 8) & 255, b: v & 255 };
}

function rgbToHex(c: PreviewColor): string {
  const q = (n: number) => Math.round(Math.min(255, Math.max(0, n))).toString(16).padStart(2, '0');
  return `#${q(c.r)}${q(c.g)}${q(c.b)}`;
}

function invoke<T=unknown>(method:string,params:Record<string,unknown>={}):Promise<T>{return tauriInvoke<T>('rpc',{method,params})}
async function readChannels(){
  const channels=await invoke<ChannelMapping[]>('get_channels');
  return channels.map(d=>{
    if(!d.device_id.startsWith('virtual::'))return d;
    const name=d.category==='keyboard'?'Keyboard':d.category==='gpu'?'Graphics card':
      d.category==='ram'?'RGB memory '+(d.channel_index+1):'ARGB header '+(d.channel_index+1);
    return {...d,auto_nickname:name};
  });
}
function refreshTray(){ if (isTauri()) void tauriInvoke('refresh_tray').catch(() => {}); }

export function App() {
  const desktop = isTauri();
  const [config, setConfig] = useState<HaloConfig | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const [pairs,setPairs]=useState<Record<string,string>>({});
  const drag=React.useRef<{dev:ChannelMapping;x:number;y:number;origin:DOMRect;next:ChannelMapping;moved:boolean}|null>(null);

  function preview(d:ChannelMapping){setDevices(list=>list.map(item=>item.device_id===d.device_id && item.channel_index===d.channel_index?d:item));}
  function saveTransform(d:ChannelMapping){
    preview(d);
    if(desktop) void persist('update_channel_mapping',{mapping:{...d,sync_mode:config?.mappings[channelKey(d)]?.sync_mode,scale:d.scale??1,rotation_deg:d.rotation_deg??0}}).then(ok=>{if(!ok)setReload(n=>n+1)});
  }
  const [lamps, setLamps] = useState<string[]>([]);
  const [hid, setHid] = useState<{is_webhid_peripheral:boolean;known_lighting_family?:string;vendor_hex:string;product_hex:string;product_name:string;path:string;usage_page:number;usage:number;interface_number:number}[]>([]);
  const [ramDiag,setRamDiag]=useState<string[]>([]);
  const [gpuDiag, setGpuDiag] = useState<string[]>([]);
  const [exportPath,setExportPath] = useState('');
  useEffect(() => {
    if (!desktop) return;
    let live=true;
    const check=()=>void Promise.all([invoke<string[]>('unavailable_lamps'),invoke<string|null>('lighting_error')]).then(([v,err])=>{if(live){setLamps(v);if(err)setError(err)}}).catch(()=>{});
    check(); const timer=window.setInterval(check,4000);
    void invoke<typeof hid>('get_hid_devices').then(v=>{if(live)setHid(v)}).catch(e=>{if(live)setError(String(e))});
    void invoke<string[]>('gpu_diagnostics').then(v=>{if(live)setGpuDiag(v)}).catch(()=>{});
    return ()=>{live=false;clearInterval(timer)};
  },[desktop]);
  const [reload, setReload] = useState(0);
  const [dark, setDark] = useState(()=>localStorage.getItem('theme')==='dark');
  const [showSplash, setShowSplash] = useState(true);
  const [tab, setTab] = useState<'canvas' | 'conflicts' | 'hardware' | 'about'>('canvas');
  const [effect, setEffect] = useState<EffectKind>('pastel_diffusion');
  const [globals, setGlobals] = useState<PreviewGlobals>({
    brightness: 0.9,
    speed: 0.5,
    primary: { r: 200, g: 191, b: 224 },
    secondary: { r: 220, g: 234, b: 245 },
  });
  const [admin,setAdmin]=useState<boolean|null>(null);
  async function restartAdmin(){
    try { await tauriInvoke<boolean>('restart_admin'); }
    catch(err) { setError(String(err)); }
  }
  const [autostart, setAutostart] = useState(false);
  const [profileName, setProfileName] = useState('');
  const [devices, setDevices] = useState<ChannelMapping[]>(desktop ? [] : INITIAL_DEVICES);
  const [overlay,setOverlay]=useState<Overlay|null>(null);
  const resetDialog=React.useRef<HTMLDialogElement>(null);
  const [rerunSetup,setRerunSetup]=useState(false);
  const tapped=React.useRef({key:'',at:0});
  const [selectedKey, setSelectedKey] = useState('');
  const visible = devices.filter(d=>!d.hidden);
  const editing=visible.find(d=>channelKey(d)===overlay?.key);
  function openStudio(d:ChannelMapping,rename=false){
    setSelectedKey(channelKey(d));setOverlay({key:channelKey(d),kind:rename?'rename':'studio'});
  }
  function resetDevice(d:ChannelMapping){
    if(desktop) void persist('reset_device_layout',{channel_id:channelKey(d)});
    else preview({...d,position:INITIAL_DEVICES.find(i=>channelKey(i)===channelKey(d))?.position??{x:.5,y:.5},scale:1,rotation_deg:0});
  }
  const selected = visible.find(d => channelKey(d) === selectedKey)
    ?? visible.find(d => d.default_sync_mode === 'static_only') ?? visible[0];
  const [demoOverrides,setDemoOverrides]=useState<HaloConfig["device_overrides"]>({});
  const previewFrames=React.useRef<Preview>({offset:0,rate:1,scale:1,colors:{}});
  const [custom,setCustom]=useState<Effect|null>(null);
  const scene=custom??config?.active_effect??effects[effect];
  function changeScene(spec:Effect){
    setEffect(spec.kind);
    setCustom(spec);
    if(desktop)void persist('set_active_effect',{effect:spec}).then(()=>setCustom(null));
  }
  const ambient=scene.kind==='ambient_screen'||Object.values(config?.device_overrides??{}).some(o=>o.effect_override?.kind==='ambient_screen');
  useEffect(()=>{
    if(desktop)return;
    const frame=previewFrames.current;
    frame.offset+=performance.now()/1000*(frame.rate-globals.speed);
    frame.rate=globals.speed;
  },[desktop,globals.speed]);
  useEffect(()=>{
    if(!desktop||tab!=='canvas')return;
    let active=true,timer:number;
    async function sync(){
      try {
        if(!document.hidden){
          const sent=performance.now();
          const data=await invoke<Omit<Preview,'offset'>&{t:number}>('get_preview');
          if(active){
            const rate=data.rate??1;
            previewFrames.current={...data,rate,offset:data.t-rate*(performance.now()+sent)/2000};
          }
        }
      }catch(err){if(active)setError(String(err))}
      finally { if(active)timer=window.setTimeout(sync,ambient?66:250); }
    }
    void sync();
    return ()=>{active=false;clearTimeout(timer)};
  },[desktop,tab,ambient]);
  function overrideDevice(dev:ChannelMapping,patch:Record<string,unknown>){
    const key=channelKey(dev);
    const spec=patch.effect_override as Effect|undefined;
    if(spec?.kind==='custom_leds'&&!spec.per_led_colors.length){
      patch={...patch,effect_override:{kind:'custom_leds',per_led_colors:Array(dev.led_count).fill(globals.primary)}};
    }
    if(spec?.kind==='breathing_halo')patch={...patch,effect_override:{...spec,primary:globals.primary,secondary:globals.secondary}};
    const merge=(old:HaloConfig['device_overrides'])=>({...old,[key]:{...old?.[key],...patch}});
    if(!desktop){setDemoOverrides(merge);return}
    setConfig(prev=>prev?{...prev,device_overrides:merge(prev.device_overrides)}:prev);
    void persist('set_device_override',{key,override:patch});
  }
  function diagram(dev:ChannelMapping,large=false){
    return <LedPreview dev={dev} frames={previewFrames} globals={globals} scene={scene} override={(desktop?config?.device_overrides:demoOverrides)?.[channelKey(dev)]} large={large}
        paint={large?colors=>overrideDevice(dev,{effect_override:{kind:'custom_leds',per_led_colors:colors},color_override:null}):undefined} enabled={lightsOn&&dev.enabled&&(!desktop||!dev.requires_pawnio||pawnIo.user_opted_in)}/>;
  }

  function setSyncMode(dev: ChannelMapping, mode: DeviceSyncMode) {
    if (syncMode(dev) === mode) return;
    if (!desktop) { preview({...dev, sync_mode: mode}); return; }
    void persist('set_device_override', {key: channelKey(dev), override: {sync_mode: mode}});
  }
  const [wizardTarget, setWizardTarget] = useState<ChannelMapping | null>(null);
  const [calibratingLeds, setCalibratingLeds] = useState<number | null>(null);

  const [pawnIo, setPawnIo] = useState<PawnIoStatus>({
    user_opted_in: false,
    driver_installed: false,
    state: 'unavailable',
    detail: 'Checking PawnIO service…',
    winget_command: 'winget install --id namazso.PawnIO --exact',
    official_url: 'https://github.com/namazso/PawnIO.Setup/releases/latest',
  });
  const [pawnModules, setPawnModules] = useState<{
    ready: boolean;
    dir: string;
    missing: string[];
  } | null>(null);
  const [pawnModulesBusy, setPawnModulesBusy] = useState(false);
  const [conflicts, setConflicts] = useState<ConflictItem[]>(desktop ? [] : [
    {
      id: 'gigabyte_gcc',
      display_name: 'Gigabyte Control Center (GCC)',
      matched_process: 'gcc.exe',
      severity: 'medium_hid_override',
      note: 'May also control your motherboard lighting.',
    },
    {
      id: 'msi_center',
      display_name: 'MSI Center / Mystic Light',
      matched_process: 'ledkeeper2.exe',
      severity: 'high_smbus_risk',
      note: 'May also control your graphics card lighting.',
    },
  ]);

  useEffect(() => {
    if (!desktop || tab !== 'hardware' || !config) return;
    let active = true;
    let timer: number;
    async function refresh() {
      try {
        const [status, modules] = await Promise.all([
          invoke<PawnIoStatus>('get_pawnio_status'),
          invoke<{ ready: boolean; dir: string; missing: string[] }>('get_pawnio_modules'),
        ]);
        if (active) {
          setPawnIo(status);
          setPawnModules(modules);
          void invoke<string[]>('ram_diagnostics').then(v=>{if(active)setRamDiag(v)}).catch(()=>{});
        }
      } catch (e) {
        if (active) setError(String(e));
      } finally {
        if (active) timer = window.setTimeout(refresh, 5000);
      }
    }
    void refresh();
    return () => { active = false; window.clearTimeout(timer); };
  }, [desktop, tab, config]);

  const editingGlobals = React.useRef(false);
  const globalsTimer = React.useRef<number | undefined>(undefined);

  function applyConfig(next: HaloConfig) {
    setConfig(next);
    setEffect(next.active_effect.kind==='static_color'?'solid_color':next.active_effect.kind);

    if(editingGlobals.current)return;
    setGlobals(g => {
      const brightness = next.brightness ?? g.brightness;
      const speed = next.speed ?? g.speed;
      const primary = next.primary_color ?? g.primary;
      const secondary = next.secondary_color ?? g.secondary;
      const same =
        brightness === g.brightness &&
        speed === g.speed &&
        primary.r === g.primary.r &&
        primary.g === g.primary.g &&
        primary.b === g.primary.b &&
        secondary.r === g.secondary.r &&
        secondary.g === g.secondary.g &&
        secondary.b === g.secondary.b;
      return same ? g : { brightness, speed, primary, secondary };
    });
    setPawnIo(prev => ({ ...prev, user_opted_in: next.pawnio_opt_in }));
  }

  useEffect(() => {
    if (!desktop) return;
    let active = true;
    setConfig(null);
    setError('');
    async function load() {
      try {
        const [next, found, channels] = await Promise.all([
          invoke<HaloConfig>('load_config'),
          invoke<DetectedConflict[]>('get_conflicts'),
          readChannels(),
        ]);
        const status = await invoke<PawnIoStatus>('get_pawnio_status', { optedIn: next.pawnio_opt_in });
        if (!active) return;
        applyConfig(next);
        setDevices(channels);
        setLightsOn(await invoke<boolean>('lights_on'));
        if(!next.onboarding_completed) setSetup(true);
        setPawnIo(status);
        refreshTray();
        setConflicts(found.map(item => ({ ...item.rule, matched_process: item.matched_process, policy: ({pause_and_take_over:'pause',yield_device:'yield',ignore:'ignore'} as const)[next.conflict_policies?.[item.rule.id] as 'pause_and_take_over'|'yield_device'|'ignore'] })));
      } catch (err) {
        if (active) setError(String(err));
      }
    }
    void load();
    void tauriInvoke<boolean>('is_admin').then(setAdmin).catch(()=>setAdmin(false));
    void tauriInvoke<boolean>('get_autostart')
      .then(setAutostart)
      .catch(() => {});
    return () => { active = false; };
  }, [desktop, reload]);

  const mutations=React.useRef(Promise.resolve(true));
  const generation=React.useRef(0);
  const pendingPaint=React.useRef(new Map<string,number>());
  const channelsDirty=React.useRef(false);
  function persist(command:string,args:Record<string,unknown>){
    const id=++generation.current;
    const override=args.override as {effect_override?:Effect;sync_mode?:DeviceSyncMode}|undefined;
    const paint=override?.effect_override?.kind==='custom_leds';
    const key=String(args.key);
    if(paint)pendingPaint.current.set(key,id);
    else pendingPaint.current.clear();
    if((command!=='set_device_override'||override?.sync_mode)&&command!=='set_globals')channelsDirty.current=true;
    const next=mutations.current.then(async()=>{
      // Collapse only adjacent brush frames, never a reset or a different setting.
      const newer=pendingPaint.current.get(key);
      if(paint&&newer&&newer>id)return true;
      if(!config)return false;
      if(!paint)setBusy(true);
      setError('');
      try{
        const updated=await invoke<HaloConfig>(command,args);
        if(id!==generation.current)return true;
        const channels=channelsDirty.current?await readChannels():null;
        if(id!==generation.current)return true;
        applyConfig(updated);
        if(channels){
          channelsDirty.current=false;
          setDevices(channels.map(ch=>drag.current&&channelKey(ch)===channelKey(drag.current.dev)?drag.current.next:ch));
        }
        return true;
      }catch(err){
        setError(String(err));
        if(paint&&id===generation.current) {
          const stored=await invoke<HaloConfig>('load_config').catch(()=>null);
          if(stored&&id===generation.current)applyConfig(stored);
        }
        return false;
      }finally{
        if(!paint)setBusy(false);
      }
    });
    mutations.current=next;
    return next;
  }

  useEffect(() => {
    if (!desktop || !editingGlobals.current) return;
    window.clearTimeout(globalsTimer.current);
    globalsTimer.current = window.setTimeout(() => {
      editingGlobals.current=false;
      void persist('set_globals', {
        brightness: globals.brightness,
        speed: globals.speed,
        primary: globals.primary,
        secondary: globals.secondary,
      });
    }, 130);
    return () => window.clearTimeout(globalsTimer.current);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [globals, desktop]);

  async function applyProfile(name: string) {
    if (!desktop) return;
    if (await persist('apply_profile', { name })) refreshTray();
  }

  async function saveProfile() {
    if (!desktop || !profileName.trim()) return;
    const profile: SceneProfile = {
      name: profileName.trim(),
      effect: scene,
      brightness: globals.brightness,
      speed: globals.speed,
      primary_color: globals.primary,
      secondary_color: globals.secondary,
    };
    if (await persist('save_profile', { profile })) { setProfileName(''); refreshTray(); }
  }

  async function deleteActiveProfile() {
    if (!desktop || !config?.active_profile) return;
    if (await persist('delete_profile', { name: config.active_profile })) refreshTray();
  }

  useEffect(() => {
    const splashTimer = setTimeout(() => setShowSplash(false), 450);
    return () => clearTimeout(splashTimer);
  }, []);

  useEffect(() => {
    document.documentElement.classList.toggle('dark', dark); localStorage.setItem('theme',dark?'dark':'light');
  }, [dark]);

  async function identify(channel: ChannelMapping) {
    setSelectedKey(channelKey(channel));
    try {
      if (desktop) await invoke('start_identify', { deviceId: channel.device_id, channelIndex: channel.channel_index });
      setWizardTarget(channel);
    } catch (err) { setError(String(err)); }
  }

  async function closeWizard() {
    try { if (desktop) await invoke('stop_identify'); }
    catch (err) { setError(String(err)); }
    setCalibratingLeds(null);
    setWizardTarget(null);
  }

  function calibrate(count: number | null) {
    setCalibratingLeds(count);
    if (desktop && count !== null && wizardTarget) {
      void invoke('set_calibrate_led_count', { deviceId: wizardTarget.device_id,
        channelIndex: wizardTarget.channel_index, count }).catch(err => setError(String(err)));
    }
  }

  const [lightsOn,setLightsOn]=useState(true);
  const [snap,setSnap]=useState(false);
  const [setup,setSetup]=useState(false);
  const [layoutStart]=useState(INITIAL_DEVICES);
  const spotlightQueue=React.useRef(Promise.resolve());
  const clearTimer=React.useRef<number>();
  const spotKey=React.useRef('');
  const countTimer=React.useRef<number>();
  function queueSpot(action:()=>Promise<unknown>){
    if(!desktop)return;
    spotlightQueue.current=spotlightQueue.current.then(action).then(()=>{}).catch(e=>setError(String(e)));
  }
  function spotlight(d?:ChannelMapping){
    clearTimeout(clearTimer.current);clearTimeout(countTimer.current);
    spotKey.current=d?channelKey(d):'';
    queueSpot(()=>d?invoke('identify_channel',{channel_id:channelKey(d)}):invoke('stop_identify'));
  }
  function liveCount(d:ChannelMapping,n:number){
    if(spotKey.current!==channelKey(d))spotlight(d);
    const send=()=>queueSpot(()=>invoke('set_calibrate_led_count',{deviceId:d.device_id,channelIndex:d.channel_index,count:n}));
    if(setup)send();
    else {
      clearTimeout(countTimer.current);
      countTimer.current=window.setTimeout(send,45);
    }
    if(!setup){clearTimeout(clearTimer.current);clearTimer.current=window.setTimeout(()=>spotlight(),1800)}
  }
  const [installStep,setInstallStep]=useState('');
  async function configureRam(enable:boolean){
    if(!desktop) return true;
    if(!enable) {
      setError('');
      return !config?.pawnio_opt_in || persist('set_pawnio_opt_in',{enabled:false});
    }
    try {
      setInstallStep('Enabling hardware control…');
      if(!await persist('set_pawnio_opt_in',{enabled:true}))return false;
      let status=await invoke<PawnIoStatus>('get_pawnio_status');
      if(status.state==='not_installed'){
        setInstallStep('Waiting for the PawnIO installer. Approve the Windows prompt.');
        await invoke('install_pawnio');
        for(let i=0;i<90 && ['not_installed','service_stopped','registered'].includes(status.state);i++){
          await new Promise(resolve=>window.setTimeout(resolve,1500));
          status=await invoke<PawnIoStatus>('get_pawnio_status');
        }
      }
      setPawnIo(status);
      if(status.state!=='running')throw new Error(status.detail+' Check the installation or retry from Settings.');
      setInstallStep('Checking signed SMBus modules…');
      await invoke('fetch_pawnio_modules');
      const modules=await invoke<{ready:boolean;dir:string;missing:string[]}>('get_pawnio_modules');
      setPawnModules(modules);
      if(!modules.ready)throw new Error('Missing modules: '+modules.missing.join(', '));
      setInstallStep('Scanning for RGB RAM…');
      return await persist('set_pawnio_opt_in',{enabled:true});
    } catch(err) { setError(String(err));return false; }
    finally {setInstallStep('');}
  }
  function openSetup(){setTab('canvas');setSetup(true)}
  function closeSetup(){spotlight();setSetup(false)}
  async function finishSetup(){
    spotlight();
    await spotlightQueue.current;
    if(!desktop||await persist('complete_onboarding',{})){setSetup(false);setTab('canvas')}
  }
  function hideDevice(d:ChannelMapping,hidden:boolean){
    spotlight();
    if(desktop)void persist('set_device_hidden',{channel_id:channelKey(d),hidden});
    else preview({...d,hidden});
  }
  function resetDefaults(d:ChannelMapping){
    spotlight();
    if(desktop) void persist('reset_device_defaults',{channel_id:channelKey(d)});
    else {
      setDemoOverrides(prev=>{const next={...prev};delete next[channelKey(d)];return next});
      preview(INITIAL_DEVICES.find(i=>channelKey(i)===channelKey(d))??d);
    }
  }
  async function resetAll(){
    window.clearTimeout(globalsTimer.current);
    editingGlobals.current=false;
    spotlight();
    await spotlightQueue.current;
    if(await persist('reset_all_defaults',{rerun_setup:rerunSetup})){
      setSelectedKey('');setOverlay(null);setProfileName('');
      setTab('canvas');setSetup(rerunSetup);setReload(n=>n+1);
    }
    resetDialog.current?.close();
  }
  function resetLayout(){
    if(desktop)void persist('reset_layout',{});
    else setDevices(prev=>prev.map((d,i)=>({...d,position:layoutStart[i].position,scale:1,rotation_deg:0})));
  }
  async function togglePower(){
    try{setLightsOn(desktop?await invoke<boolean>('toggle'):!lightsOn)}catch(e){setError(String(e))}
  }
  useEffect(()=>{
    if(!desktop)return;
    const unsubscribe=listen<HaloConfig|boolean>('lighting-changed',({payload})=>{
      if(typeof payload==='boolean')setLightsOn(payload);else applyConfig(payload);
    });
    return ()=>{void unsubscribe.then(stop=>stop());};
  },[desktop]);
  const panel={
    devices:visible,selected,config:desktop?config:{...config,device_overrides:demoOverrides} as HaloConfig,busy,resetDefaults,save:saveTransform,mode:setSyncMode,spotlight,
    select:(d:ChannelMapping)=>setSelectedKey(channelKey(d)),
    identify:(d:ChannelMapping)=>{spotlight();void spotlightQueue.current.then(()=>identify(d))},
    hide:(d:ChannelMapping)=>hideDevice(d,true),calibrate:liveCount,
    override:overrideDevice
  };

  if (showSplash) {
    return (
      <main className="min-h-screen w-full diffusion-bg-light flex flex-col items-center justify-between py-14 px-6">
        <div className="h-6" />
        <section className="flex items-center gap-4">
          <HaloEmblem size={46} />
          <h1
            className="font-display text-4xl font-light text-light-on-surface lowercase"
            style={{ letterSpacing: '0.08em' }}
          >
            halo<span className="font-extralight text-light-outline mx-[0.05em]">-</span>iro
          </h1>
        </section>
        <footer className="flex flex-col items-center gap-3">
          <div className="w-8 h-0.5 rounded-full bg-light-outline-variant" />
          <p className="text-xs text-light-on-surface-variant">light, diffused</p>
        </footer>
      </main>
    );
  }

  return (
    <div
      className={`min-h-screen w-full transition-colors ${
        dark ? 'diffusion-bg-dark text-dark-on-surface' : 'diffusion-bg-light text-light-on-surface'
      }`}
    >
      {/* Header */}
      <header className="hi-header px-5 py-3 flex items-center justify-between border-b border-light-outline-variant/30 dark:border-dark-outline-variant/40 backdrop-blur-md">
        <div className="flex items-center gap-3">
          <HaloEmblem size={30} />
          <span
            className="font-display text-xl font-light lowercase"
            style={{ letterSpacing: '0.08em' }}
          >
            halo<span className="font-extralight opacity-60 mx-[0.04em]">-</span>iro
          </span>
          <span className="ml-2 text-[11px] font-mono px-2 py-0.5 rounded-full bg-misty-lavender/70 dark:bg-dark-surface-container-high text-light-primary dark:text-dark-primary">
            {desktop ? 'Version 0.1' : 'Version 0.1 · Preview'}
          </span>
        </div>

        <nav className="flex items-center gap-1.5">
          {[
            { id: 'canvas', label: '2D Canvas', icon: Sparkles },
            { id: 'conflicts', label: `Conflicts (${conflicts.length})`, icon: ShieldAlert },
            { id: 'hardware', label: 'Settings', icon: Cpu },
            { id: 'about', label: 'About', icon: Info },
          ].map(({ id, label, icon: Icon }) => (
            <button
              key={id}
              onClick={() => setTab(id as typeof tab)}
              className={`inline-flex items-center gap-1.5 px-3.5 py-1.5 rounded-full text-xs font-medium transition ${
                tab === id
                  ? 'bg-light-primary text-white dark:bg-dark-primary dark:text-dark-on-primary'
                  : 'hover:bg-black/5 dark:hover:bg-white/10'
              }`}
            >
              <Icon className="w-3.5 h-3.5" />
              {label}
            </button>
          ))}
          <button type="button" className="hi-power" aria-pressed={lightsOn} onClick={togglePower} title="Master lights · Ctrl+Alt+L"><span/>{lightsOn?'Lights on':'Lights off'}</button>
          <button
            onClick={() => setDark((d) => !d)}
            className="ml-2 p-2 rounded-full hover:bg-black/5 dark:hover:bg-white/10"
            title="Toggle Light / Dark Theme"
          >
            {dark ? <Sun className="w-4 h-4" /> : <Moon className="w-4 h-4" />}
          </button>
        </nav>
      </header>

      <main className="max-w-6xl mx-auto p-6">
        {desktop && admin===false && <aside role="status" className="frosted-panel rounded-xl p-4 mb-4 text-sm">
          Running in standard mode. Administrator access is needed for DDR4/DDR5 RAM and PawnIO hardware control — keyboards, mice, and USB ARGB headers still work without it.
          <button type="button" className="ml-2 underline font-semibold" onClick={()=>void restartAdmin()}>Restart as Administrator</button>
        </aside>}
        {lamps.length>0 && <aside className="frosted-panel p-3 rounded-lg text-sm">Windows Dynamic Lighting controls access to {lamps.join(', ')}. <button className="underline" onClick={()=>void invoke('open_lighting_settings').catch(e=>setError(String(e)))}>Open lighting settings</button></aside>}
        {error && <div role="alert" className="frosted-panel mb-4 rounded-lg p-3 text-sm">
          {error} <button className="underline" onClick={() => { setWizardTarget(null); setReload(n => n + 1); }}>Reload</button>
        </div>}
        {desktop && !config && !error && <p role="status">Loading settings and hardware status…</p>}
        {tab === 'canvas' && (
          <div className="grid grid-cols-1 lg:grid-cols-3 gap-6">
            {/* 2D Spatial Canvas */}
            <section className="lg:col-span-2 frosted-panel rounded-xl border border-white/75 dark:border-dark-outline-variant/50 p-5 flex flex-col gap-4">
              <div className="space-y-3">
                <div>
                  <h2 className="font-display text-lg font-normal">Spatial Light Canvas</h2>
                  {devices.some(d=>d.device_id.startsWith('virtual::'))&&<p className="hi-note">Virtual preview · No supported physical devices connected</p>}
                  <p className="text-xs text-light-on-surface-variant dark:text-dark-on-surface-variant">
                    Drag to position. Double-click to edit, or right-click for actions.
                  </p>
                </div>
                <div className="flex flex-wrap items-center gap-1.5">
                  {(
                    [
                      ['pastel_diffusion', 'Pastel Diffusion'],
                      ['rainbow_cycle', 'Generic RGB'],
                      ['spectrum_wave', 'Spectrum Wave'],
                      ['breathing_halo', 'Breathing Halo'],
                      ['solid_color', 'Solid Color'],
                      ['aurora_drift', 'Aurora Drift'],
                      ['warm_candle', 'Warm Candle'],
                      ['ambient_screen', 'Ambient Screen'],
                    ] as [EffectKind, string][]
                  ).map(([id, label]) => (
                    <button
                      key={id}
                      disabled={desktop && (!config || busy)}
                      onClick={() => {
                        const spec=effects[id];
                        changeScene(spec.kind==='breathing_halo'?{...spec,primary:globals.primary,secondary:globals.secondary}:spec);
                      }}
                      className={`px-2.5 py-1 rounded-full text-[11px] font-medium border transition ${
                        effect === id
                          ? 'border-light-primary bg-misty-lavender/80 dark:bg-dark-primary/25 dark:border-dark-primary'
                          : 'border-light-outline-variant/40 dark:border-dark-outline-variant/50'
                      }`}
                    >
                      {label}
                    </button>
                  ))}
                </div>
              </div>

              <div className="flex flex-wrap items-center gap-x-4 gap-y-2 rounded-lg border border-light-outline-variant/40 dark:border-dark-outline-variant/50 bg-white/45 dark:bg-black/20 px-3 py-2">
                <label className="flex items-center gap-2 text-[11px] font-medium">
                  Brightness
                  <input
                    type="range"
                    min={0.05}
                    max={1}
                    step={0.05}
                    value={globals.brightness}
                    disabled={desktop && (!config || busy)}
                    onChange={e => {editingGlobals.current=true;setGlobals(g => ({ ...g, brightness: Number(e.target.value) }))}}
                    className="w-24 accent-light-primary"
                  />
                  <span className="font-mono w-9 text-right">{Math.round(globals.brightness * 100)}%</span>
                </label>
                <label className="flex items-center gap-2 text-[11px] font-medium">
                  Speed
                  <input
                    type="range"
                    min={0.1}
                    max={3}
                    step={0.05}
                    value={globals.speed}
                    disabled={desktop && (!config || busy)}
                    onChange={e => {editingGlobals.current=true;setGlobals(g => ({ ...g, speed: Number(e.target.value) }))}}
                    className="w-24 accent-light-primary"
                  />
                  <span className="font-mono w-9 text-right">{globals.speed.toFixed(2)}&times;</span>
                </label>
                <label className="flex items-center gap-1.5 text-[11px] font-medium">
                  Primary
                  <input
                    type="color"
                    value={rgbToHex(globals.primary)}
                    disabled={desktop && (!config || busy)}
                    onChange={e => {editingGlobals.current=true;setGlobals(g => ({ ...g, primary: hexToRgb(e.target.value) }))}}
                    className="h-6 w-8 rounded border border-light-outline-variant/40 bg-transparent"
                  />
                </label>
                <label className="flex items-center gap-1.5 text-[11px] font-medium">
                  Secondary
                  <input
                    type="color"
                    value={rgbToHex(globals.secondary)}
                    disabled={desktop && (!config || busy)}
                    onChange={e => {editingGlobals.current=true;setGlobals(g => ({ ...g, secondary: hexToRgb(e.target.value) }))}}
                    className="h-6 w-8 rounded border border-light-outline-variant/40 bg-transparent"
                  />
                </label>
              </div>

              {scene.kind==='spectrum_wave'&&<div className="flex flex-wrap items-center gap-4 text-xs">
                <label>Angle <select disabled={busy} value={scene.angle_deg} onChange={e=>changeScene({...scene,angle_deg:Number(e.target.value)})}>
                  {[0,30,45,60,90,135].map(a=><option key={a} value={a}>{a}°</option>)}</select></label>
                <label>Density <select disabled={busy} value={scene.density??1} onChange={e=>changeScene({...scene,density:Number(e.target.value)})}>
                  {[.25,.5,1,1.5,2,3,4].map(a=><option key={a} value={a}>{a}×</option>)}</select></label>
                <label><input type="checkbox" disabled={busy} checked={scene.reverse??false} onChange={e=>changeScene({...scene,reverse:e.target.checked})}/> Reverse</label>
              </div>}
              {scene.kind==='breathing_halo'&&<label className="text-xs"><input type="checkbox" disabled={busy} checked={scene.dual_color??false} onChange={e=>changeScene({...scene,dual_color:e.target.checked,primary:globals.primary,secondary:globals.secondary})}/> Alternate primary and secondary</label>}
              {/* Scene Profiles: dedicated section instead of slider-bar chips */}
              <section className="rounded-lg border border-light-outline-variant/40 dark:border-dark-outline-variant/50 bg-white/45 dark:bg-black/20 px-3 py-2.5">
                <div className="flex items-center justify-between gap-2">
                  <h3 className="text-[11px] font-semibold uppercase tracking-wide opacity-70">Scene Profiles</h3>
                  <span className="text-[10px] font-mono opacity-60">
                    {config?.active_profile ? `active: ${config.active_profile}` : 'no active profile'}
                  </span>
                </div>
                <div className="mt-2 flex flex-wrap items-center gap-1.5">
                  {(config?.profiles ?? []).length === 0 && (
                    <span className="text-[11px] opacity-60">No saved profiles yet.</span>
                  )}
                  {(config?.profiles ?? []).map(profile => (
                    <button
                      key={profile.name}
                      disabled={busy}
                      onClick={() => void applyProfile(profile.name)}
                      title="Apply scene profile"
                      className={`px-2.5 py-1 rounded-full text-[11px] font-medium border transition ${
                        config?.active_profile === profile.name
                          ? 'border-light-primary bg-misty-lavender/80 dark:bg-dark-primary/25 dark:border-dark-primary'
                          : 'border-light-outline-variant/40 dark:border-dark-outline-variant/50'
                      }`}
                    >
                      {profile.name}
                    </button>
                  ))}
                  {config?.active_profile && (
                    <button
                      disabled={busy}
                      onClick={() => void deleteActiveProfile()}
                      title={`Delete profile "${config.active_profile}"`}
                      className="px-2 py-1 rounded-full text-[11px] border border-red-400/50 text-red-600 dark:text-red-300 disabled:opacity-40"
                    >
                      Delete active
                    </button>
                  )}
                </div>
                <form
                  className="mt-2 flex items-center gap-1.5"
                  onSubmit={e => { e.preventDefault(); void saveProfile(); }}
                >
                  <input
                    value={profileName}
                    onChange={e => setProfileName(e.target.value)}
                    placeholder="New profile name"
                    aria-label="New profile name"
                    disabled={!desktop}
                    className="flex-1 min-w-32 rounded-md border border-light-outline-variant/40 dark:border-dark-outline-variant/50 bg-transparent px-2 py-1 text-[11px]"
                  />
                  <button
                    disabled={!desktop || busy || !profileName.trim()}
                    className="px-2.5 py-1 rounded-full text-[11px] font-medium bg-misty-lavender/80 dark:bg-dark-surface-container-high disabled:opacity-40"
                  >
                    Save current as profile
                  </button>
                </form>
              </section>

              <div className="hi-toolbar">
                <label><input type="checkbox" checked={snap} onChange={e=>setSnap(e.target.checked)}/> Snap to Grid</label>
                <button className="hi-action" onClick={resetLayout}>Reset Layout</button>
                <button className="hi-action" onClick={openSetup}>Setup Wizard</button>
              </div>
              <div className="hi-canvas" style={{height:Math.max(360,Math.ceil(visible.length/3)*150)}}>
                {!visible.length && <div className="hi-placeholder">No visible devices. Restore a channel in Settings or run setup.</div>}
                {visible.map(dev=>{
                  const key=channelKey(dev);
                  const isStatic=syncMode(dev)==='static_only';
                  const active=selected && channelKey(selected)===key;
                  const clamp=(v:number)=>Math.min(1,Math.max(0,snap?Math.round(v*20)/20:v));
                  return <button className="hi-node" key={key} aria-pressed={!!active} title={label(dev)}
                    style={{left:'clamp(86px,'+dev.position.x*100+'%,calc(100% - 86px))',top:'clamp(64px,'+dev.position.y*100+'%,calc(100% - 64px))'}}
                    onClick={()=>setSelectedKey(key)}
                    onDoubleClick={()=>openStudio(dev)}
                    onContextMenu={e=>{e.preventDefault();setSelectedKey(key);drag.current=null;
                      setOverlay({kind:'menu',key,x:e.clientX,y:e.clientY})}}
                    onPointerDown={e=>{if(e.button!==0)return;setSelectedKey(key);e.currentTarget.setPointerCapture(e.pointerId);
                      drag.current={dev,x:e.clientX,y:e.clientY,origin:e.currentTarget.parentElement!.getBoundingClientRect(),next:dev,moved:false}}}
                    onPointerMove={e=>{const s=drag.current;if(!s||!e.currentTarget.hasPointerCapture(e.pointerId))return;
                      const dx=e.clientX-s.x,dy=e.clientY-s.y;if(!s.moved&&Math.hypot(dx,dy)<4)return;
                      s.moved=true;s.next={...s.dev,position:{x:clamp(s.dev.position.x+dx/s.origin.width),y:clamp(s.dev.position.y+dy/s.origin.height)}};const node=e.currentTarget;
                      node.style.left='clamp(86px,'+s.next.position.x*100+'%,calc(100% - 86px))';
                      node.style.top='clamp(64px,'+s.next.position.y*100+'%,calc(100% - 64px))'}}
                    onPointerUp={e=>{
                      const s=drag.current;drag.current=null;
                      if(s?.moved){saveTransform(s.next);tapped.current.at=0}
                      else if(s&&e.pointerType==='touch'){
                        const at=performance.now();
                        if(tapped.current.key===key&&at-tapped.current.at<360){openStudio(dev);tapped.current.at=0}
                        else tapped.current={key,at};
                      }
                    }}
                    onPointerCancel={e=>{
                      e.currentTarget.style.left='clamp(86px,'+dev.position.x*100+'%,calc(100% - 86px))';
                      e.currentTarget.style.top='clamp(64px,'+dev.position.y*100+'%,calc(100% - 64px))';
                      drag.current=null}}>
                    <span className="flex items-center gap-1.5 min-w-0"><DeviceIcon device={dev}/><span className="truncate">{label(dev)}</span></span>
                    <span className="flex items-center gap-2 text-[10px] opacity-75">
                      {dev.led_count} LEDs {dev.mirrored_copies>1?' × '+dev.mirrored_copies:''}
                      {isStatic&&<span className="hi-badge">Static</span>}
                    </span>
                    {diagram(dev)}
                  </button>
                })}
              </div>
            </section>
            <Inspector {...panel}/>
          </div>
        )}

        {tab === 'conflicts' && (
          <section className="frosted-panel rounded-xl border border-white/75 dark:border-dark-outline-variant/50 p-6 space-y-4">
            <div>
              <h2 className="font-display text-xl font-light">Smart Conflict Guard</h2>
              <p className="text-xs text-light-on-surface-variant dark:text-dark-on-surface-variant">
                Choose how halo-iro handles competing OEM lighting services without breaking your fan curves or mouse DPI.
              </p>
            </div>
            <div className="space-y-3">
              {desktop && config && conflicts.length === 0 && <p className="text-sm">No matching RGB processes detected.</p>}
              {conflicts.map((item) => (
                <div
                  key={item.id}
                  className="rounded-lg p-4 border border-light-outline-variant/40 dark:border-dark-outline-variant/50 bg-white/60 dark:bg-dark-surface-container flex flex-col md:flex-row md:items-center justify-between gap-4"
                >
                  <div className="space-y-1">
                    <div className="text-sm font-medium">{item.display_name}</div>
                    <div className="text-xs font-mono opacity-70">Process: {item.matched_process}</div>
                    <div className="text-xs opacity-80">{item.note}</div>
                    {desktop && <select aria-label="Device to yield or reclaim" value={pairs[item.id]??''} onChange={e=>setPairs({...pairs,[item.id]:e.target.value})}><option value="">Select USB device</option>{[...new Map(hid.map(d=>[d.vendor_hex.slice(2)+':'+d.product_hex.slice(2),d])).entries()].map(([pair,d])=><option key={pair} value={pair}>{d.product_name||'USB device'} · {pair}</option>)}</select>}
                  </div>
                  <div className="flex items-center gap-2 shrink-0">
                    {(
                      [
                        ['pause', 'Pause & Take Over'],
                        ['yield', 'Yield Device'],
                        ['ignore', 'Ignore'],
                      ] as const
                    ).map(([policy, label]) => (
                      <button
                        key={policy}
                        disabled={busy || (desktop && policy==='yield' && !pairs[item.id])}
                        onClick={async () => {
                          if(desktop && !(await persist('conflict_policy',{id:item.id,policy:{pause:'pause_and_take_over',yield:'yield_device',ignore:'ignore'}[policy],pair:pairs[item.id]||null})))return;
                          setConflicts(prev=>prev.map(c=>c.id===item.id?{...c,policy}:c));
                        }}
                        className={`px-3 py-1.5 rounded-lg text-xs font-medium border transition ${
                          item.policy === policy
                            ? 'bg-light-primary text-white border-light-primary dark:bg-dark-primary dark:text-dark-on-primary'
                            : 'border-light-outline-variant/50 dark:border-dark-outline-variant'
                        }`}
                      >
                        {label}
                      </button>
                    ))}
                  </div>
                </div>
              ))}
            </div>
          </section>
        )}

        {tab === 'about' && <About desktop={desktop} />}
        {tab === 'hardware' && (
          <section className="frosted-panel rounded-xl border border-white/75 dark:border-dark-outline-variant/50 p-6 space-y-5 max-w-3xl">
            <div className="space-y-1">
              <h2 className="font-display text-xl font-light">Hardware and PawnIO</h2>
              <p className="text-xs text-light-on-surface-variant dark:text-dark-on-surface-variant">
                Supported USB devices and graphics cards work without PawnIO. Enable it here if you want to control compatible DDR4 or DDR5 memory.
              </p>
            </div>

            <section className="space-y-3">
              <div className="flex flex-wrap gap-2">
                <button className="hi-action" onClick={openSetup}>Run Setup Wizard</button>
                {desktop && <button className="hi-action" disabled={busy||!config}
                  onClick={()=>{setRerunSetup(false);resetDialog.current?.showModal()}}>Reset all settings</button>}
              </div>
              <p className="hi-note">Ctrl+Alt+L toggles lighting. Ctrl+Alt+P cycles saved profiles while halo-iro is in the tray.</p>
              <h3 className="font-medium text-sm">Hidden Devices</h3>
              {!devices.some(d=>d.hidden)&&<p className="hi-note">No hidden devices.</p>}
              {devices.filter(d=>d.hidden).map(d=><div className="flex justify-between items-center text-sm gap-2" key={channelKey(d)}><DeviceIcon device={d}/><span className="flex-1 truncate">{label(d)}</span>
                <button className="hi-action" onClick={()=>hideDevice(d,false)}>Restore</button></div>)}
            </section>
            {desktop && config && <div className="flex flex-wrap items-center gap-3">
              <span role="status" className="rounded-full border border-light-outline-variant/50 bg-white/60 px-3 py-1 text-sm dark:border-dark-outline-variant dark:bg-dark-surface-container">{pawnIo.detail}</span>
              {pawnIo.user_opted_in && pawnIo.state === 'not_installed' && <button type="button" className="rounded-lg bg-light-primary px-4 py-2 text-sm font-medium text-white shadow-sm hover:opacity-90 focus-visible:outline focus-visible:outline-2 dark:bg-dark-primary dark:text-dark-on-primary" onClick={() => void invoke('install_pawnio').catch(e => setError(String(e)))}>Install PawnIO with winget</button>}
            </div>}
            {desktop && config && (
              <div className="flex flex-wrap items-center gap-3 text-sm">
                <span role="status" className={`rounded-full px-3 py-1 text-xs font-medium ${pawnIo.driver_installed ? 'bg-emerald-100 text-emerald-800 dark:bg-emerald-900/40 dark:text-emerald-200' : 'bg-red-100 text-red-800 dark:bg-red-900/40 dark:text-red-200'}`}>
                  Driver: {pawnIo.driver_installed ? 'Installed' : 'Missing'}
                </span>
                <span role="status" className={`rounded-full px-3 py-1 text-xs font-medium ${pawnModules === null ? 'bg-light-outline-variant/40 dark:bg-dark-outline-variant/40' : pawnModules.ready ? 'bg-emerald-100 text-emerald-800 dark:bg-emerald-900/40 dark:text-emerald-200' : 'bg-amber-100 text-amber-800 dark:bg-amber-900/40 dark:text-amber-200'}`}>
                  SMBus Modules: {pawnModules === null ? 'Checking…' : pawnModules.ready ? 'Ready' : `Missing (${pawnModules.missing.join(', ')})`}
                </span>
                {pawnModules !== null && !pawnModules.ready && (
                  <button type="button" className="rounded-lg bg-light-primary px-4 py-2 text-sm font-medium text-white shadow-sm hover:opacity-90 focus-visible:outline focus-visible:outline-2 disabled:opacity-50 dark:bg-dark-primary dark:text-dark-on-primary"
                    disabled={pawnModulesBusy || busy}
                    onClick={() => { setPawnModulesBusy(true); void invoke('fetch_pawnio_modules').then(() => { const m = invoke<{ ready: boolean; dir: string; missing: string[] }>('get_pawnio_modules'); void m.then(mm => { if (mm.ready) setPawnModules(mm); }); return m; }).catch(e => setError(String(e))).finally(() => setPawnModulesBusy(false)); }}>
                    {pawnModulesBusy ? 'Downloading modules…' : 'Download official signed modules'}
                  </button>
                )}
                {pawnModules !== null && (
                  <span className="text-xs text-light-on-surface-variant dark:text-dark-on-surface-variant">Module search dir: {pawnModules.dir}</span>
                )}
              </div>
            )}
            {desktop && config && <label className="flex items-start gap-3 p-4 cursor-pointer frosted-panel rounded-xl">
              <input type="checkbox" checked={config.keep_hardware_animating_on_quit??true} disabled={busy}
                onChange={e=>void persist('set_keep_hardware_animating_on_quit',{enabled:e.target.checked})}/>
              <span className="text-sm">Keep hardware animating on quit
                <small className="block">When you quit from the tray, supported devices switch to their own rainbow or breathing effect. Painted colors and Static Only devices stay still.</small>
              </span>
            </label>}
            {desktop && config && <label className="flex items-start gap-3 p-4 cursor-pointer frosted-panel rounded-xl">
              <input type="checkbox" checked={config.prompt_admin_on_launch} disabled={busy} onChange={e=>void persist('set_prompt_admin',{enabled:e.target.checked})}/>
              <span className="text-sm">Ask for Administrator access at launch
                <small className="block">Needed for RGB RAM. Minimized startup always skips the prompt.</small>
              </span>
            </label>}
            {desktop && (
              <label className="flex items-start gap-3 rounded-lg border border-light-outline-variant/40 dark:border-dark-outline-variant/50 bg-white/55 dark:bg-dark-surface-container p-4 cursor-pointer">
                <input
                  type="checkbox"
                  checked={autostart}
                  disabled={busy}
                  onChange={e => {
                    const enabled = e.target.checked;
                    setAutostart(enabled);
                    tauriInvoke('set_autostart', { enabled }).catch(err => {
                      setAutostart(!enabled);
                      setError(String(err));
                    });
                  }}
                  className="mt-0.5 accent-light-primary"
                />
                <div>
                  <div className="text-sm font-medium flex items-center gap-2">
                    Start with Windows
                    {autostart && <CheckCircle2 className="w-3.5 h-3.5 text-emerald-600" />}
                  </div>
                  <p className="text-xs text-light-on-surface-variant dark:text-dark-on-surface-variant">
                    Launches halo-iro minimized to the system tray at sign-in (HKCU Run key, no admin required).
                  </p>
                </div>
              </label>
            )}
            {desktop && <details className="frosted-panel p-3 rounded-lg"><summary>Unsupported &amp; Skipped Devices</summary>
              {ramDiag.length>0 && <div className="mt-3 text-xs">RAM detection<ul>{ramDiag.map(line=><li key={line}>{line}</li>)}</ul></div>}
              {gpuDiag.length>0 && <div className="mt-2 space-y-1">
                <div className="text-xs font-medium opacity-80">NVAPI GPU Probe Log</div>
                <ul>{gpuDiag.map((line,i)=><li key={i} className="text-xs font-mono opacity-80">{line}</li>)}</ul>
              </div>}
              <ul>{hid.filter(h=>!devices.some(d=>{
                if(d.device_id.startsWith('virtual::'))return false;
                const pair=h.vendor_hex.slice(2)+'-'+h.product_hex.slice(2);
                return d.device_id.toLowerCase().includes(h.path.toLowerCase()) ||
                  (pair==='352d-2383'&&d.device_id==='drunkdeer-a75')||
                  (pair==='048d-5711'&&d.device_id==='gigabyte-ite-5711')||d.device_id==='board-'+pair
              })).map(h=><li key={h.path} className="text-xs">{h.product_name || h.known_lighting_family || 'HID collection'}{h.is_webhid_peripheral?' (WebHID · Static Only recommended)':''} · {h.vendor_hex}:{h.product_hex} · MI {h.interface_number} · {h.usage_page.toString(16)}:{h.usage.toString(16)}</li>)}</ul>
              <button className="underline" onClick={()=>void invoke<string>('export_report').then(setExportPath).catch(e=>setError(String(e)))}>Export hardware-report.json</button>
              {exportPath && <p role="status">Saved to {exportPath}</p>}</details>}
            <label className="flex items-start gap-3 p-4 rounded-xl border border-light-outline-variant/50 dark:border-dark-outline-variant bg-white/60 dark:bg-dark-surface-container cursor-pointer">
              <input
                type="checkbox"
                checked={pawnIo.user_opted_in}
                disabled={desktop && (!config || busy)}
                onChange={(e) => {
                  const enabled = e.target.checked;
                  if (desktop) void persist('set_pawnio_opt_in', { enabled });
                  else setPawnIo(prev => ({ ...prev, user_opted_in: enabled }));
                }}
                className="mt-1 rounded accent-light-primary"
              />
              <div className="space-y-1">
                <div className="text-sm font-medium flex items-center gap-2">
                  Enable RAM lighting with PawnIO
                  {pawnIo.user_opted_in && (
                    <span className="inline-flex items-center gap-1 text-[11px] font-mono text-emerald-700 dark:text-emerald-300">
                      <CheckCircle2 className="w-3.5 h-3.5" /> Enabled
                    </span>
                  )}
                </div>
                <p className="text-xs opacity-80">
                  Requires administrator access. The app uses signed modules and shares the hardware lock with compatible monitoring tools.
                </p>
              </div>
            </label>
          </section>
        )}
      </main>

      <dialog ref={resetDialog} className="hi-dialog" style={{maxWidth:460}} aria-labelledby="reset-heading"
        onCancel={e=>{if(busy)e.preventDefault()}}>
        <h2 id="reset-heading" className="font-display text-xl">Reset all settings?</h2>
        <p className="text-sm leading-relaxed my-4">This removes custom profiles, schedules, device settings and layouts. All devices will be visible again. RAM access will be turned off. This cannot be undone.</p>
        <label className="flex gap-2 items-center text-sm">
          <input type="checkbox" checked={rerunSetup} disabled={busy} onChange={e=>setRerunSetup(e.target.checked)}/>
          Run the setup wizard again
        </label>
        <div className="flex justify-end gap-3 mt-6">
          <button className="hi-action" disabled={busy} onClick={()=>resetDialog.current?.close()}>Cancel</button>
          <button className="hi-action text-rose-700" disabled={busy} onClick={()=>void resetAll()}>Reset all settings</button>
        </div>
      </dialog>
      {editing && overlay && (overlay.kind==='menu'?
        <CardMenu p={panel} d={editing} x={overlay.x} y={overlay.y} close={()=>setOverlay(null)}
          open={rename=>openStudio(editing,rename)} reset={()=>resetDevice(editing)}/>:
        <DeviceStudio key={overlay.key} d={editing} p={panel} rename={overlay.kind==='rename'} error={error} close={()=>setOverlay(null)}>
          {diagram(editing,true)}
        </DeviceStudio>)}
      {setup && <SetupWizard offerRam={desktop&&!config?.pawnio_opt_in} admin={admin===true} restart={restartAdmin} installStep={installStep} configureRam={configureRam} panel={panel} close={closeSetup} finish={()=>void finishSetup()} error={error}/>}
      {wizardTarget && (
        <IdentifyWizardModal
          target={wizardTarget}
          onClose={() => void closeWizard()}
          onCalibratePreview={calibrate}
          onSave={async (updated) => {
            if (desktop) {
              const original = { scale: 1, rotation_deg: 0, ...updated };
              if (await persist('update_channel_mapping', {
                mapping: { ...original, sync_mode: config?.mappings[channelKey(updated)]?.sync_mode, nickname: updated.nickname, template: updated.template,
                  led_count: updated.led_count, led_count_calibrated: updated.resizable || false, mirrored_copies: updated.mirrored_copies },
              })) await closeWizard();
              return;
            }
            setDevices((prev) =>
              prev.map((d) =>
                d.device_id === updated.device_id && d.channel_index === updated.channel_index
                  ? updated
                  : d
              )
            );
            setWizardTarget(null);
          }}
        />
      )}
    </div>
  );
}
export default App;
