//! Eksik istemcileri yayıncılarının kendi kurulum yollarıyla kurar.
use crate::{
    memory::Result,
    model::Connector,
    providers::{command, output},
};
use std::{path::Path, time::Duration};
use tokio::{process::Command, sync::watch};

const LIMIT: Duration = Duration::from_secs(900);

/// Kullanıcı klasörüne kurar, yönetici izni istemez. Kuruluysa güncel sürümü getirir.
/// `current`, OpenCode için o an kullanılan dosyadır, güncelse indirme yapılmaz.
pub async fn install(agent: Connector, current: Option<&Path>) -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut cmd = installer(agent, dir.path())?;
    if let Some(current) = current {
        cmd.env("AIMECE_OPENCODE", current);
    }
    let (_stop, cancel) = watch::channel(false);
    let result = output(cmd, "", LIMIT, cancel, 4_000_000).await?;
    if result.status.success() {
        return Ok(());
    }
    Err(reason(&result.stderr, &result.stdout).into())
}

#[cfg(windows)]
fn installer(agent: Connector, root: &Path) -> Result<Command> {
    let fetch = |address: &str| {
        format!(
            "$ErrorActionPreference='Stop'; $ProgressPreference='SilentlyContinue'; [Net.ServicePointManager]::SecurityProtocol=[Net.SecurityProtocolType]::Tls12; Invoke-RestMethod -UseBasicParsing '{address}' | Invoke-Expression"
        )
    };
    let script = match agent {
        Connector::Claude => fetch("https://claude.ai/install.ps1"),
        Connector::Codex => fetch("https://chatgpt.com/codex/install.ps1"),
        Connector::Antigravity => fetch("https://antigravity.google/cli/install.ps1"),
        Connector::OpenCode => include_str!("opencode.ps1").to_owned(),
        _ => return Err("Bu istemci kendiliğinden kurulamıyor".into()),
    };
    let system = std::env::var_os("SystemRoot").ok_or("Windows klasörü bulunamadı")?;
    let shell = Path::new(&system).join("System32/WindowsPowerShell/v1.0/powershell.exe");
    let mut paths = vec![Path::new(&system).join("System32")];
    if let Some(all) = std::env::var_os("PATH") {
        paths.extend(std::env::split_paths(&all));
    }
    let mut cmd = command(&shell, root);
    let script = format!("[Console]::OutputEncoding=[Text.Encoding]::UTF8; {script}");
    cmd.args([
        "-NoProfile",
        "-NonInteractive",
        "-ExecutionPolicy",
        "Bypass",
        "-Command",
        &script,
    ])
    .env("CODEX_NON_INTERACTIVE", "1")
    // Git ile gelen tar Windows yollarını açamaz, sistemdeki önce bulunmalı.
    .env("PATH", std::env::join_paths(paths)?)
    // PowerShell 7'den kalan modül yolu bu sürümün kendi modüllerini gizler.
    .env_remove("PSModulePath");
    Ok(cmd)
}

#[cfg(not(windows))]
fn installer(agent: Connector, root: &Path) -> Result<Command> {
    let (address, shell) = match agent {
        Connector::Claude => ("https://claude.ai/install.sh", "bash"),
        Connector::Codex => ("https://chatgpt.com/codex/install.sh", "sh"),
        Connector::Antigravity => ("https://antigravity.google/cli/install.sh", "bash"),
        Connector::OpenCode => ("https://opencode.ai/v2/install", "bash"),
        _ => return Err("Bu istemci kendiliğinden kurulamıyor".into()),
    };
    let mut cmd = command(Path::new("/bin/bash"), root);
    // Betik önce bütünüyle iner, yarım kalan indirme çalıştırılmaz.
    cmd.args([
        "-c",
        &format!("set -e; curl -fsSL '{address}' -o kur.sh; exec {shell} kur.sh"),
    ])
    .env("CODEX_NON_INTERACTIVE", "1");
    Ok(cmd)
}

/// Kurulum çıktısından ekranda gösterilecek tek satır.
fn reason(errors: &str, text: &str) -> String {
    let line = [errors, text]
        .into_iter()
        .find_map(|text| text.lines().map(str::trim).find(|line| !line.is_empty()))
        .unwrap_or("Kurulum tamamlanamadı");
    line.chars().take(180).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_client_has_an_installer_and_failures_fit_one_line() {
        for agent in Connector::ALL {
            assert!(installer(agent, Path::new(".")).is_ok());
        }
        assert!(installer(Connector::Ollama, Path::new(".")).is_err());
        assert_eq!(reason("\n  ağ yok \nayrıntı", "çıktı"), "ağ yok");
        assert_eq!(reason("", "çıktı"), "çıktı");
        assert_eq!(reason("", ""), "Kurulum tamamlanamadı");
    }

    #[tokio::test]
    #[ignore = "installs or updates the real clients"]
    async fn live_clients_are_installed_and_updated() {
        let mut set = tokio::task::JoinSet::new();
        for agent in Connector::ALL {
            set.spawn(async move {
                let start = std::time::Instant::now();
                let done = crate::providers::update(agent, "").await;
                let probe = crate::providers::probe(agent, "").await;
                println!(
                    "{} ({} sn): {done:?}\n   {} {}",
                    agent.label(),
                    start.elapsed().as_secs(),
                    probe.ready,
                    probe.message
                );
                done.is_ok()
            });
        }
        assert!(set.join_all().await.into_iter().all(|done| done));
    }
}
