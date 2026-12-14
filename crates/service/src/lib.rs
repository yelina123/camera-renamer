//! PPT 插件用到的本地服务。
//!
//! 一个进程里同时开两扇门：
//! * `https://127.0.0.1:8766` —— 插件页面（静态文件）+ 导入 API，与页面同源，不碰混合内容限制
//! * `http://127.0.0.1:8765`  —— 同一套 API 的明文克隆，方便 curl / 命令行 / 调试
//!
//! 导入是「会话式」的：幻灯片一张张传、边传边转 JPEG，最后一次性写进卡里。
//! `POST /api/sessions` → `POST /api/sessions/{id}/slides` × N → `POST /api/sessions/{id}/commit`

pub mod cert;

use std::collections::HashMap;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine as _;
use serde_json::{json, Value};
use tiny_http::{Header, Method, Request, Response, Server, SslConfig, StatusCode};

use ccr_core::camera::{free_space, is_writable, scan_cameras, CameraInfo};
use ccr_core::importer::{copy_into, Conflict};
use ccr_core::naming::{Rule, IMAGE_EXTS};

const TASKPANE_HTML: &str = include_str!("../../../addin/taskpane.html");
const TASKPANE_JS: &str = include_str!("../../../addin/taskpane.js");
const TASKPANE_CSS: &str = include_str!("../../../addin/taskpane.css");
const MANIFEST_TEMPLATE: &str = include_str!("../../../addin/manifest.xml");
const INDEX_HTML: &str = include_str!("../../../addin/index.html");
const OFFICE_JS: &[u8] = include_bytes!("../../../addin/office.js");
const PPT_WIN32_1601_JS: &[u8] = include_bytes!("../../../addin/powerpoint-win32-16.01.js");
const PPT_WIN32_1600_JS: &[u8] = include_bytes!("../../../addin/powerpoint-win32-16.00.js");
const ICON_32: &[u8] = include_bytes!("../../../addin/assets/icon-32.png");
const ICON_80: &[u8] = include_bytes!("../../../addin/assets/icon-80.png");

/// 会话闲置多久后自动清理
const SESSION_TTL: Duration = Duration::from_secs(60 * 60);

#[derive(Clone, Debug)]
pub struct Config {
    pub https_port: u16,
    pub http_port: u16,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            https_port: 8766,
            http_port: 8765,
        }
    }
}

/// 启动后回报给界面的信息
#[derive(Clone, Debug, Default)]
pub struct Running {
    pub https_port: Option<u16>,
    pub http_port: Option<u16>,
    pub cert_path: Option<PathBuf>,
    pub errors: Vec<String>,
}

impl Running {
    pub fn addin_url(&self) -> Option<String> {
        self.https_port
            .map(|p| format!("https://127.0.0.1:{p}/taskpane.html"))
    }
    pub fn manifest_url(&self) -> Option<String> {
        self.https_port
            .map(|p| format!("https://127.0.0.1:{p}/manifest.xml"))
    }
    pub fn api_base(&self) -> Option<String> {
        self.http_port
            .map(|p| format!("http://127.0.0.1:{p}"))
            .or_else(|| self.https_port.map(|p| format!("https://127.0.0.1:{p}")))
    }
    pub fn ok(&self) -> bool {
        self.https_port.is_some() || self.http_port.is_some()
    }
}

// ---------------------------------------------------------------------------
// 会话
// ---------------------------------------------------------------------------

struct Slide {
    index: usize,
    path: PathBuf,
}

struct Session {
    target_dir: PathBuf,
    target_label: String,
    rule: Rule,
    conflict: Conflict,
    tmp_dir: PathBuf,
    slides: Vec<Slide>,
    touched: Instant,
    ext: String,
    /// Office 2019 路线：正在后台把 pptx 转成图片
    converting: bool,
    convert_error: Option<String>,
}

struct State {
    sessions: Mutex<HashMap<String, Arc<Mutex<Session>>>>,
    counter: AtomicU64,
}

impl State {
    fn new() -> Self {
        Self {
            sessions: Mutex::new(HashMap::new()),
            counter: AtomicU64::new(1),
        }
    }

