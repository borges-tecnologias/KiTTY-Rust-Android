//! Ponte com o lado Java (`android/java`): teclado, área de transferência,
//! cofre, arquivos, notificação e adaptador serial.

use crate::app::App;
use crate::config::Session;
use egui::epaint::MarginF32;
use egui::{Event, Key, Modifiers};
use jni::objects::{GlobalRef, JByteArray, JClass, JObject, JObjectArray, JString, JValue};
use jni::sys::{jboolean, jint};
use jni::{JNIEnv, JavaVM};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex, OnceLock};

pub struct Paths {
    pub data: PathBuf,
    /// Armazenamento que a pessoa enxerga (`/storage/emulated/0`).
    pub storage: PathBuf,
}

pub enum In {
    Text(String),
    Paste(String),
    /// Código de tecla e modificadores do Android.
    Raw(i32, i32),
    Key(Key),
    Back,
}

static JAVA: OnceLock<(JavaVM, GlobalRef)> = OnceLock::new();
pub static PATHS: OnceLock<Paths> = OnceLock::new();
static CTX: OnceLock<egui::Context> = OnceLock::new();
static INPUT: Mutex<VecDeque<In>> = Mutex::new(VecDeque::new());
/// Bordas ocupadas pelo sistema, em pixels: esquerda, topo, direita, base (com o teclado).
static INSETS: Mutex<[i32; 4]> = Mutex::new([0; 4]);
static KEYBOARD: AtomicBool = AtomicBool::new(false);
static PIP: AtomicBool = AtomicBool::new(false);
static LINK: Mutex<Option<String>> = Mutex::new(None);
type Picked = Result<Vec<PathBuf>, String>;
static PICK: Mutex<Option<mpsc::Sender<Picked>>> = Mutex::new(None);

fn wake() {
    if let Some(c) = CTX.get() {
        c.request_repaint();
    }
}

pub fn push(i: In) {
    INPUT.lock().unwrap().push_back(i);
    wake();
}
/// O teclado virtual está na tela?
pub fn keyboard_visible() -> bool {
    KEYBOARD.load(Ordering::Relaxed)
}
/// O programa está na janelinha flutuante?
pub fn pip() -> bool {
    PIP.load(Ordering::Relaxed)
}
pub fn link() -> Option<String> {
    LINK.lock().unwrap().take()
}
pub fn keys_dir() -> PathBuf {
    let dir = PATHS.get().map(|p| p.data.join("chaves")).unwrap_or_default();
    let _ = std::fs::create_dir_all(&dir);
    dir
}

// -------------------------------------------------------------- Rust → Java

/// Chama o Java de qualquer linha. Exceção vira `Err` com a mensagem dela.
fn with<T>(f: impl FnOnce(&mut JNIEnv, &JObject) -> jni::errors::Result<T>) -> Result<T, String> {
    let (vm, activity) = JAVA.get().ok_or("java")?;
    let mut env = vm.attach_current_thread().map_err(|e| e.to_string())?;
    let r = env.with_local_frame(16, |env| f(env, activity.as_obj()));
    r.map_err(|e| {
        let Ok(x) = env.exception_occurred() else { return e.to_string() };
        if x.is_null() {
            return e.to_string();
        }
        let _ = env.exception_clear();
        let text = env.call_method(&x, "toString", "()Ljava/lang/String;", &[]).and_then(|v| v.l());
        let text = text.and_then(|o| env.get_string(&JString::from(o)).map(String::from));
        let _ = env.exception_clear();
        let text = text.unwrap_or_else(|_| e.to_string());
        // "java.io.IOException: mensagem" → "mensagem"
        text.split_once(": ").map(|p| p.1.to_string()).unwrap_or(text)
    })
}

pub fn call(name: &str) -> bool {
    with(|env, a| env.call_method(a, name, "()V", &[]).map(|_| ())).is_ok()
}
pub fn call_text(name: &str, arg: &str) -> bool {
    with(|env, a| {
        let s = env.new_string(arg)?;
        env.call_method(a, name, "(Ljava/lang/String;)V", &[JValue::Object(&s)]).map(|_| ())
    })
    .is_ok()
}
/// Método que devolve texto, com ou sem um argumento de texto.
pub fn text(name: &str, arg: Option<&str>) -> Option<String> {
    with(|env, a| {
        let v = match arg {
            Some(x) => {
                let s = env.new_string(x)?;
                env.call_method(a, name, "(Ljava/lang/String;)Ljava/lang/String;", &[JValue::Object(&s)])?
            }
            None => env.call_method(a, name, "()Ljava/lang/String;", &[])?,
        };
        let o = v.l()?;
        if o.is_null() { Ok(None) } else { env.get_string(&JString::from(o)).map(|s| Some(s.into())) }
    })
    .ok()
    .flatten()
}

