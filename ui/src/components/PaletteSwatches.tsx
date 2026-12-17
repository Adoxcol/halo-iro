import React from 'react';
import {effectPalette,paletteName,type PaletteProfile} from '../effectPalette';
import {hex,rgb} from '../room';
import type {Color} from '../settings';
export function PaletteSwatches({profile,change,disabled=false}:{profile:PaletteProfile;disabled?:boolean;change:(index:number,color:Color)=>void}){
 const colors=effectPalette(profile);
 const caption=paletteName(profile.effect);
 return <div className="effect-palette" role="group" aria-label={caption}>
   <span className="effect-palette-title" title={profile.effect.kind==='ambient_screen'?'Untouched: mirrors the live display. Edit either tint to colorize live screen brightness.':undefined}>{caption}</span>
   <div className="effect-palette-swatches">
    {colors.map((color,index)=><input type="color" disabled={disabled} key={index} value={hex(color)} aria-label={caption+' '+(index+1)+' '+hex(color)} title={'Edit '+hex(color)} onChange={e=>change(index,rgb(e.target.value))}/>)}
   </div>
 </div>
}
