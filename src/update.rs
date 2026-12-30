//! Atualização: compara com a última Release do GitHub, baixa o `.apk` direto para
//! o instalador do Android, confere o SHA-256 e instala. A rede e o instalador
//! ficam em `Updater.java`; aqui, o andamento e a escolha do arquivo.

use crate::i18n::{t, tf};
use std::sync::{Arc, Mutex};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const PAGE: &str = "https://github.com/borges-tecnologias/KiTTY-Rust-Android/releases/latest";
const API: &str = "https://api.github.com/repos/borges-tecnologias/KiTTY-Rust-Android/releases/latest";
const FILES: &str = "https://github.com/borges-tecnologias/KiTTY-Rust-Android/releases/download/";

#[derive(Clone, PartialEq, Debug)]
pub struct Installer {
    url: String,
    sha256: String,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Release {
    pub version: String,
    pub installer: Option<Installer>,
}

impl Release {
    pub fn newer(&self) -> bool {
        numbers(&self.version) > numbers(VERSION)
    }
    /// A resposta mostra sempre a versão instalada e a do GitHub.
    pub fn compare(&self) -> String {
        if self.version == VERSION {
            tf("Você está na versão {}, a mesma versão que está no GitHub.", "You are on version {}, the same version that is on GitHub.", VERSION)
        } else {
            t("Você está na versão {a} e no GitHub está a versão {b}.", "You are on version {a} and GitHub has version {b}.").replace("{a}", VERSION).replace("{b}", &self.version)
        }
    }
}

#[derive(Clone, Copy, PartialEq, Default)]
pub enum Step {
    #[default]
    Idle,
    Checking,
    Downloading,
    /// Baixada e conferida, na sessão de instalação com este número.
    Ready(i32),
    Installing,
}

#[derive(Clone, Default)]
pub struct Status {
    pub step: Step,
    pub latest: Option<Release>,
    pub error: Option<String>,
}

#[derive(Clone)]
pub struct Updater {
    status: Arc<Mutex<Status>>,
    ctx: egui::Context,
}

impl Updater {
    pub fn new(ctx: &egui::Context) -> Self {
        Self { status: Default::default(), ctx: ctx.clone() }
    }

    pub fn status(&self) -> Status {
        self.status.lock().unwrap().clone()
    }

    fn set(&self, change: impl FnOnce(&mut Status)) {
        change(&mut self.status.lock().unwrap());
        self.ctx.request_repaint();
    }

    /// Passa de uma etapa para outra; `false` se a etapa atual não é a esperada.
    fn advance(&self, from: Step, to: Step) -> bool {
        let mut s = self.status.lock().unwrap();
        let free = s.step == from;
        if free {
            (s.step, s.error) = (to, None);
        }
        free
    }

    pub fn check(&self) {
        if !self.advance(Step::Idle, Step::Checking) {
            return;
        }
        let me = self.clone();
        std::thread::spawn(move || {
            let found = published_version();
            me.set(|s| {
                s.step = Step::Idle;
                match found {
                    Ok(r) => s.latest = Some(r),
                    Err(e) => s.error = Some(e),
                }
            });
        });
    }

    pub fn download(&self) {
        let Some(i) = self.status().latest.filter(Release::newer).and_then(|r| r.installer) else { return };
        if !self.advance(Step::Idle, Step::Downloading) {
            return;
        }
        let me = self.clone();
        std::thread::spawn(move || {
            let done = system::download(&i.url, &i.sha256);
            me.set(|s| match done {
                Ok(id) => s.step = Step::Ready(id),
                Err(e) => (s.step, s.error) = (Step::Idle, Some(e)),
            });
        });
    }

    /// Entrega ao Android, que encerra o programa para trocar a versão. Só volta se falhar.
    pub fn install(&self) {
        let Status { step: step @ Step::Ready(id), latest: Some(r), .. } = self.status() else { return };
        if !self.advance(step, Step::Installing) {
            return;
        }
        let me = self.clone();
        std::thread::spawn(move || {
            let done = tf("KiTTY {} instalado", "KiTTY {} installed", r.version);
            let why = system::install(id, &done, t("A versão nova está pronta para usar", "The new version is ready to use"));
            me.set(|s| (s.step, s.error) = (Step::Idle, Some(why)));
        });
    }
}

/// Última Release publicada, com o instalador deste sistema.
fn published_version() -> Result<Release, String> {
    let json = system::fetch(API).ok_or_else(|| t("Não foi possível consultar o GitHub. Confira a internet e tente de novo.", "Could not reach GitHub. Check the internet and try again."))?;
    let arch = (cfg!(target_os = "android") && cfg!(target_arch = "aarch64")).then_some("arm64");
    parse(json.as_bytes(), arch).ok_or_else(|| t("O GitHub respondeu algo inesperado.", "GitHub sent an unexpected reply.").into())
}

fn parse(json: &[u8], arch: Option<&str>) -> Option<Release> {
    let v: serde_json::Value = serde_json::from_slice(json).ok()?;
    let version = v["tag_name"].as_str()?.trim_start_matches('v').to_string();
    numbers(&version)?;
    let installer = arch.and_then(|arch| {
        let name = format!("kitty-rust_{version}_{arch}.apk");
        let a = v["assets"].as_array()?.iter().find(|a| a["name"] == name.as_str())?;
        let url = a["browser_download_url"].as_str().filter(|u| u.starts_with(FILES))?.to_string();
        let sha256 = a["digest"].as_str()?.strip_prefix("sha256:").filter(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit()))?.to_string();
        Some(Installer { url, sha256 })
    });
    Some(Release { version, installer })
}