pub fn show_keyboard(on: bool) {
    let _ = with(|env, a| env.call_method(a, "keyboard", "(Z)V", &[JValue::Bool(on as jboolean)]).map(|_| ()));
}
pub fn bars(light: bool, hide: bool) {
    let _ = with(|env, a| env.call_method(a, "bars", "(ZZ)V", &[JValue::Bool(light as jboolean), JValue::Bool(hide as jboolean)]).map(|_| ()));
}
pub fn enter_pip(size: egui::Vec2) {
    let _ = with(|env, a| env.call_method(a, "pip", "(II)V", &[JValue::Int(size.x as i32), JValue::Int(size.y as i32)]).map(|_| ()));
}
pub fn sessions(n: usize, title: &str, names: &str) {
    let _ = with(|env, a| {
        let (t, x) = (env.new_string(title)?, env.new_string(names)?);
        env.call_method(a, "sessions", "(ILjava/lang/String;Ljava/lang/String;)V", &[JValue::Int(n as i32), JValue::Object(&t), JValue::Object(&x)]).map(|_| ())
    });
}

/// Abre o seletor do sistema e espera a escolha; não chame na linha da interface.
pub fn pick(kind: i32) -> Picked {
    let (tx, rx) = mpsc::channel();
    *PICK.lock().unwrap() = Some(tx);
    with(|env, a| env.call_method(a, "pick", "(I)V", &[JValue::Int(kind)]).map(|_| ()))?;
    rx.recv().unwrap_or(Ok(Vec::new()))
}

fn strings(env: &mut JNIEnv, a: &JObjectArray) -> jni::errors::Result<Vec<String>> {
    (0..env.get_array_length(a)?)
        .map(|i| {
            let s = JString::from(env.get_object_array_element(a, i)?);
            env.get_string(&s).map(String::from)
        })
        .collect()
}

// ------------------------------------------------------------- atualização

/// Baixa para uma sessão de instalação e devolve o número dela; -1 se o SHA-256 não confere.
pub fn update_download(url: &str, sha256: &str) -> Result<i32, String> {
    with(|env, a| {
        let (u, s) = (env.new_string(url)?, env.new_string(sha256)?);
        env.call_method(a, "updateDownload", "(Ljava/lang/String;Ljava/lang/String;)I", &[JValue::Object(&u), JValue::Object(&s)])?.i()
    })
}
/// Instala e espera; só volta se não deu certo. `None` é a pessoa que cancelou.
pub fn update_install(id: i32, title: &str, text: &str) -> Result<Option<String>, String> {
    with(|env, a| {
        let (t, x) = (env.new_string(title)?, env.new_string(text)?);
        let o = env.call_method(a, "updateInstall", "(ILjava/lang/String;Ljava/lang/String;)Ljava/lang/String;", &[JValue::Int(id), JValue::Object(&t), JValue::Object(&x)])?.l()?;
        if o.is_null() { Ok(None) } else { env.get_string(&JString::from(o)).map(|s| Some(s.into())) }
    })
}

// ------------------------------------------------------- adaptador serial

pub fn usb_ports() -> Vec<String> {
    with(|env, a| {
        let v = env.call_method(a, "usbPorts", "()[Ljava/lang/String;", &[])?.l()?;
        strings(env, &v.into())
    })
    .unwrap_or_default()
}

pub struct UsbRead(Arc<GlobalRef>);
pub struct UsbWrite(Arc<GlobalRef>);

pub fn usb_open(s: &Session) -> Result<(UsbRead, UsbWrite), String> {
    let port = with(|env, a| {
        let name = env.new_string(s.host.trim())?;
        let parity = match s.parity {
            'O' => 1,
            'E' => 2,
            _ => 0,
        };
        let flow = if s.flow == 'N' { 0 } else { s.flow as i32 };
        let args = [
            JValue::Object(&name),
            JValue::Int(s.baud as i32),
            JValue::Int(s.data_bits as i32),
            JValue::Int(if s.stop_bits == 2 { 2 } else { 1 }),
            JValue::Int(parity),
            JValue::Int(flow),
        ];
        let o = env.call_method(a, "usbOpen", "(Ljava/lang/String;IIIII)Lbr/app/kittyrust/Usb;", &args)?.l()?;
        env.new_global_ref(o)
    })?;
    let port = Arc::new(port);
    Ok((UsbRead(port.clone()), UsbWrite(port)))
}