    fn next_id(&self) -> String {
        let n = self.counter.fetch_add(1, Ordering::Relaxed);
        format!("s{:x}{:x}", std::process::id() as u64, n)
    }

    fn sweep(&self) {
        let mut map = self.sessions.lock().unwrap();
        let mut drop_ids = Vec::new();
        for (id, s) in map.iter() {
            if let Ok(s) = s.lock() {
                if s.touched.elapsed() > SESSION_TTL {
                    let _ = std::fs::remove_dir_all(&s.tmp_dir);
                    drop_ids.push(id.clone());
                }
            }
        }
        for id in drop_ids {
            map.remove(&id);
        }
    }
}

// ---------------------------------------------------------------------------
// 启动
// ---------------------------------------------------------------------------

/// 后台启动服务，立刻返回监听信息；线程常驻。
pub fn start(cfg: Config) -> Running {
    let state = Arc::new(State::new());
    let mut running = Running::default();

    match Server::http(("127.0.0.1", cfg.http_port)) {
        Ok(server) => {
            running.http_port = Some(cfg.http_port);
            let st = state.clone();
            let port = cfg.http_port;
            std::thread::Builder::new()
                .name("ccr-http".into())
                .spawn(move || serve_loop(server, st, port))
                .ok();
        }
        Err(e) => running
            .errors
            .push(format!("HTTP 端口 {} 无法监听：{e}", cfg.http_port)),
    }

    match cert::ensure_cert() {
        Ok((cert_path, cert_pem, key_pem)) => {
            running.cert_path = Some(cert_path);
            let ssl = SslConfig {
                certificate: cert_pem,
                private_key: key_pem,
            };
            match Server::https(("127.0.0.1", cfg.https_port), ssl) {
                Ok(server) => {
                    running.https_port = Some(cfg.https_port);
                    let st = state.clone();
                    let port = cfg.https_port;
                    std::thread::Builder::new()
                        .name("ccr-https".into())
                        .spawn(move || serve_loop(server, st, port))
                        .ok();
                }
                Err(e) => running.errors.push(format!(
                    "HTTPS 端口 {} 无法监听：{e}（插件页面要用这个端口）",
                    cfg.https_port
                )),
            }
        }
        Err(e) => running.errors.push(format!("生成自签名证书失败：{e}")),
    }

    running
}

fn serve_loop(server: Server, state: Arc<State>, port: u16) {
    let server = Arc::new(server);
    let mut handles = Vec::new();
    for _ in 0..4 {
        let server = server.clone();
        let state = state.clone();
        handles.push(std::thread::spawn(move || loop {
            match server.recv() {
                Ok(req) => handle(req, &state, port),
                Err(_) => break,
            }
        }));
    }
    for h in handles {
        let _ = h.join();
    }
}

// ---------------------------------------------------------------------------
// 路由
// ---------------------------------------------------------------------------

fn handle(mut req: Request, state: &Arc<State>, port: u16) {
    let method = req.method().clone();
    let url = req.url().to_string();
    let path = url.split('?').next().unwrap_or("/").to_string();

    let mut body = String::new();
    if method == Method::Post {
        let _ = req.as_reader().read_to_string(&mut body);
    }

    let resp = route(&method, &path, &body, state, port);
    let _ = req.respond(resp);
}

fn route(
    method: &Method,
    path: &str,
    body: &str,
    state: &Arc<State>,
    port: u16,
) -> Response<Cursor<Vec<u8>>> {
    if *method == Method::Options {
        return empty(204);
    }

    match path {
        "/" | "/index.html" => return html(200, &render_index(port)),
        "/taskpane.html" => return html(200, &with_port(TASKPANE_HTML, port)),
        "/taskpane.js" => return asset("text/javascript; charset=utf-8", TASKPANE_JS.as_bytes()),
        "/taskpane.css" => return asset("text/css; charset=utf-8", TASKPANE_CSS.as_bytes()),
        // Office.js 及其 PowerPoint 宿主脚本也由本机派发：面板启动不再依赖外网
        "/office.js" => return asset("text/javascript; charset=utf-8", OFFICE_JS),
        "/powerpoint-win32-16.01.js" => {
            return asset("text/javascript; charset=utf-8", PPT_WIN32_1601_JS)
        }
        "/powerpoint-win32-16.00.js" => {
            return asset("text/javascript; charset=utf-8", PPT_WIN32_1600_JS)
        }
        "/manifest.xml" => {
            return asset_with(
                "application/xml; charset=utf-8",
                with_port(MANIFEST_TEMPLATE, port).as_bytes(),
                "attachment; filename=\"camera-renamer-addin.xml\"",
            )
        }
        "/assets/icon-32.png" => return asset("image/png", ICON_32),
        "/assets/icon-80.png" => return asset("image/png", ICON_80),
        _ => {}
    }

    if path.starts_with("/api/") {
        state.sweep();
        return api(method, path, body, state);
    }

    json(404, json!({"ok": false, "error": "not found"}))
}

