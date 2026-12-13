import type {Color, Effect} from './settings';
export type Globals={primary:Color;secondary:Color;speed:number;brightness:number};
const clamp=(v:number)=>Math.max(0,Math.min(1,v));
const rgb=(r:number,g:number,b:number)=>({r:Math.round(r),g:Math.round(g),b:Math.round(b)});
export const scale=(c:Color,f:number)=>rgb(c.r*clamp(f),c.g*clamp(f),c.b*clamp(f));
export const mix=(a:Color,b:Color,f:number)=>rgb(a.r+(b.r-a.r)*clamp(f),a.g+(b.g-a.g)*clamp(f),a.b+(b.b-a.b)*clamp(f));
const {sin,cos,PI}=Math;
function hsv(h:number,s=1,v=1) {
  const hue=((h%1)+1)%1*6;
  const channel=(n:number)=>255*clamp(v)*(1-clamp(s)*clamp(Math.min((n+hue)%6,4-(n+hue)%6)));
  return rgb(channel(5),channel(3),channel(1));
}

// Same seconds, world coordinates, byte quantization and phase as CanvasRenderer.
export function sample(x:number,y:number,e:Effect,seconds:number,g:Globals,bands?:number[],grid?:Color[]|null):Color {
  const t=seconds*g.speed*('speed' in e?e.speed:1);
  const phase=(period:number)=>2*PI*t/period;
  switch(e.kind){
    case 'custom_leds': return e.per_led_colors[0]??rgb(0,0,0);
    case 'rainbow_cycle': return hsv(x+t/12);
    case 'music': {
      const bass=e.mode==='bass_pulse',p=clamp(x)*7,i=Math.min(6,Math.floor(p));
      const energy=!bands?0:bass?Math.max(bands[0],bands[1]):bands[i]+(bands[i+1]-bands[i])*(p-i);
      const level=clamp(energy*e.sensitivity);
      const idle=.19-.09*cos(phase(7));
      const gain=bass?level:level*(.32+.68*clamp((y+level-.78)*4));
      const color=e.color_style==='rainbow'?hsv((x*300+t*12)/360):mix(g.primary,g.secondary,bass?level:x);
      return scale(color,idle+(1-idle)*gain);
    }
    case 'spectrum_wave': {
      const a=e.angle_deg*PI/180;
      const proj=x*cos(a)+y*sin(a);
      return hsv(proj*Math.min(4,Math.max(.25,e.density??1))-(e.reverse?-1:1)*t/20,e.saturation,e.brightness);
    }
    case 'breathing_halo': {
      const p=(t%22)*2*PI/11;
      const floor=.08**2.2;
      const gain=e.brightness*(floor+(1-floor)*(.5-.5*cos(p))**1.8)**(1/2.2);
      const f=e.dual_color ? .5-.5*sin(p*.5) : 0;
      const value=(k:keyof Color)=>(e.primary[k]*(1-f)+e.secondary[k]*f)*gain;
      return {r:value('r'),g:value('g'),b:value('b')};
    }
    case 'pastel_diffusion': {
      const p=phase(25);
      const field=.5+.17*sin(x*4-p)*cos(y*3+p*.6)+.08*sin(y*7+x*3+p*.75);
      const accent=mix(rgb(220,234,245),rgb(243,226,232),.5+.5*cos(p+y*4));
      return scale(mix(mix(g.primary,g.secondary,field),accent,.38),e.brightness);
    }
    case 'aurora_drift': {
      const p=phase(17);
      const ribbon=x*6+y*4-p+.6*sin(y*5+p*.7);
      return mix(g.primary,g.secondary,.5+.35*sin(ribbon)+.1*cos(y*7+p*.8)+.05*sin(ribbon*2.1+p));
    }
    case 'warm_candle': {
      const p=phase(15);
      const drift=.5+.5*(sin(x*2.3-p*.9)*.7+sin(p)*.3);
      return scale(mix(rgb(246,194,139),rgb(232,155,114),drift),.93+.035*sin(p*1.7)+.018*sin(p*3.1+x)+.007*cos(p*5.2+y));
    }
    case 'ambient_screen':
      if(grid?.length===144){
        const px=clamp(x)*15,py=clamp(y)*8,a=Math.min(14,Math.floor(px)),b=Math.min(7,Math.floor(py));
        const row=(i:number)=>mix(grid[i*16+a],grid[i*16+a+1],px-a);
        return scale(mix(row(b),row(b+1),py-b),e.brightness);
      }
      return mix(g.primary,g.secondary,.5+.3*sin(x*2.1+t*.6)+.2*cos(y*1.7-t*.4));
    case 'solid_color': return g.primary;
    case 'static_color': return scale(e.color,e.brightness);
  }
}
