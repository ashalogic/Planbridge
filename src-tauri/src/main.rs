#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod auth;
mod gateway;

use auth::{Result, Saved, Vault};
use serde::Serialize;
use std::{sync::{Arc, atomic::{AtomicBool, Ordering}}, time::Duration};
use tauri::{Manager, PhysicalPosition, WindowEvent, menu::{Menu, MenuItem}, tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent}};
use tokio::{sync::Mutex, task::JoinHandle};
const BASE_URL: &str = "http://127.0.0.1:8787/v1";

pub struct Core {
    pub client: reqwest::Client,
    pub saved: Mutex<Saved>,
    vault: Vault,
    pending: AtomicBool,
    gateway: Mutex<Option<JoinHandle<()>>>,
    error: Mutex<Option<String>>,
}
impl Core {
    fn new(path: std::path::PathBuf) -> Result<Self> {
        let (vault,saved)=Vault::open(path)?;
        let client=reqwest::Client::builder().connect_timeout(Duration::from_secs(15)).timeout(Duration::from_secs(240))
            .redirect(reqwest::redirect::Policy::none()).build().map_err(|_| "Cannot initialize secure HTTP client.")?;
        Ok(Self{client,saved:Mutex::new(saved),vault,pending:AtomicBool::new(false),gateway:Mutex::new(None),error:Mutex::new(None)})
    }
    pub async fn access_token(&self) -> Result<String> {
        let mut saved=self.saved.lock().await;
        let session=saved.session.as_ref().filter(|s|s.authorized()).ok_or("Connect a ChatGPT account first.")?;
        if session.expires_at <= auth::now()+60 {
            let session=auth::refresh(&self.client,session).await?;
            let mut next=saved.clone();
            next.session=Some(session);
            // Do not continue with stale rotating refresh tokens when persistence fails.
            if let Err(e)=self.vault.save(&next) {
                *saved=next;
                return Err(e);
            }
            *saved=next;
        }
        let session=saved.session.as_ref().filter(|s|s.authorized()).ok_or("Plan authorization is no longer available. Sign in again.")?;
        Ok(session.access_token.clone())
    }
    async fn start(self: &Arc<Self>) -> Result<()> {
        if !self.saved.lock().await.session.as_ref().is_some_and(|s|s.authorized()) { return Err("ChatGPT plan usage is not authorized.".into()); }
        let mut guard=self.gateway.lock().await;
        if guard.as_ref().is_some_and(|t|!t.is_finished()) { return Ok(()); }
        let listener=tokio::net::TcpListener::bind("127.0.0.1:8787").await.map_err(|_| "Port 8787 is unavailable. Stop the other local service.")?;
        let router=gateway::router(self.clone());
        *guard=Some(tokio::spawn(async move { let _=axum::serve(listener,router).await; }));
        *self.error.lock().await=None;
        Ok(())
    }
    async fn stop(&self) {
        if let Some(task)=self.gateway.lock().await.take(){task.abort();}
    }
}

