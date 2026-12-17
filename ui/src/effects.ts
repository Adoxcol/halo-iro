import type {Color, Effect} from './settings';
import type {ChannelMapping} from './types';
export type Globals={primary:Color;secondary:Color;speed:number;brightness:number};
const clamp=(v:number)=>Number.isFinite(v)?Math.max(0,Math.min(1,v)):0;
function gradeAmbient(c:Color,mode?:string):Color {
  if(mode==='vivid'){
    const max=Math.max(c.r,c.g,c.b),min=Math.min(c.r,c.g,c.b),mean=(c.r+c.g+c.b)/3;
    const boost=max>min?1.32:1;
    return rgb(mean+(c.r-mean)*boost,mean+(c.g-mean)*boost,mean+(c.b-mean)*boost);
  }
  if(mode==='cinema')return rgb(c.r*1.04,c.g*0.98,c.b*0.88);
  return c;
}
const rgb=(r:number,g:number,b:number)=>({r:Math.round(r),g:Math.round(g),b:Math.round(b)});
export const scale=(c:Color,f:number)=>rgb(c.r*clamp(f),c.g*clamp(f),c.b*clamp(f));
export const mix=(a:Color,b:Color,f:number)=>rgb(a.r+(b.r-a.r)*clamp(f),a.g+(b.g-a.g)*clamp(f),a.b+(b.b-a.b)*clamp(f));
const {sin,cos,atan2,PI}=Math;
function paletteLine(p:Color[],phase:number):Color {
 const pos=clamp(phase)*(p.length-1),i=Math.floor(pos);
 return mix(p[i],p[Math.min(i+1,p.length-1)],pos-i);
}
function paletteCycle(p:Color[],phase:number):Color {
 if(p.length===2)return paletteLine(p,.5-.5*cos(phase*2*PI));
 const pos=(((phase%1)+1)%1)*p.length,i=Math.min(p.length-1,Math.floor(pos));
 return mix(p[i],p[(i+1)%p.length],pos-i);
}
function tintAmbient(c:Color,p:Color[]|undefined):Color {
 return p?.length?scale(paletteLine(p,(.2126*c.r+.7152*c.g+.0722*c.b)/255),Math.max(c.r,c.g,c.b)/255):c;
}

export function usesColorControls(e:Effect):{primary:boolean;secondary:boolean;speed:boolean}{
  switch(e.kind){
    case 'pastel_diffusion':
    case 'aurora_drift':
    case 'starlight':
    case 'color_shift':
      return {primary:true,secondary:true,speed:true};
    case 'breathing_halo':
      return {primary:true,secondary:Boolean(e.dual_color),speed:true};
    case 'solid_color':
    case 'static_color':
      return {primary:true,secondary:false,speed:false};
    case 'music':
      return {primary:e.color_style==='primary_secondary',secondary:e.color_style==='primary_secondary',speed:false};
    case 'custom_leds':
      return {primary:false,secondary:false,speed:(e.animation==='breathing'||e.animation==='cycle')};
    default:
      return {primary:false,secondary:false,speed:true};
  }
}