/// `X.Y.Z`, só com números.
fn numbers(version: &str) -> Option<[u32; 3]> {
    let n: Option<Vec<u32>> = version.split('.').map(|p| p.bytes().all(|b| b.is_ascii_digit()).then(|| p.parse().ok())?).collect();
    n?.try_into().ok()
}

#[cfg(target_os = "android")]
mod system {
    use super::*;
    use crate::android;

    pub fn fetch(url: &str) -> Option<String> {
        android::text("updateFetch", Some(url))
    }
    pub fn download(url: &str, sha256: &str) -> Result<i32, String> {
        match android::update_download(url, sha256) {
            Ok(-1) => Err(t("O arquivo baixado não confere com o do GitHub e não foi instalado.", "The downloaded file does not match the one on GitHub and was not installed.").into()),
            Ok(id) => Ok(id),
            Err(e) => Err(tf("O download falhou. Confira a internet e tente de novo. ({})", "The download failed. Check the internet and try again. ({})", e)),
        }
    }
    /// Espera a resposta do instalador e devolve o motivo da falha.
    pub fn install(id: i32, title: &str, text: &str) -> String {
        match android::update_install(id, title, text) {
            Ok(None) => t("Atualização cancelada: a instalação não foi confirmada.", "Update cancelled: the installation was not confirmed.").into(),
            Ok(Some(e)) | Err(e) => tf("A instalação falhou: {}", "The installation failed: {}", e),
        }
    }
}

/// No computador só compara as versões: este repositório publica apenas o APK.
#[cfg(not(target_os = "android"))]
mod system {
    pub fn fetch(url: &str) -> Option<String> {
        let out = std::process::Command::new("curl").args(["-fsSL", "--proto", "=https", "--max-time", "30", "-A", "kitty-rust", url]).output().ok()?;
        out.status.success().then(|| String::from_utf8(out.stdout).ok())?
    }
    pub fn download(_: &str, _: &str) -> Result<i32, String> {
        Err(String::new())
    }
    pub fn install(_: i32, _: &str, _: &str) -> String {
        String::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reply(tag: &str, name: &str, url: &str, digest: &str) -> Vec<u8> {
        serde_json::json!({ "tag_name": tag, "assets": [
            { "name": "outro.apk", "browser_download_url": "https://exemplo.com/outro.apk", "digest": null },
            { "name": name, "browser_download_url": url, "digest": digest },
        ]}).to_string().into_bytes()
    }

    #[test]
    fn only_a_trusted_installer_for_this_system() {
        let (name, sha) = ("kitty-rust_9.10.0_arm64.apk", format!("sha256:{}", "a1".repeat(32)));
        let url = format!("{FILES}v9.10.0/{name}");
        let got = |json: Vec<u8>, arch| parse(&json, arch).unwrap().installer;
        let r = parse(&reply("v9.10.0", name, &url, &sha), Some("arm64")).unwrap();
        assert!(r.newer());
        assert_eq!(r.installer.unwrap().sha256, "a1".repeat(32));
        assert_eq!(got(reply("v9.10.0", name, &url, &sha), Some("x86_64")), None);
        assert_eq!(got(reply("v9.10.0", name, &url, &sha), None), None);
        assert_eq!(got(reply("v9.10.0", name, "https://exemplo.com/x.apk", &sha), Some("arm64")), None);
        assert_eq!(got(reply("v9.10.0", name, &url, "sha256:$(id)"), Some("arm64")), None);
        assert!(parse(&reply("v9.10.0/../x", name, &url, &sha), Some("arm64")).is_none());
        assert!(parse(b"<html>", Some("arm64")).is_none());
    }

    #[test]
    fn versions_compare_as_numbers() {
        assert!(numbers("1.10.0") > numbers("1.9.9"));
        assert_eq!(numbers("1.0"), None);
        assert_eq!(numbers("1.0.+1"), None);
        let same = Release { version: VERSION.into(), installer: None };
        assert!(!same.newer());
        assert!(same.compare().contains("mesma versão"));
        let old = Release { version: "0.9.0".into(), installer: None };
        assert!(!old.newer() && old.compare().contains(VERSION) && old.compare().contains("0.9.0"));
    }
}