#[derive(Serialize)]
struct Status {
    connected: bool, running: bool, pending: bool,
    account: String, local_key: String, base_url: &'static str, error: Option<String>,
}
#[tauri::command]
async fn status(core: tauri::State<'_,Arc<Core>>) -> Result<Status> {
    let saved=core.saved.lock().await;
    let connected=saved.session.as_ref().is_some_and(|s|s.authorized());
    let account=saved.session.as_ref().map(|s|s.email.clone()).unwrap_or_default();
    let local_key=if connected {saved.local_key.clone()}else{String::new()};
    drop(saved);
    Ok(Status {connected,account,local_key,base_url:BASE_URL,pending:core.pending.load(Ordering::SeqCst),
        running:core.gateway.lock().await.as_ref().is_some_and(|t|!t.is_finished()),error:core.error.lock().await.clone()})
}
#[tauri::command]
async fn sign_in(core: tauri::State<'_,Arc<Core>>) -> Result<()> {
    let core=core.inner().clone();
    if core.pending.swap(true,Ordering::SeqCst) { return Err("Sign-in is already in progress.".into()); }
    *core.error.lock().await=None;
    tauri::async_runtime::spawn(async move {
        let snapshot=core.saved.lock().await.clone();
        let result=async {
            let session=auth::sign_in(&core.client,&snapshot).await?;
            {
                let mut saved=core.saved.lock().await;
                let mut next=saved.clone();next.session=Some(session);
                core.vault.save(&next)?;*saved=next;
            }
            if !core.saved.lock().await.session.as_ref().is_some_and(|s|s.authorized()) { return Err("ChatGPT plan usage was not authorized. Continue again and approve plan use.".into()); }
            core.start().await?;
            Ok::<(),String>(())
        }.await;
        if let Err(e)=result { *core.error.lock().await=Some(e); }
        core.pending.store(false,Ordering::SeqCst);
    });
    Ok(())
}
#[tauri::command]
async fn sign_out(core: tauri::State<'_,Arc<Core>>) -> Result<()> {
    if core.pending.load(Ordering::SeqCst) { return Err("Wait for the current sign-in attempt.".into()); }
    core.stop().await;
    let mut saved=core.saved.lock().await;
    let revoked=if let Some(s)=saved.session.as_ref(){auth::revoke(&core.client,s).await}else{Ok(())};
    let mut next=saved.clone();
    if let Some(s)=next.session.as_mut(){s.access_token.clear();s.refresh_token=None;s.id_token=None;s.scope.clear();s.expires_at=0;}
    next.local_key=format!("pb_{}",auth::random_string(32));
    core.vault.save(&next)?;
    *saved=next;
    *core.error.lock().await=None;
    revoked.map_err(|_| "Signed out locally. Remote revocation was not confirmed; disconnect in ChatGPT settings.".into())
}
#[tauri::command]
async fn rotate_key(core: tauri::State<'_,Arc<Core>>) -> Result<()> {
    let mut saved=core.saved.lock().await;
    let mut next=saved.clone(); next.local_key=format!("pb_{}",auth::random_string(32));
    core.vault.save(&next)?;*saved=next; Ok(())
}
#[tauri::command]
async fn start_gateway(core: tauri::State<'_,Arc<Core>>) -> Result<()> { core.inner().start().await }
#[tauri::command]
async fn stop_gateway(core: tauri::State<'_,Arc<Core>>) -> Result<()> {core.stop().await;Ok(())}
#[tauri::command]
async fn copy_value(core: tauri::State<'_,Arc<Core>>,kind:String)->Result<()> {
    let saved=core.saved.lock().await;
    let value=match kind.as_str(){"base-url"=>BASE_URL.to_owned(),"api-key" if saved.session.as_ref().is_some_and(|s|s.authorized())=>saved.local_key.clone(),_=>return Err("Nothing to copy.".into())};
    arboard::Clipboard::new().and_then(|mut c|c.set_text(value)).map_err(|_|"Clipboard unavailable.".into())
}
#[tauri::command]
fn hide_panel(app:tauri::AppHandle)->Result<()> { app.get_webview_window("main").ok_or("Panel unavailable.")?.hide().map_err(|_|"Cannot hide panel.".into()) }
#[tauri::command]
fn open_usage() -> Result<()> {
    webbrowser::open("https://chatgpt.com/settings/usage")
        .map_err(|_| String::from("Cannot open usage settings."))
}

fn show_panel(app: &tauri::AppHandle, point: Option<(f64,f64)>) {
    if let Some(window)=app.get_webview_window("main") {
        if let Some((px,py))=point {
            if let (Ok(size),Ok(monitors))=(window.outer_size(),window.available_monitors()) {
                let w=size.width as i32;let h=size.height as i32;
                if let Some(monitor)=monitors.iter().find(|m|{
                    let p=m.position();let s=m.size();
                    px>=p.x as f64 && px<(p.x+s.width as i32) as f64 && py>=p.y as f64 && py<(p.y+s.height as i32) as f64
                }) {
                    let p=monitor.position();let s=monitor.size();
                    let x=(px as i32-w/2).clamp(p.x,(p.x+s.width as i32-w).max(p.x));
                    let y=if py as i32-p.y < s.height as i32/2 {py as i32+18} else {py as i32-h-18};
                    let y=y.clamp(p.y,(p.y+s.height as i32-h).max(p.y));
                    let _=window.set_position(PhysicalPosition::new(x,y));
                }
            }
        }
        let _=window.show();let _=window.set_focus();
    }
}
#[tauri::command]
async fn check_update(app: tauri::AppHandle) -> Result<Option<String>> {
    use tauri_plugin_updater::UpdaterExt;
    let updater = app.updater_builder()
        .timeout(std::time::Duration::from_secs(20))
        .build().map_err(|_| "Update configuration unavailable.")?;
    let update = updater.check().await.map_err(|_| "Cannot check releases. Try again later.")?;
    Ok(update.map(|release| release.version))
}

#[tauri::command]
async fn install_update(app: tauri::AppHandle, version: String) -> Result<()> {
    use tauri_plugin_updater::UpdaterExt;
    let updater = app.updater().map_err(|_| "Update configuration unavailable.")?;
    let release = updater.check().await
        .map_err(|_| "Cannot reach GitHub Releases.")?
        .filter(|release| release.version == version)
        .ok_or("Release changed. Check again.")?;
    release.download_and_install(|_, _| {}, || {}).await
        .map_err(|_| "Update failed. Check your connection and installation permissions.")?;
    app.restart()
}

fn main(){
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app,_,_|show_panel(app,None)))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app|{
            #[cfg(target_os="macos")]
            {let _=app.set_activation_policy(tauri::ActivationPolicy::Accessory);}
            let path=app.path().app_data_dir()?;
            let core=Arc::new(Core::new(path).map_err(std::io::Error::other)?);
            app.manage(core.clone());
            let open=MenuItem::with_id(app,"open","Open PlanBridge",true,None::<&str>)?;
            let quit=MenuItem::with_id(app,"quit","Quit PlanBridge",true,None::<&str>)?;
            let menu=Menu::with_items(app,&[&open,&quit])?;
            let tray=tauri::image::Image::from_bytes(include_bytes!("../icons/tray.png"))?;
            TrayIconBuilder::with_id("planbridge")
                .tooltip("PlanBridge")
                .icon_templated(tray)
                .menu(&menu).show_menu_on_left_click(cfg!(target_os="linux"))
                .on_menu_event(|app,event| match event.id.as_ref() {"open"=>show_panel(app,None),"quit"=>app.exit(0),_=>{}})
                .on_tray_icon_event(|tray,event|{
                    if let TrayIconEvent::Click{button:MouseButton::Left,button_state:MouseButtonState::Up,position,..}=event {
                        show_panel(tray.app_handle(),Some((position.x,position.y)));
                    }
                }).build(app)?;
            let handle=app.handle().clone();
            tauri::async_runtime::spawn(async move {
                if core.saved.lock().await.session.as_ref().is_some_and(|s|s.authorized()) {
                    if let Err(e)=core.start().await{*core.error.lock().await=Some(e);}
                }
            });
            show_panel(&handle,None);
            Ok(())
        })
        .on_window_event(|window,event| {
            if window.label()!="main"{return;}
            match event {
                WindowEvent::CloseRequested{api,..}=>{ api.prevent_close();let _=window.hide(); }
                WindowEvent::Focused(false)=>{let _=window.hide();}
                _=>{}
            }
        })
        .invoke_handler(tauri::generate_handler![status,sign_in,sign_out,rotate_key,start_gateway,stop_gateway,copy_value,hide_panel,open_usage,check_update,install_update])
        .run(tauri::generate_context!())
        .expect("PlanBridge failed to launch; check the OS credential vault and system dependencies.");
}