export function sampleCustomLeds(
  dev: Pick<ChannelMapping, 'led_count' | 'category' | 'template'>,
  positions: {x:number;y:number}[],
  spec: Extract<Effect, {kind:'custom_leds'}>,
  seconds: number,
  g: Globals,
  bands?: number[],
): Color[] {
  const count = Math.max(0, dev.led_count);
  if (count === 0) return [];
  const raw = spec.per_led_colors ?? [];
  const anim = spec.animation ?? 'static';
  const base: Color[] = !raw.length
    ? Array.from({length: count}, () => g.primary)
    : (raw.length >= count || anim === 'static')
      ? Array.from({length: count}, (_, i) => raw[i] ?? {r:0,g:0,b:0})
      : Array.from({length: count}, (_, i) => {
          const frac = (i / Math.max(1, count - 1)) * (raw.length - 1);
          const i0 = Math.min(raw.length - 1, Math.floor(frac));
          const i1 = Math.min(raw.length - 1, i0 + 1);
          return mix(raw[i0], raw[i1], frac - Math.floor(frac));
        });

  if (anim === 'static') return base;
  const speed = Math.min(3, Math.max(0.1, spec.speed ?? 1));
  const rateSec = seconds * g.speed;

  if (anim === 'breathing') {
    const p = ((rateSec * speed) % 22 + 22) % 22 * 2 * PI / 11;
    const wave = 0.5 - 0.5 * cos(p);
    const floor = 0.08 ** 2.2;
    const gain = (floor + (1 - floor) * wave ** 1.8) ** (1 / 2.2);
    return base.map(c => scale(c, gain));
  }

  if (anim === 'music_reactive') {
    const sens = Math.min(3, Math.max(0.1, spec.sensitivity ?? 1));
    const idle = 0.22 - 0.08 * cos(rateSec * 2 * PI / 7);
    return base.map((c, i) => {
      const pt = positions[i] ?? {x: 0.5, y: 0.5};
      const x = clamp(pt.x), y = clamp(pt.y);
      const p = x * 7;
      const bi = Math.min(6, Math.floor(p));
      const energy = !bands ? 0 : bands[bi] + (bands[bi + 1] - bands[bi]) * (p - bi);
      const level = clamp(energy * sens);
      const gain = level * (0.45 + 0.55 * clamp((y + level - 0.72) * 3.5));
      return scale(c, idle + (1 - idle) * gain);
    });
  }

  // Cycle animation
  if (count === 1) return [base[0]];
  const phaseNorm = (((rateSec * speed * 0.45) % 1) + 1) % 1;
  const isRam = dev.category === 'ram' || dev.template === 'ram_stick';
  const isCircularDefault = ['case_fans', 'aio_cooler', 'gpu'].includes(dev.category ?? '')
    || ['case_fan', 'mirrored_fan_hub', 'aio_pump', 'gpu'].includes(dev.template);
  const motion = isRam
    ? 'top_to_bottom'
    : (spec.motion === 'circular' || spec.motion === 'top_to_bottom')
      ? spec.motion
      : (isCircularDefault ? 'circular' : 'top_to_bottom');

  if (isRam) {
    const shift = phaseNorm * count;
    return Array.from({length: count}, (_, i) => {
      const pos = (((i - shift) % count) + count) % count;
      const i0 = Math.floor(pos) % count;
      const i1 = (i0 + 1) % count;
      return mix(base[i0], base[i1], pos - Math.floor(pos));
    });
  }

  if (motion === 'circular') {
    const nativeRing = ['case_fan', 'mirrored_fan_hub', 'aio_pump'].includes(dev.template)
      && positions.length === count;
    let ringOrder: number[];
    if (nativeRing) {
      ringOrder = Array.from({length: count}, (_, i) => i);
    } else {
      const xs = positions.map(p => p.x), ys = positions.map(p => p.y);
      const minX = Math.min(...xs), maxX = Math.max(...xs);
      const minY = Math.min(...ys), maxY = Math.max(...ys);
      const cx = (minX + maxX) * 0.5, cy = (minY + maxY) * 0.5;
      ringOrder = Array.from({length: count}, (_, i) => i);
      if (maxX - minX > 1e-4 && maxY - minY > 1e-4) {
        ringOrder.sort((a, b) => atan2(positions[a].y - cy, positions[a].x - cx) - atan2(positions[b].y - cy, positions[b].x - cx));
      }
    }
    const ringColors = ringOrder.map(idx => base[idx]);
    const shift = phaseNorm * count;
    const out = Array<Color>(count);
    ringOrder.forEach((idx, rank) => {
      const pos = (((rank - shift) % count) + count) % count;
      const i0 = Math.floor(pos) % count;
      const i1 = (i0 + 1) % count;
      out[idx] = mix(ringColors[i0], ringColors[i1], pos - Math.floor(pos));
    });
    return out;
  }

  // top_to_bottom for Fan / GPU / Strip
  const ys = positions.map(p => p.y);
  const minY = Math.min(...ys), maxY = Math.max(...ys);
  const spanY = maxY - minY;
  if (spanY > 1e-4 && positions.length === count) {
    const yOrder = Array.from({length: count}, (_, i) => i).sort((a, b) =>
      (positions[a].y - positions[b].y) || (positions[a].x - positions[b].x)
    );
    const yPalette = yOrder.map(idx => base[idx]);
    return Array.from({length: count}, (_, i) => {
      const v = clamp((positions[i].y - minY) / spanY);
      const u = (((v - phaseNorm) % 1) + 1) % 1;
      const pos = u * count;
      const i0 = Math.floor(pos) % count;
      const i1 = (i0 + 1) % count;
      return mix(yPalette[i0], yPalette[i1], pos - Math.floor(pos));
    });
  }
  const shift = phaseNorm * count;
  return Array.from({length: count}, (_, i) => {
    const pos = (((i - shift) % count) + count) % count;
    const i0 = Math.floor(pos) % count;
    const i1 = (i0 + 1) % count;
    return mix(base[i0], base[i1], pos - Math.floor(pos));
  });
}
function hsv(h:number,s=1,v=1) {
  const hue=((h%1)+1)%1*6;
  const channel=(n:number)=>255*clamp(v)*(1-clamp(s)*clamp(Math.min((n+hue)%6,4-(n+hue)%6)));
  return rgb(channel(5),channel(3),channel(1));
}