impl std::io::Read for UsbRead {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        with(|env, _| {
            let a = env.new_byte_array(buf.len() as i32)?;
            let n = env.call_method(self.0.as_obj(), "read", "([B)I", &[JValue::Object(&a)])?.i()?;
            let got = env.convert_byte_array(&a)?;
            let n = (n.max(0) as usize).min(buf.len());
            buf[..n].copy_from_slice(&got[..n]);
            Ok(n)
        })
        .map_err(std::io::Error::other)
    }
}
impl std::io::Write for UsbWrite {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        with(|env, _| {
            let a: JByteArray = env.byte_array_from_slice(data)?;
            env.call_method(self.0.as_obj(), "write", "([B)V", &[JValue::Object(&a)]).map(|_| data.len())
        })
        .map_err(std::io::Error::other)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
/// Fechar é o que solta a leitura, que espera sem prazo.
impl Drop for UsbWrite {
    fn drop(&mut self) {
        let _ = with(|env, _| env.call_method(self.0.as_obj(), "close", "()V", &[]).map(|_| ()));
    }
}

// -------------------------------------------------------------- entrada

fn key(code: i32) -> Option<Key> {
    use Key::*;
    const LETTERS: [Key; 26] = [A, B, C, D, E, F, G, H, I, J, K, L, M, N, O, P, Q, R, S, T, U, V, W, X, Y, Z];
    const DIGITS: [Key; 10] = [Num0, Num1, Num2, Num3, Num4, Num5, Num6, Num7, Num8, Num9];
    const FS: [Key; 12] = [F1, F2, F3, F4, F5, F6, F7, F8, F9, F10, F11, F12];
    Some(match code {
        7..=16 => DIGITS[code as usize - 7],
        19 => ArrowUp,
        20 => ArrowDown,
        21 => ArrowLeft,
        22 => ArrowRight,
        29..=54 => LETTERS[code as usize - 29],
        55 => Comma,
        56 => Period,
        61 => Tab,
        62 => Space,
        66 | 160 => Enter,
        67 => Backspace,
        69 => Minus,
        70 => Equals,
        71 => OpenBracket,
        72 => CloseBracket,
        73 => Backslash,
        76 => Slash,
        81 => Plus,
        92 => PageUp,
        93 => PageDown,
        111 => Escape,
        112 => Delete,
        122 => Home,
        123 => End,
        124 => Insert,
        131..=142 => FS[code as usize - 131],
        _ => return None,
    })
}

fn mods(ctrl: bool, alt: bool, shift: bool) -> Modifiers {
    Modifiers { alt, ctrl, shift, mac_cmd: false, command: ctrl }
}

fn press(raw: &mut egui::RawInput, key: Key, modifiers: Modifiers) {
    for pressed in [true, false] {
        raw.events.push(Event::Key { key, physical_key: None, pressed, repeat: false, modifiers });
    }
}

/// Entrega ao egui o que chegou do teclado desde o último quadro.
pub fn feed(app: &mut App, ctx: &egui::Context, raw: &mut egui::RawInput) {
    let _ = CTX.set(ctx.clone());
    let ppp = ctx.pixels_per_point();
    let [l, t, r, b] = INSETS.lock().unwrap().map(|v| v as f32 / ppp);
    raw.safe_area_insets = Some(egui::SafeAreaInsets(MarginF32 { left: l, right: r, top: t, bottom: b }));

    let term = app.terminal_active();
    let mut now = Modifiers::NONE;
    let mut events = 0;
    let mut queue = INPUT.lock().unwrap();
    while let Some(next) = queue.front() {
        let (ctrl, alt) = if term { (app.sticky[0] > 0, app.sticky[1] > 0) } else { (false, false) };
        let m = match next {
            In::Raw(_, meta) => mods(ctrl || meta & 0x1000 != 0, alt || meta & 0x02 != 0, meta & 0x01 != 0),
            In::Back | In::Paste(_) => Modifiers::NONE,
            _ => mods(ctrl, alt, false),
        };
        // O egui guarda um só estado de modificadores por quadro.
        if events > 0 && m != now {
            ctx.request_repaint();
            break;
        }
        if events == 0 {
            now = m;
            raw.events.push(Event::ModifiersChanged(now));
        }
        events += 1;
        let next = queue.pop_front().unwrap();
        if term && !matches!(next, In::Back) {
            // Um toque vale para uma tecla; dois toques travam.
            for s in &mut app.sticky {
                *s = if *s == 1 { 0 } else { *s };
            }
        }
        match next {
            In::Text(s) if m.ctrl => match Key::from_name(&s.to_uppercase()) {
                Some(k) => press(raw, k, m),
                None => raw.events.push(Event::Text(s)),
            },
            In::Text(s) => raw.events.push(Event::Text(s)),
            In::Paste(s) => raw.events.push(Event::Paste(s)),
            In::Key(k) => press(raw, k, m),
            In::Raw(code, meta) => {
                // Teclado físico: as mesmas regras do computador.
                let physical = meta & 0x1000 != 0 && !m.shift && !m.alt;
                match key(code) {
                    Some(Key::C) if physical => raw.events.push(Event::Copy),
                    Some(Key::X) if physical => raw.events.push(Event::Cut),
                    Some(Key::V) if physical && (!term || app.settings.windows_clipboard_keys) => {
                        if let Some(s) = app.clipboard_text() {
                            raw.events.push(Event::Paste(s));
                        }
                    }
                    Some(k) => press(raw, k, m),
                    None => {}
                }
            }
            In::Back => {
                if app.back(ctx) {
                    press(raw, Key::Escape, Modifiers::NONE);
                }
            }
        }
    }
    if events == 0 {
        // Só quando há o que soltar: um evento por quadro faria a tela redesenhar sem parar.
        if ctx.input(|i| i.modifiers != Modifiers::NONE) {
            raw.events.push(Event::ModifiersChanged(Modifiers::NONE));
        }
    } else if now != Modifiers::NONE {
        ctx.request_repaint();
    }
}

// -------------------------------------------------------------- Java → Rust

fn string(env: &mut JNIEnv, s: &JString) -> Option<String> {
    if s.is_null() { None } else { env.get_string(s).ok().map(String::from) }
}

macro_rules! native {
    ($name:ident ($env:ident $(, $arg:ident: $ty:ty)*) $body:block) => {
        #[no_mangle]
        pub extern "system" fn $name<'a>(#[allow(unused_mut, unused_variables)] mut $env: JNIEnv<'a>, _: JClass<'a> $(, $arg: $ty)*) $body
    };
}

native!(Java_br_app_kittyrust_MainActivity_nativeInit(env, activity: JObject<'a>, data: JString<'a>, cache: JString<'a>, storage: JString<'a>) {
    let mut path = |s: &JString| PathBuf::from(string(&mut env, s).unwrap_or_default());
    let (data, cache, storage) = (path(&data), path(&cache), path(&storage));
    // Cópias de arquivos enviados na última vez.
    let _ = std::fs::remove_dir_all(cache.join("escolhidos"));
    // SAFETY: a primeira chamada roda antes de existir outra linha em Rust.
    if PATHS.get().is_none() {
        unsafe { std::env::set_var("DISPLAY", "127.0.0.1:0") };
    }
    let _ = PATHS.set(Paths { data, storage });
    if let (Ok(vm), Ok(a)) = (env.get_java_vm(), env.new_global_ref(activity)) {
        let _ = JAVA.set((vm, a));
    }
});
native!(Java_br_app_kittyrust_MainActivity_nativeText(env, text: JString<'a>) {
    if let Some(s) = string(&mut env, &text) {
        push(In::Text(s));
    }
});
native!(Java_br_app_kittyrust_MainActivity_nativePaste(env, text: JString<'a>) {
    if let Some(s) = string(&mut env, &text) {
        push(In::Paste(s));
    }
});
native!(Java_br_app_kittyrust_MainActivity_nativeKey(env, code: jint, meta: jint) {
    push(In::Raw(code, meta));
});
native!(Java_br_app_kittyrust_MainActivity_nativeBack(env) {
    push(In::Back);
});
native!(Java_br_app_kittyrust_MainActivity_nativeInsets(env, l: jint, t: jint, r: jint, b: jint, keyboard: jboolean) {
    *INSETS.lock().unwrap() = [l, t, r, b];
    KEYBOARD.store(keyboard != 0, Ordering::Relaxed);
    wake();
});
native!(Java_br_app_kittyrust_MainActivity_nativePip(env, on: jboolean) {
    PIP.store(on != 0, Ordering::Relaxed);
    wake();
});
native!(Java_br_app_kittyrust_MainActivity_nativeOpen(env, url: JString<'a>) {
    *LINK.lock().unwrap() = string(&mut env, &url);
    wake();
});
native!(Java_br_app_kittyrust_MainActivity_nativePicked(env, paths: JObjectArray<'a>, error: JString<'a>) {
    let r = match string(&mut env, &error) {
        Some(e) => Err(e),
        None => Ok(strings(&mut env, &paths).unwrap_or_default().into_iter().map(PathBuf::from).collect()),
    };
    if let Some(tx) = PICK.lock().unwrap().take() {
        let _ = tx.send(r);
    }
});

#[no_mangle]
fn android_main(app: winit::platform::android::activity::AndroidApp) {
    let options = eframe::NativeOptions { android_app: Some(app), ..Default::default() };
    if let Err(e) = eframe::run_native("KiTTY", options, Box::new(|cc| Ok(Box::new(App::new(cc, crate::config::Store::open(), Default::default()))))) {
        eprintln!("{e}");
    }
    // O laço de eventos não pode recomeçar no mesmo processo.
    std::process::exit(0);
}
