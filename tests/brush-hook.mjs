import fs from 'node:fs';
import path from 'node:path';
import os from 'node:os';
import {createHash} from 'node:crypto';

// 表示を指示した直後はアプリに制御が戻らない。測定と入力試験で
// Cargo の paths を使い、同じ版の描画部品の作業用コピーに通知を足す。
export function brushBuild(root) {
 const version=createHash('sha256').update(fs.readFileSync(new URL(import.meta.url))).digest('hex').slice(0,12);
 const config=path.join(root,'brush-'+version+'.toml');
 const copy=path.join(root,'egui-wgpu-'+version);
 if(fs.existsSync(config)&&fs.existsSync(path.join(copy,'src','winit.rs'))) return ['--config',config];
 const registry=path.join(process.env.CARGO_HOME || path.join(os.homedir(),'.cargo'),'registry','src');
 if(!fs.existsSync(registry)) throw Error('Cargo のソースキャッシュに egui-wgpu 0.38.1 が必要です');
 const source=fs.readdirSync(registry).map(dir=>path.join(registry,dir,'egui-wgpu-0.38.1'))
  .find(dir=>fs.existsSync(path.join(dir,'src','winit.rs')));
 if(!source) throw Error('egui-wgpu 0.38.1 のソースが見つかりません');
 fs.cpSync(source,copy,{recursive:true});
 const file=path.join(copy,'src','winit.rs');
 let code=fs.readFileSync(file,'utf8');
 function inject(anchor,extra){
  if(code.split(anchor).length!==2) throw Error('表示処理の位置を確認してください '+anchor);
  code=code.replace(anchor,anchor+'\n'+extra);
 }
 inject('let output_frame = surface_state.surface.get_current_texture();',`
    if !matches!(&output_frame, wgpu::CurrentSurfaceTexture::Success(_) | wgpu::CurrentSurfaceTexture::Suboptimal(_)) {
        if let Some(f) = self.context.data_mut(|d| d.get_temp::<fn(u8, std::time::Instant, u32)>(egui::Id::unique("brush-present"))) {
            f(if matches!(&output_frame, wgpu::CurrentSurfaceTexture::Occluded) { 2 } else { 3 }, std::time::Instant::now(), 0);
        }
    }`);
 const present='render_state.queue.present(output_frame);';
 code=code.replace(present,`
    if let Some(f) = self.context.data_mut(|d| d.get_temp::<fn(u8, std::time::Instant, u32)>(egui::Id::unique("brush-present"))) {
        f(5, std::time::Instant::now(), 0);
    }
    `+present);
 inject(present,`
    let presented = std::time::Instant::now();
    if let Some(f) = self.context.data_mut(|d| d.get_temp::<fn(u8, std::time::Instant, u32)>(egui::Id::unique("brush-present"))) {
        f(0, presented, 0);
    }
    if let Some(Some(f)) = self.context.data_mut(|d| d.remove_temp::<Option<fn(u8, std::time::Instant, u32)>>(egui::Id::unique("brush-monitor"))) {
        f(1, presented, window.current_monitor().and_then(|m| m.refresh_rate_millihertz()).unwrap_or(0));
    }`);
 inject('render_queue_guard.commands_submitted = true;',`
    if let Some(done) = self.context.data_mut(|d| d.remove_temp::<std::sync::Arc<std::sync::OnceLock<std::time::Instant>>>(egui::Id::unique("brush-done"))) {
        render_state.queue.on_submitted_work_done(move || { let _ = done.set(std::time::Instant::now()); });
    }`);
 fs.writeFileSync(file,code);
 fs.writeFileSync(config,'paths = ['+JSON.stringify(copy)+']\n');
 return ['--config',config];
}