fn with_port(text: &str, port: u16) -> String {
    text.replace("__PORT__", &port.to_string())
}

fn api(method: &Method, path: &str, body: &str, state: &Arc<State>) -> Response<Cursor<Vec<u8>>> {
    let segs: Vec<&str> = path.trim_start_matches("/api/").split('/').collect();

    match (method, segs.as_slice()) {
        (Method::Get, ["health"]) => json(
            200,
            json!({
                "ok": true,
                "app": ccr_core::APP_NAME,
                "version": ccr_core::APP_VERSION,
                "cameras": scan_cameras(None).len(),
            }),
        ),

        (Method::Get, ["cameras"]) => {
            let cams = scan_cameras(None);
            json(
                200,
                json!({ "cameras": cams.iter().map(camera_json).collect::<Vec<_>>() }),
            )
        }

        (Method::Post, ["sessions"]) => create_session(body, state),

        (Method::Get, ["sessions", id]) => match find(state, id) {
            Some(s) => {
                let s = s.lock().unwrap();
                json(
                    200,
                    json!({
                        "session": id,
                        "target": s.target_label,
                        "received": s.slides.len(),
                        "converting": s.converting,
                        "error": s.convert_error,
                    }),
                )
            }
            None => json(404, json!({"ok": false, "error": "会话不存在或已过期"})),
        },

        (Method::Post, ["sessions", id, "slides"]) => add_slide(id, body, state),

        (Method::Post, ["sessions", id, "pptx"]) => import_pptx(id, body, state),

        (Method::Post, ["sessions", id, "commit"]) => commit(id, state),

        (Method::Delete, ["sessions", id]) => {
            if let Some(s) = find(state, id) {
                if let Ok(s) = s.lock() {
                    let _ = std::fs::remove_dir_all(&s.tmp_dir);
                }
            }
            state.sessions.lock().unwrap().remove(*id);
            json(200, json!({"ok": true}))
        }

        (Method::Post, ["shutdown"]) => {
            // 先把 200 送出去，再退进程，免得调用方拿到连接重置。
            // 只对本机回环开放，能被调用的前提是用户自己点了「停止后台服务」。
            std::thread::spawn(|| {
                std::thread::sleep(Duration::from_millis(250));
                std::process::exit(0);
            });
            json(200, json!({"ok": true}))
        }

        _ => json(404, json!({"ok": false, "error": "unknown api"})),
    }
}

fn find(state: &Arc<State>, id: &str) -> Option<Arc<Mutex<Session>>> {
    state.sessions.lock().unwrap().get(id).cloned()
}

fn camera_json(c: &CameraInfo) -> Value {
    json!({
        "drive": c.drive,
        "folder": c.folder,
        "root": c.root.to_string_lossy(),
        "target": c.target(),
        "prefix": c.prefix,
        "digits": c.digits,
        "count": c.count,
        "lastFile": c.last_file,
        "lastNum": c.last_num,
        "nextNum": c.next_num(),
        "nextName": c.next_name(),
        "ext": c.ext,
        "overflow": c.overflow(),
        "summary": c.summary(),
    })
}

/// 相机存的是 JPEG；PPT 转出来的也只能是 JPEG —— 卡里若用 .CR2 命名就换回 .jpg。
fn safe_ext(ext: &str) -> String {
    let e = ext.trim_start_matches('.').to_ascii_lowercase();
    if e == "jpg" || e == "jpeg" {
        format!(".{e}")
    } else {
        ".jpg".to_string()
    }
}

