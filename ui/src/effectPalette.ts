import type {Color,Effect,SceneProfile} from './settings.ts';
import {rgb,hex} from './room.ts';

export type PaletteProfile = Pick<SceneProfile,'effect'|'primary_color'|'secondary_color'>;
const from=(...values:string[])=>values.map(rgb);
const rainbow=()=>from('#ff0000','#ffff00','#00ff00','#00ffff','#0000ff','#ff00ff');
const tintedRainbow=(saturation:number)=>rainbow().map(c=>({r:Math.round(255-(255-c.r)*saturation),g:Math.round(255-(255-c.g)*saturation),b:Math.round(255-(255-c.b)*saturation)}));
export function effectPalette(p:PaletteProfile):Color[]{
 const e=p.effect;
 if('palette' in e&&e.palette?.length)return e.palette;
 switch(e.kind){
  case 'solid_color':return [p.primary_color];
  case 'static_color':return [e.color];
  case 'breathing_halo':return e.dual_color?[e.primary,e.secondary]:[e.primary];
  case 'halo_iro':return from('#ff76c0','#af7aff','#69caff','#ffe480');
  case 'halo_iro_v2':return from('#b67aff','#ff54b2','#ffc248');
  case 'rainbow_cycle':return rainbow();
  case 'spectrum_wave':return tintedRainbow(e.saturation);
  case 'plasma_flow':return tintedRainbow(.88);
  case 'pastel_diffusion':return [p.primary_color,p.secondary_color,...from('#dceaf5','#f3e2e8')];
  case 'warm_candle':return from('#f6c28b','#e89b72');
  case 'neon_shift':return from('#00e8ff','#ff2abc','#8a40ff');
  case 'fire_ember':return from('#a01c04','#ff7012','#ffcd54');
  case 'digital_rain':return from('#12e06e','#beffdc');
  case 'music':return e.color_style==='rainbow'?rainbow():[p.primary_color,p.secondary_color];
  case 'custom_leds':return Array.from(new Map((e.per_led_colors.length?e.per_led_colors:[p.primary_color]).map(c=>[hex(c),c])).values());
  default:return [p.primary_color,p.secondary_color];
 }
}
export function paletteName(e:Effect):string {return e.kind==='ambient_screen'?'Screen tint':'Palette'}
export function setPaletteColor<T extends PaletteProfile>(profile:T,index:number,color:Color):T {
 const colors=[...effectPalette(profile)];
 if(index<0||index>=colors.length)return profile;
 const old=colors[index];colors[index]=color;
 let effect:Effect=profile.effect;
 switch(effect.kind){
  case 'solid_color':break;
  case 'static_color':effect={...effect,color};break;
  case 'breathing_halo':effect={...effect,primary:colors[0],secondary:colors[1]??effect.secondary};break;
  case 'custom_leds':effect={...effect,per_led_colors:effect.per_led_colors.length?effect.per_led_colors.map(c=>hex(c)===hex(old)?color:c):[color]};break;
  default:effect={...effect,palette:colors};
 }
 return {...profile,effect,primary_color:colors[0],secondary_color:colors[1]??profile.secondary_color};
}

/** Bind the colors that normally come from globals to an independent tab.
 * Screen Glow must keep sampling the display until the user chooses a tint. */
export function independentEffect(profile: PaletteProfile): Effect {
  const effect = profile.effect;
  switch (effect.kind) {
    case 'solid_color': return {kind:'static_color',color:profile.primary_color,brightness:1};
    case 'aurora_drift':
    case 'starlight':
    case 'color_shift':
    case 'pastel_diffusion':
    case 'music':
      return effect.palette?.length ? effect : {...effect,palette:effectPalette(profile)};
    default: return effect;
  }
}

export function matchBuiltin(active: PaletteProfile, catalog: SceneProfile[], deleted: string[], preferred?: string | null) {
  const colors = effectPalette(active).map(hex).join(',');
  const matches = catalog.filter(p => !deleted.includes(p.name) &&
    p.effect.kind === active.effect.kind && effectPalette(p).map(hex).join(',') === colors &&
    (p.effect.kind !== 'ambient_screen' || Boolean(p.effect.palette?.length) ===
      Boolean('palette' in active.effect && active.effect.palette?.length)));
  return matches.find(p => p.name === preferred)?.name ?? (matches.length === 1 ? matches[0].name : null);
}
