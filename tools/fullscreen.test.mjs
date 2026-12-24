import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import vm from 'node:vm';
import {test} from 'node:test';
const source=readFileSync(new URL('../web/fullscreen.js',import.meta.url),'utf8');
function host({supported=true,reject=false}={}) {
 const elements=new Map(),listeners=new Map(),calls=[];
 const element=()=>({style:{},setAttribute(k,v){this[k]=v;},appendChild(){},addEventListener(k,v){this[k]=v;}});
 const canvas=element();canvas.focus=()=>calls.push('focus');elements.set('glcanvas',canvas);
 const document={head:element(),body:element(),fullscreenElement:null,fullscreenEnabled:supported,
  createElement:()=>{const e=element();Object.defineProperty(e,'id',{set(id){elements.set(id,e);}});return e;},
  getElementById:id=>elements.get(id),addEventListener:(name,callback)=>listeners.set(name,callback)};
 const root=element();document.documentElement=root;
 root.requestFullscreen=options=>{calls.push({target:'html',options});if(reject)return Promise.reject(Error('denied'));document.fullscreenElement=root;listeners.get('fullscreenchange')();return Promise.resolve();};
 document.exitFullscreen=()=>{document.fullscreenElement=null;listeners.get('fullscreenchange')();return Promise.resolve();};
 const window={matchMedia:()=>({matches:true})},imports={env:{}};
 vm.runInNewContext(source,{document,window,navigator:{maxTouchPoints:1},miniquad_add_plugin:p=>p.register_plugin(imports)});
 return{document,window,calls,button:elements.get('cf-fullscreen'),imports};
}
test('engine and one-tap fullscreen target the whole page and track exit',async()=>{
 const h=host();assert.equal(h.button.hidden,false);
 await h.window.creatorFighterFullscreen.set(true);
 assert.equal(h.document.fullscreenElement,h.document.documentElement);
 assert.equal(h.calls[0].target,'html');assert.equal(h.calls[0].options.navigationUI,'hide');
 assert.equal(h.imports.env.sapp_is_fullscreen(),1);assert.equal(h.button['aria-label'],'Exit full screen');
 h.imports.env.sapp_set_fullscreen(0);await new Promise(resolve=>setImmediate(resolve));
 assert.equal(h.imports.env.sapp_is_fullscreen(),0);assert.equal(h.button.disabled,false);
});
test('rejected requests are handled and leave the control usable',async()=>{
 const h=host({reject:true});assert.equal(await h.window.creatorFighterFullscreen.set(true),false);
 assert.equal(h.document.fullscreenElement,null);assert.equal(h.button.disabled,false);
 assert.equal(h.button['aria-label'],'Full screen unavailable');
});
test('unsupported fullscreen is disabled, language and game placement update',()=>{
 const h=host({supported:false});h.window.creatorFighterFullscreen.refresh(false,true,true);
 assert.equal(h.button.disabled,true);assert.equal(h.button['data-fight'],'true');
 assert.equal(h.button['aria-label'],'Volledig scherm niet beschikbaar');
});