fn create_session(body: &str, state: &Arc<State>) -> Response<Cursor<Vec<u8>>> {
    let v: Value = serde_json::from_str(body).unwrap_or(json!({}));
    let mode = v.get("mode").and_then(|m| m.as_str()).unwrap_or("camera");
    let conflict = Conflict::from_u8(v.get("conflict").and_then(|c| c.as_u64()).unwrap_or(0) as u8);
    let expected = v.get("expected").and_then(|x| x.as_u64()).unwrap_or(0) as usize;

    let cam = scan_cameras(None).into_iter().next();

    let (target_dir, label, ext, camera) = if mode == "folder" {
        let dir = v.get("dir").and_then(|d| d.as_str()).unwrap_or("").trim();
        if dir.is_empty() {
            return json(400, json!({"ok": false, "error": "缺少输出目录"}));
        }
        let p = PathBuf::from(dir);
        if let Err(e) = std::fs::create_dir_all(&p) {
            return json(
                400,
                json!({"ok": false, "error": format!("无法创建目录：{e}")}),
            );
        }
        let ext = safe_ext(v.get("ext").and_then(|x| x.as_str()).unwrap_or(".jpg"));
        let label = p.to_string_lossy().to_string();
        (p, label, ext, None)
    } else {
        let Some(c) = cam else {
            return json(
                409,
                json!({
                    "ok": false,
                    "code": "no_camera",
                    "error": "未检测到相机存储卡（DCIM/xxxMEDIA）。插卡或连接相机后重试。"
                }),
            );
        };
        let ext = safe_ext(&c.ext);
        (c.root.clone(), c.target(), ext, Some(c))
    };

    if !target_dir.is_dir() {
        return json(400, json!({"ok": false, "error": "目标目录不存在"}));
    }
    if !is_writable(&target_dir) {
        return json(
            403,
            json!({"ok": false, "error": "目标目录不可写（写保护开关或权限不足）"}),
        );
    }

    let mut rule = if let Some(c) = &camera {
        Rule {
            prefix: c.prefix.clone(),
            start: c.next_num(),
            end: 0,
            zfill: true,
            digits: c.digits,
            fsuffix: String::new(),
            forcext: ext.clone(),
        }
    } else {
        Rule {
            prefix: String::new(),
            start: 1,
            end: 0,
            zfill: true,
            digits: 3,
            fsuffix: String::new(),
            forcext: ext.clone(),
        }
    };
    if let Some(p) = v.get("prefix").and_then(|x| x.as_str()) {
        if !p.is_empty() {
            rule.prefix = p.to_string();
        }
    }
    if let Some(s) = v.get("start").and_then(|x| x.as_u64()) {
        if s > 0 {
            rule.start = s as u32;
        }
    }
    if let Some(d) = v.get("digits").and_then(|x| x.as_u64()) {
        if (1..=10).contains(&d) {
            rule.digits = d as usize;
        }
    }

    let id = state.next_id();
    let tmp_dir = std::env::temp_dir().join("camera-renamer-ppt").join(&id);
    if let Err(e) = std::fs::create_dir_all(&tmp_dir) {
        return json(
            500,
            json!({"ok": false, "error": format!("无法创建临时目录：{e}")}),
        );
    }

    let mut warnings = Vec::new();
    if let Some(c) = &camera {
        if c.overflow() {
            warnings.push(format!(
                "相机编号已到 {}，导入会超出 {} 位",
                c.last_num, c.digits
            ));
        }
        if let Some(free) = free_space(&c.root) {
            if free < 64 * 1024 * 1024 {
                warnings.push("卡上剩余空间不足 64 MB".to_string());
            }
        }
    }
    if expected > 0 && rule.zfill {
        let last = rule.start as u64 + expected as u64 - 1;
        if last >= 10u64.pow(rule.digits.max(1) as u32) {
            warnings.push(format!("末尾编号 {last} 会撑破 {} 位", rule.digits));
        }
    }

    let session = Session {
        target_dir,
        target_label: label.clone(),
        rule: rule.clone(),
        conflict,
        tmp_dir,
        slides: Vec::new(),
        touched: Instant::now(),
        ext: ext.clone(),
        converting: false,
        convert_error: None,
    };
    state
        .sessions
        .lock()
        .unwrap()
        .insert(id.clone(), Arc::new(Mutex::new(session)));

    json(
        200,
        json!({
            "ok": true,
            "session": id,
            "target": label,
            "camera": camera.as_ref().map(camera_json),
            "rule": {
                "prefix": rule.prefix,
                "start": rule.start,
                "digits": rule.digits,
                "ext": rule.forcext,
            },
            "first": rule.name_at(0, &ext),
            "warnings": warnings,
        }),
    )
}