// Same seconds, world coordinates, byte quantization and phase as CanvasRenderer.
export function sample(x:number,y:number,e:Effect,seconds:number,g:Globals,bands?:number[],grid?:Color[]|null):Color {
  const t=seconds*g.speed*('speed' in e?(e.speed??1):1);
  const phase=(period:number)=>2*PI*t/period;
  const colors='palette' in e&&e.palette?.length?e.palette:undefined;
  switch(e.kind){
    case 'custom_leds': return e.per_led_colors[0]??rgb(0,0,0);
    case 'rainbow_cycle': return colors?paletteCycle(colors,x+t/12):hsv(x+t/12);
    case 'music': {
      const bass=e.mode==='bass_pulse',p=clamp(x)*7,i=Math.min(6,Math.floor(p));
      const energy=!bands?0:bass?Math.max(bands[0],bands[1]):bands[i]+(bands[i+1]-bands[i])*(p-i);
      const level=clamp(energy*e.sensitivity);
      const idle=.19-.09*cos(phase(7));
      const gain=bass?level:level*(.32+.68*clamp((y+level-.78)*4));
      const color=colors?(e.color_style==='rainbow'?paletteCycle(colors,(x*300+t*12)/360):paletteLine(colors,bass?level:x)):e.color_style==='rainbow'?hsv((x*300+t*12)/360):mix(g.primary,g.secondary,bass?level:x);
      return scale(color,idle+(1-idle)*gain);
    }
    case 'spectrum_wave': {
      const a=e.angle_deg*PI/180;
      const proj=x*cos(a)+y*sin(a);
      const hue=proj*Math.min(4,Math.max(.25,e.density??1))-(e.reverse?-1:1)*t/20;
      return colors?scale(paletteCycle(colors,hue),e.brightness):hsv(hue,e.saturation,e.brightness);
    }
    case 'breathing_halo': {
      const p=(t%22)*2*PI/11;
      const floor=.08**2.2;
      const gain=e.brightness*(floor+(1-floor)*(.5-.5*cos(p))**1.8)**(1/2.2);
      const f=e.dual_color ? .5-.5*sin(p*.5) : 0;
      const value=(k:keyof Color)=>(e.primary[k]*(1-f)+e.secondary[k]*f)*gain;
      return {r:value('r'),g:value('g'),b:value('b')};
    }
    case 'halo_iro': {
      const ease=(s:number)=>{const f=clamp(s);return 0.65*f+0.35*(0.5-0.5*cos(f*PI));};
      const [pink,lavender,blue,yellow]=colors?.length===4?colors:[rgb(255,118,192),rgb(175,122,255),rgb(105,202,255),rgb(255,228,128)];
      const rad=((e.angle_deg??0)*PI)/180;
      const proj=(x-0.5)*cos(rad)+(y-0.5)*sin(rad)+0.5;
      const freq=Math.min(4,Math.max(.25,e.density??1));
      const u=(((proj*freq+t/12)%1)+1)%1;
      if(colors&&colors.length!==4)return scale(paletteCycle(colors,u),e.brightness);
      const c=u<0.31?mix(pink,lavender,ease(u/0.31))
        :u<0.63?mix(lavender,blue,ease((u-0.31)/0.32))
        :u<0.83?mix(blue,yellow,ease((u-0.63)/0.20))
        :mix(yellow,pink,ease((u-0.83)/0.17));
      return scale(c,e.brightness);
    }
    case 'halo_iro_v2': {
      const ease=(s:number)=>{const f=clamp(s);return 0.65*f+0.35*(0.5-0.5*cos(f*PI));};
      const [lavender,pink,warmOrangeYellow]=colors?.length===3?colors:[rgb(182,122,255),rgb(255,84,178),rgb(255,194,72)];
      const rad=((e.angle_deg??0)*PI)/180;
      const proj=(x-0.5)*cos(rad)+(y-0.5)*sin(rad)+0.5;
      const freq=Math.min(4,Math.max(.25,e.density??1));
      const u=(((proj*freq+t/12)%1)+1)%1;
      if(colors&&colors.length!==3)return scale(paletteCycle(colors,u),e.brightness);
      const seg=u*3;
      const c=seg<1?mix(lavender,pink,ease(seg))
        :seg<2?mix(pink,warmOrangeYellow,ease(seg-1))
        :mix(warmOrangeYellow,lavender,ease(seg-2));
      return scale(c,e.brightness);
    }
    case 'pastel_diffusion': {
      const p=phase(25);
      const field=.5+.17*sin(x*4-p)*cos(y*3+p*.6)+.08*sin(y*7+x*3+p*.75);
      if(colors)return scale(colors.length===4?mix(mix(colors[0],colors[1],field),mix(colors[2],colors[3],.5+.5*cos(p+y*4)),.38):paletteLine(colors,field),e.brightness);
      const accent=mix(rgb(220,234,245),rgb(243,226,232),.5+.5*cos(p+y*4));
      return scale(mix(mix(g.primary,g.secondary,field),accent,.38),e.brightness);
    }
    case 'aurora_drift': {
      const p=phase(17);
      const ribbon=x*6+y*4-p+.6*sin(y*5+p*.7);
      const f=.5+.35*sin(ribbon)+.1*cos(y*7+p*.8)+.05*sin(ribbon*2.1+p);return colors?paletteLine(colors,f):mix(g.primary,g.secondary,f);
    }
    case 'warm_candle': {
      const p=phase(15);
      const drift=.5+.5*(sin(x*2.3-p*.9)*.7+sin(p)*.3);
      return scale((colors?paletteLine(colors,drift):mix(rgb(246,194,139),rgb(232,155,114),drift)),.93+.035*sin(p*1.7)+.018*sin(p*3.1+x)+.007*cos(p*5.2+y));
    }
    case 'starlight': {
      const p=phase(14),d=Math.min(4,Math.max(.5,e.density??1));
      const raw=Math.sin(x*13*d)*Math.cos(y*17*d)*43758.5;
      const cell=Math.abs(raw-Math.trunc(raw));
      const pulse=(.5+.5*sin(p*1.3+cell*2*PI))**3;
      const tRaw=x+cell,f=tRaw-Math.trunc(tRaw),tint=colors?paletteLine(colors,f):mix(g.primary,g.secondary,f);
      return scale(tint,(.18+.82*pulse)*e.brightness);
    }
    case 'color_shift': {
      const f=.5-.5*cos(phase(18));return scale(colors?paletteLine(colors,f):mix(g.primary,g.secondary,f),e.brightness);
    }
    case 'ambient_screen':
      if(grid?.length===144){
        const px=clamp(x)*15,py=clamp(y)*8,a=Math.min(14,Math.floor(px)),b=Math.min(7,Math.floor(py));
        const cell=(idx:number)=>grid[idx]??g.primary;
        const row=(i:number)=>mix(cell(i*16+a),cell(i*16+a+1),px-a);
        return scale(tintAmbient(gradeAmbient(mix(row(b),row(b+1),py-b),e.picture_mode),colors),e.brightness);
      }
      {const f=.5+.3*sin(x*2.1+t*.6)+.2*cos(y*1.7-t*.4);return gradeAmbient(colors?paletteLine(colors,f):mix(g.primary,g.secondary,f),e.picture_mode);}
    case 'neon_shift': {
      const ph=phase(10)+(x*.8+y*.5)*2*PI;
      const w=.5+.5*sin(ph),acc=.5+.5*cos(ph*.5+1.1);
      return scale(colors ? (colors.length===3?mix(mix(colors[0],colors[1],w),colors[2],acc*.35):paletteLine(colors,w)) : mix(mix(rgb(0,232,255),rgb(255,42,188),w),rgb(138,64,255),acc*.35),e.brightness);
    }
    case 'plasma_flow': {
      const freq=Math.max(1,Math.min(3,Math.max(.25,e.density??1))*5.2);
      const p=seconds*g.speed*Math.max(.05,e.speed)*1.15;
      const v=(sin(x*freq+p)+cos(y*freq*1.1-p*.8)+sin((x+y)*freq*.75+p*.6))/3;
      const hue=(v*.5+.5)+p*28/360;
      return colors?scale(paletteCycle(colors,hue),e.brightness):hsv(hue,.88,clamp(e.brightness));
    }
    case 'fire_ember': {
      const py=1-clamp(y),p=seconds*g.speed*Math.max(.05,e.speed)*2.4;
      const flk=Math.max(.3,Math.min(1,.68+.2*sin(x*9+p)+.12*cos(y*13-p*1.7)));
      const heat=(.38+.62*py)*flk;
      if(colors&&colors.length!==3)return scale(paletteLine(colors,heat),e.brightness);
      const [deep,orange,gold]=colors?.length===3?colors:[rgb(160,28,4),rgb(255,112,18),rgb(255,205,84)];
      return scale(heat<.6?mix(deep,orange,heat/.6):mix(orange,gold,(heat-.6)/.4),e.brightness);
    }
    case 'digital_rain': {
      const cols=Math.max(4,Math.min(3,Math.max(.4,e.density??1))*10);
      const col=Math.floor(clamp(x)*cols);
      const off=(col*0.371)%1;
      const head=(seconds*g.speed*Math.max(.05,e.speed)*(0.45+off*0.55)+off*3.1)%1;
      const dist=(((head-clamp(y))%1)+1)%1;
      const trail=(1-Math.min(1,dist/0.42))**2.2;
      return scale((colors?paletteLine(colors,trail**3):mix(rgb(18,224,110),rgb(190,255,220),trail**3)),(.1+.9*trail)*e.brightness);
    }
    case 'solid_color': return g.primary;
    case 'static_color': return scale(e.color,e.brightness);
  }
}
