import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, existsSync } from 'node:fs';
const html=readFileSync(new URL('../ui/index.html',import.meta.url),'utf8');
const js=readFileSync(new URL('../ui/app.js',import.meta.url),'utf8');
const cfg=JSON.parse(readFileSync(new URL('../src-tauri/tauri.conf.json',import.meta.url),'utf8'));
test('every UI reference exists',()=>{
 for(const match of js.matchAll(/\$\("([^"]+)"\)/g)) assert.ok(html.includes('id="'+match[1]+'"'),match[1]);
});
test('all local assets exist',()=>{
 for(const match of html.matchAll(/(?:src|href)="([^"]+)"/g)) assert.ok(existsSync(new URL('../ui/'+match[1],import.meta.url)),match[1]);
 for(const icon of cfg.bundle.icon) assert.ok(existsSync(new URL('../src-tauri/'+icon,import.meta.url)),icon);
});
test('desktop panel is fixed-size and uses local frontend',()=>{
 const win=cfg.app.windows[0];assert.equal(win.resizable,false);assert.equal(win.width,win.minWidth);assert.equal(win.height,win.maxHeight);assert.equal(cfg.build.frontendDist,'../ui');
 assert.equal(win.decorations,false);
});
test('no UI frameworks or runtime frontend packages',()=>{
 const pkg=JSON.parse(readFileSync(new URL('../package.json',import.meta.url),'utf8'));assert.equal(pkg.dependencies,undefined);
 assert.ok(!html.includes('https://'));
});