/// Office 2019 及更早没有 PowerPointApi 1.8（逐页 `getImageAsBase64`）。
/// 面板改用 `getFileAsync` 把当前演示文稿整份传过来，由本机 PowerPoint
/// （或 LibreOffice）转成图片，再并入同一个导入会话。
fn import_pptx(id: &str, body: &str, state: &Arc<State>) -> Response<Cursor<Vec<u8>>> {
    let Some(sess) = find(state, id) else {
        return json(404, json!({"ok": false, "error": "会话不存在或已过期"}));
    };
    let v: Value = match serde_json::from_str(body) {
        Ok(v) => v,
        Err(e) => {
            return json(
                400,
                json!({"ok": false, "error": format!("JSON 解析失败：{e}")}),
            )
        }
    };
    let data_b64 = v.get("data").and_then(|x| x.as_str()).unwrap_or("");
    if data_b64.is_empty() {
        return json(400, json!({"ok": false, "error": "缺少演示文稿数据"}));
    }
    let raw = match B64.decode(data_b64) {
        Ok(b) => b,
        Err(e) => {
            return json(
                400,
                json!({"ok": false, "error": format!("base64 解码失败：{e}")}),
            )
        }
    };
    // pptx 是 zip，头两个字节必须是 PK——先挡住明显不对的数据
    if raw.len() < 4 || &raw[0..2] != b"PK" {
        return json(
            400,
            json!({"ok": false, "error": "收到的不是有效的 pptx 文件"}),
        );
    }
    let width = v
        .get("width")
        .and_then(|x| x.as_u64())
        .unwrap_or(1920)
        .clamp(320, 3840) as u32;

    let (pptx_path, out_dir) = {
        let mut s = sess.lock().unwrap();
        if s.converting {
            return json(409, json!({"ok": false, "error": "正在转换中，请稍候"}));
        }
        s.touched = Instant::now();
        s.converting = true;
        s.convert_error = None;
        (s.tmp_dir.join("source.pptx"), s.tmp_dir.join("pptx"))
    };
    if let Err(e) = std::fs::write(&pptx_path, &raw) {
        if let Ok(mut s) = sess.lock() {
            s.converting = false;
            s.convert_error = Some(format!("保存演示文稿失败：{e}"));
        }
        return json(500, json!({"ok": false, "error": "保存演示文稿失败"}));
    }

    let sess2 = sess.clone();
    std::thread::spawn(move || {
        let result = ccr_ppt::convert(&pptx_path, &out_dir, width);
        let mut s = sess2.lock().unwrap();
        s.touched = Instant::now();
        match result {
            Ok(conv) => {
                let ext = s.ext.clone();
                let mut count = 0usize;
                for (idx, path) in conv.files.iter().enumerate() {
                    let dest = s.tmp_dir.join(format!("slide_{idx:04}{ext}"));
                    let one = std::fs::read(path)
                        .map_err(|e| e.to_string())
                        .and_then(|bytes| write_jpeg(&bytes, &dest));
                    match one {
                        Ok(()) => {
                            s.slides.retain(|sl| sl.index != idx);
                            s.slides.push(Slide {
                                index: idx,
                                path: dest,
                            });
                            count += 1;
                        }
                        Err(e) => {
                            s.convert_error = Some(format!("第 {} 张转存失败：{e}", idx + 1));
                        }
                    }
                }
                if count == 0 && s.convert_error.is_none() {
                    s.convert_error = Some("没有转换出任何幻灯片".into());
                }
            }
            Err(e) => {
                s.convert_error = Some(e);
            }
        }
        s.converting = false;
        s.touched = Instant::now();
    });

    json(200, json!({"ok": true, "converting": true}))
}

