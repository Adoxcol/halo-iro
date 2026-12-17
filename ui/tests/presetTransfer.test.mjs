import test from 'node:test';
import assert from 'node:assert/strict';
import {profileLink,parseTransfer,validateProfile,validateAltered} from '../src/transfer.ts';
import {PRESET_CATALOG,presetPreviewStyle,removeDeletedPreset} from '../src/presets.ts';
import {sample} from '../src/effects.ts';
const neon=PRESET_CATALOG.find(p=>p.name==='Neon Shift');
test('share link round trips Unicode names and exact customized colors',()=>{
 const profile={...neon,name:'Neon — 森',effect:{...neon.effect,palette:[{r:255,g:0,b:0},{r:0,g:255,b:0}]}};
 assert.deepEqual(parseTransfer(profileLink(profile)),{format:'halo-iro-profile-v1',profile});
 assert.deepEqual(validateProfile(profile),profile);
});
test('altered imports only accept catalog keys and matching names',()=>{
 const profile={...neon,effect:{...neon.effect,palette:[{r:255,g:0,b:0},{r:0,g:255,b:0}]}};
 assert.deepEqual(validateAltered({'Neon Shift':profile}),{'Neon Shift':profile});
 assert.throws(()=>validateAltered({'not a default':profile}));
 assert.throws(()=>validateProfile({...profile,brightness:2}));
});
test('two-color Neon range changes over time and never leaks the original blue or violet',()=>{
 const effect={...neon.effect,brightness:1,palette:[{r:255,g:0,b:0},{r:0,g:255,b:0}]};
 const globals={brightness:1,speed:1,primary:neon.primary_color,secondary:neon.secondary_color};
 const samples=Array.from({length:10},(_,i)=>sample(.3,.4,effect,i,globals));
 assert.ok(samples.every(c=>c.b===0));assert.ok(samples.some(c=>c.r!==samples[0].r));
 assert.notDeepEqual(sample(.3,.4,neon.effect,0,globals),samples[0]);
});
test('deleting a pinned default removes its pin and marks it restorable',()=>{
 const next=removeDeletedPreset(['Neon Shift'],[],'Neon Shift','builtin');
 assert.deepEqual(next.pins,[]);assert.deepEqual(next.deletedBuiltins,['Neon Shift']);
});
test('native animated preset palettes preserve the effect kind and stay within channel range',()=>{
 const kinds=['halo_iro','halo_iro_v2','rainbow_cycle','pastel_diffusion','spectrum_wave','warm_candle','neon_shift','plasma_flow','fire_ember','digital_rain'];
 const globals={brightness:1,speed:1,primary:{r:255,g:0,b:0},secondary:{r:0,g:255,b:0}};
 for(const kind of kinds){
  const p=PRESET_CATALOG.find(p=>p.effect.kind===kind);
  const e={...p.effect,palette:[globals.primary,globals.secondary]};
  const colors=Array.from({length:20},(_,i)=>sample(.3,.4,e,i/2,globals));
  assert.ok(colors.every(c=>c.b===0),kind+' leaked built-in palette');
  assert.ok(colors.some(c=>c.r!==colors[0].r),kind+' stopped animating');
 }
});

import {effectPalette,setPaletteColor} from '../src/effectPalette.ts';
test('all built-in presets expose every editable stop and persist the edited effect',()=>{
 const white={r:255,g:255,b:255};
 for(const p of PRESET_CATALOG){
  const before=effectPalette(p);
  assert.ok(before.length>=1,p.name);
  const changed=setPaletteColor(p,before.length-1,white);
  assert.deepEqual(effectPalette(changed).at(-1),white,p.name);
  assert.equal(changed.effect.kind,p.effect.kind);
  assert.deepEqual(validateProfile(changed),changed);
  assert.notEqual(presetPreviewStyle(changed,'builtin').background,presetPreviewStyle(p,'builtin').background,p.name);
 }
 assert.equal(effectPalette(PRESET_CATALOG.find(p=>p.name==='Halo Iro')).length,4);
 assert.equal(effectPalette(neon).length,3);
 assert.equal(effectPalette(PRESET_CATALOG.find(p=>p.name==='RGB')).length,6);
});
test('multiple color stops affect actual animation and screen tint preserves input brightness',()=>{
 const colors=[{r:255,g:0,b:0},{r:0,g:255,b:0},{r:0,g:0,b:255}];
 const globals={brightness:1,speed:1,primary:colors[0],secondary:colors[1]};
 const e={kind:'rainbow_cycle',speed:1,palette:colors};
 assert.deepEqual(sample(0,0,e,0,globals),colors[0]);
 assert.deepEqual(sample(1/3,0,e,0,globals),colors[1]);
 assert.deepEqual(sample(2/3,0,e,0,globals),colors[2]);
 const black=Array(144).fill({r:0,g:0,b:0});
 const capture={kind:'ambient_screen',speed:1,brightness:1,palette:colors};
 assert.deepEqual(sample(.5,.5,capture,0,globals,undefined,black),black[0]);
});
test('painted preset palette replaces only LEDs matching the selected original color',()=>{
 const red={r:255,g:0,b:0}, blue={r:0,g:0,b:255}, green={r:0,g:255,b:0};
 const p={effect:{kind:'custom_leds',per_led_colors:[red,blue,red]},primary_color:red,secondary_color:blue};
 const q=setPaletteColor(p,0,green);
 assert.deepEqual(q.effect.per_led_colors,[green,blue,green]);
});

import {independentEffect,matchBuiltin} from '../src/effectPalette.ts';
test('independent Screen Glow keeps its capture until a tint is edited',()=>{
 const screen=PRESET_CATALOG.find(p=>p.name==='Screen Glow');
 assert.equal(independentEffect(screen).palette,undefined);
 const tinted=setPaletteColor(screen,0,{r:6,g:8,b:10});
 assert.deepEqual(independentEffect(tinted).palette,effectPalette(tinted));
 assert.equal(matchBuiltin(tinted,PRESET_CATALOG,[]),null);
});
test('recover the correct altered preset on startup without selecting a removed default',()=>{
 const original=PRESET_CATALOG.find(p=>p.name==='Night Dim');
 const edited=setPaletteColor(original,0,{r:99,g:22,b:41});
 const list=PRESET_CATALOG.map(p=>p===original?edited:p);
 assert.equal(matchBuiltin(edited,list,[]),'Night Dim');
 assert.equal(matchBuiltin(edited,list,['Night Dim']),null);
 assert.equal(matchBuiltin(neon,list,[]),'Neon Shift');
});