fn add_slide(id: &str, body: &str, state: &Arc<State>) -> Response<Cursor<Vec<u8>>> {
    let Some(sess) = find(state, id) else {
        return json(404, json!({"ok": false, "error": "会话不存在或已过期"}));
    };
    let v: Value = match serde_json::from_str(body) {
        Ok(v) => v,
        Err(e) => {
            return json(
                400,
                json!({"ok": false, "error": format!("JSON 解析失败：{e}")}),
            )
        }
    };
    let index = v.get("index").and_then(|x| x.as_u64()).unwrap_or(0) as usize;
    let data_b64 = v.get("data").and_then(|x| x.as_str()).unwrap_or("");
    if data_b64.is_empty() {
        return json(400, json!({"ok": false, "error": "缺少图片数据"}));
    }
    let raw = match B64.decode(data_b64) {
        Ok(b) => b,
        Err(e) => {
            return json(
                400,
                json!({"ok": false, "error": format!("base64 解码失败：{e}")}),
            )
        }
    };

    let mut s = sess.lock().unwrap();
    s.touched = Instant::now();
    let ext = s.ext.clone();
    let dest = s.tmp_dir.join(format!("slide_{index:04}{ext}"));

    if let Err(e) = write_jpeg(&raw, &dest) {
        return json(
            400,
            json!({"ok": false, "error": format!("图片转换失败：{e}")}),
        );
    }

    s.slides.retain(|sl| sl.index != index);
    s.slides.push(Slide { index, path: dest });
    s.slides.sort_by_key(|sl| sl.index);

    let name = s.rule.name_at(index, &ext);
    json(
        200,
        json!({"ok": true, "received": s.slides.len(), "name": name}),
    )
}

/// 统一转 JPEG：透明底铺白，质量 92，长边超过 3840 再缩。
fn write_jpeg(raw: &[u8], dest: &Path) -> Result<(), String> {
    use image::codecs::jpeg::JpegEncoder;
    use image::imageops::FilterType;
    use image::{DynamicImage, GenericImageView, RgbImage};

    let img = image::load_from_memory(raw).map_err(|e| e.to_string())?;
    let (w, h) = img.dimensions();
    let img: DynamicImage = if w.max(h) > 3840 {
        let scale = 3840.0 / w.max(h) as f32;
        img.resize(
            (w as f32 * scale).max(1.0) as u32,
            (h as f32 * scale).max(1.0) as u32,
            FilterType::Lanczos3,
        )
    } else {
        img
    };

    let rgb: RgbImage = if img.color().has_alpha() {
        let rgba = img.to_rgba8();
        let mut out = RgbImage::new(rgba.width(), rgba.height());
        for (x, y, p) in rgba.enumerate_pixels() {
            let a = p[3] as f32 / 255.0;
            let blend = |c: u8| {
                ((c as f32 * a) + 255.0 * (1.0 - a))
                    .round()
                    .clamp(0.0, 255.0) as u8
            };
            out.put_pixel(x, y, image::Rgb([blend(p[0]), blend(p[1]), blend(p[2])]));
        }
        out
    } else {
        img.to_rgb8()
    };

    let file = std::fs::File::create(dest).map_err(|e| e.to_string())?;
    let mut enc = JpegEncoder::new_with_quality(std::io::BufWriter::new(file), 92);
    enc.encode_image(&image::DynamicImage::ImageRgb8(rgb))
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn commit(id: &str, state: &Arc<State>) -> Response<Cursor<Vec<u8>>> {
    let Some(sess) = find(state, id) else {
        return json(404, json!({"ok": false, "error": "会话不存在或已过期"}));
    };

    let (items, names, target_dir, target_label, tmp_dir, conflict) = {
        let s = sess.lock().unwrap();
        if s.converting {
            return json(
                409,
                json!({"ok": false, "error": "正在转换演示文稿，请稍候"}),
            );
        }
        if s.slides.is_empty() {
            return json(400, json!({"ok": false, "error": "还没有收到任何幻灯片"}));
        }
        let items: Vec<ccr_core::FileItem> = s
            .slides
            .iter()
            .map(|sl| ccr_core::FileItem::new(&sl.path))
            .collect();
        let names: Vec<String> = (0..items.len())
            .map(|i| s.rule.name_at(i, &s.ext))
            .collect();
        (
            items,
            names,
            s.target_dir.clone(),
            s.target_label.clone(),
            s.tmp_dir.clone(),
            s.conflict,
        )
    };

    let rep = copy_into(&items, &names, &target_dir, conflict, &mut |_, _| {});

    let mut out = json!({
        "ok": rep.failed == 0 && rep.aborted.is_none(),
        "imported": rep.ok,
        "skipped": rep.skipped,
        "failed": rep.failed,
        "target": target_label,
        "first": names.first(),
        "last": names.last(),
        "errors": rep.errors,
        "aborted": rep.aborted,
    });
    if let Some(c) = scan_cameras(None).into_iter().next() {
        out["camera"] = camera_json(&c);
    }

    let _ = std::fs::remove_dir_all(&tmp_dir);
    state.sessions.lock().unwrap().remove(id);
    json(200, out)
}

// ---------------------------------------------------------------------------
// 响应工具
// ---------------------------------------------------------------------------

fn hdr(k: &str, v: &str) -> Header {
    Header::from_bytes(k.as_bytes(), v.as_bytes()).unwrap()
}

fn base_headers() -> Vec<Header> {
    vec![
        hdr("Access-Control-Allow-Origin", "*"),
        hdr("Access-Control-Allow-Methods", "GET, POST, DELETE, OPTIONS"),
        hdr("Access-Control-Allow-Headers", "Content-Type"),
        hdr("Access-Control-Allow-Private-Network", "true"),
        hdr("Access-Control-Max-Age", "86400"),
        hdr("X-Content-Type-Options", "nosniff"),
    ]
}

fn json(code: u16, value: Value) -> Response<Cursor<Vec<u8>>> {
    let body = serde_json::to_vec(&value).unwrap_or_else(|_| b"{}".to_vec());
    let mut resp = Response::from_data(body).with_status_code(StatusCode(code));
    for h in base_headers() {
        resp.add_header(h);
    }
    resp.add_header(hdr("Content-Type", "application/json; charset=utf-8"));
    resp
}

fn html(code: u16, text: &str) -> Response<Cursor<Vec<u8>>> {
    asset_with("text/html; charset=utf-8", text.as_bytes(), "").with_status_code(StatusCode(code))
}

fn asset(content_type: &str, bytes: &[u8]) -> Response<Cursor<Vec<u8>>> {
    asset_with(content_type, bytes, "")
}

fn asset_with(content_type: &str, bytes: &[u8], disposition: &str) -> Response<Cursor<Vec<u8>>> {
    let mut resp = Response::from_data(bytes.to_vec());
    for h in base_headers() {
        resp.add_header(h);
    }
    resp.add_header(hdr("Content-Type", content_type));
    if !disposition.is_empty() {
        resp.add_header(hdr("Content-Disposition", disposition));
    }
    resp
}

fn empty(code: u16) -> Response<Cursor<Vec<u8>>> {
    let mut resp = Response::from_data(Vec::new()).with_status_code(StatusCode(code));
    for h in base_headers() {
        resp.add_header(h);
    }
    resp
}

/// 浏览器打开 `https://127.0.0.1:8766/` 看到的自检页
fn render_index(port: u16) -> String {
    let cams = scan_cameras(None);
    let cam_html = if cams.is_empty() {
        "<p class=\"warn\">未检测到相机存储卡（DCIM/xxxMEDIA）</p>".to_string()
    } else {
        cams.iter()
            .map(|c| {
                format!(
                    "<div class=\"cam\"><b>{}</b><div class=\"mono dim\">已有 {} 张 · 最后一张 {}</div><div>下一张：<b class=\"mono accent\">{}</b></div></div>",
                    c.target(),
                    c.count,
                    c.last_file,
                    c.next_name()
                )
            })
            .collect::<Vec<_>>()
            .join("")
    };
    INDEX_HTML
        .replace("{{VERSION}}", ccr_core::APP_VERSION)
        .replace("{{CAMS}}", &cam_html)
        .replace("{{EXTS}}", &IMAGE_EXTS.join(" · "))
        .replace("{{HTTPS_PORT}}", &port.to_string())
}
