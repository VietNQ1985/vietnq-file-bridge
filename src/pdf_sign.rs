#![allow(dead_code, unused_imports)]
//! "Lưu PDF tự động":
//! 1. Automatically reads attachments directly from the open Arito ERP page
//!    (e.g. "Chọn files CS", "Chọn files NM" under "File đính kèm"), or from Sample ID / attachment folders.
//! 2. Captures the attachment stream (via in-page Blob/XHR/Fetch hook or WebView2 native download),
//!    detects its format (even when the UI display name is truncated with "..."),
//! 3. Saves it as PDF through Microsoft Office (Word / Excel / PowerPoint) or direct PDF copy,
//! 4. Renames it according to the user's template and stores it in the designated output folder.

use base64::Engine;
use lopdf::{Document as LopdfDocument, Object as LopdfObject};
use serde::{Deserialize, Serialize};
use std::fs;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const MAX_SOURCE_FILES: usize = 200;
const CONVERT_TIMEOUT: Duration = Duration::from_secs(180);
const MAX_NAME_CHARS: usize = 150;
const DEFAULT_TEMPLATE: &str = "{tenGoc}";

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub enum PdfSignatureAppearance {
    #[default]
    CompactRight,
    DetailedLeft,
}

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase")]
pub enum PdfSignaturePosition {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PdfSignaturePage {
    First,
    Last,
    Number(u32),
}

pub fn resolve_signature_page_index(page_target: PdfSignaturePage, page_count: u32) -> u32 {
    let total = page_count.max(1);
    match page_target {
        PdfSignaturePage::First => 0,
        PdfSignaturePage::Last => total - 1,
        PdfSignaturePage::Number(n) => n.saturating_sub(1).min(total - 1),
    }
}

pub const WORD_EXTENSIONS: &[&str] = &[
    "doc", "docx", "docm", "rtf", "odt", "txt", "htm", "html", "xml",
];
pub const EXCEL_EXTENSIONS: &[&str] = &["xls", "xlsx", "xlsm", "xlsb", "csv", "ods"];
pub const POWERPOINT_EXTENSIONS: &[&str] = &["ppt", "pptx", "odp"];
pub const IMAGE_EXTENSIONS: &[&str] = &["jpg", "jpeg", "png", "bmp", "gif", "tif", "tiff"];

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
#[serde(rename_all = "camelCase", default)]
pub struct PdfExportSettings {
    pub source_folder: Option<String>,
    pub output_folder: Option<String>,
    pub name_template: String,
    pub auto_convert: bool,
    pub overwrite: bool,
    pub auto_sign: bool,
    #[serde(default = "default_merge_outputs")]
    pub merge_outputs: bool,
    pub certificate_thumbprint: Option<String>,
    #[serde(default)]
    pub signature_appearance: PdfSignatureAppearance,
    pub signature_position: Option<PdfSignaturePosition>,
}

fn default_merge_outputs() -> bool {
    true
}

impl Default for PdfExportSettings {
    fn default() -> Self {
        Self {
            source_folder: None,
            output_folder: None,
            name_template: DEFAULT_TEMPLATE.to_owned(),
            auto_convert: false,
            overwrite: false,
            auto_sign: false,
            merge_outputs: true,
            certificate_thumbprint: None,
            signature_appearance: PdfSignatureAppearance::default(),
            signature_position: None,
        }
    }
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct PdfExportResult {
    pub source_path: String,
    pub output_path: String,
    pub method: String,
}

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WindowsPdfSigningCertificate {
    pub thumbprint: String,
    pub subject: String,
    pub issuer: String,
    pub expires_at: String,
    pub algorithm: String,
    pub friendly_name: String,
    pub preferred_for_current_user: bool,
    pub pdf_signing_capable: bool,
}

const LINGUAHUB_SELF_SIGNED_CERT_FRIENDLY_NAME: &str = "LinguaHub Office PDF - Self-signed";
const LINGUAHUB_LEGACY_OFFICE_CERT_FRIENDLY_NAME: &str = "LinguaHub Office";

fn is_linguahub_generated_signing_certificate(certificate: &WindowsPdfSigningCertificate) -> bool {
    let friendly_name = certificate.friendly_name.to_ascii_lowercase();
    certificate
        .friendly_name
        .eq_ignore_ascii_case(LINGUAHUB_SELF_SIGNED_CERT_FRIENDLY_NAME)
        || certificate
            .friendly_name
            .eq_ignore_ascii_case(LINGUAHUB_LEGACY_OFFICE_CERT_FRIENDLY_NAME)
        || (friendly_name.starts_with("linguahub")
            && (friendly_name.contains("self-signed") || friendly_name.contains("test")))
}

/// Keeps an explicitly selected capable signer. If it is missing or unsuitable,
/// replace it with the best certificate Windows permits for PDF signing.
pub fn migrate_pdf_signing_certificate(
    settings: &mut PdfExportSettings,
    certificates: &[WindowsPdfSigningCertificate],
) -> bool {
    if !settings.auto_sign {
        return false;
    }
    let selected_thumbprint = settings.certificate_thumbprint.as_deref();
    let selected = selected_thumbprint.and_then(|selected_thumbprint| {
        certificates.iter().find(|certificate| {
            certificate
                .thumbprint
                .eq_ignore_ascii_case(selected_thumbprint)
        })
    });
    if selected.is_some_and(|certificate| certificate.pdf_signing_capable) {
        return false;
    }
    let Some(preferred) = preferred_current_user_pdf_signing_certificate(certificates) else {
        return false;
    };
    if selected_thumbprint
        .is_some_and(|thumbprint| preferred.thumbprint.eq_ignore_ascii_case(thumbprint))
    {
        return false;
    }
    settings.certificate_thumbprint = Some(preferred.thumbprint.clone());
    true
}

fn effective_pdf_signing_thumbprint(
    requested_thumbprint: &str,
    certificates: &[WindowsPdfSigningCertificate],
) -> String {
    let mut settings = PdfExportSettings {
        auto_sign: true,
        certificate_thumbprint: Some(requested_thumbprint.to_owned()),
        ..PdfExportSettings::default()
    };
    migrate_pdf_signing_certificate(&mut settings, certificates);
    settings
        .certificate_thumbprint
        .unwrap_or_else(|| requested_thumbprint.to_owned())
}

pub fn needs_current_user_pdf_signing_certificate(
    settings: &PdfExportSettings,
    certificates: &[WindowsPdfSigningCertificate],
) -> bool {
    let selected_certificate = settings
        .certificate_thumbprint
        .as_deref()
        .and_then(|thumbprint| {
            certificates
                .iter()
                .find(|certificate| certificate.thumbprint.eq_ignore_ascii_case(thumbprint))
        });
    if selected_certificate.is_some_and(|certificate| certificate.pdf_signing_capable) {
        return false;
    }
    preferred_current_user_pdf_signing_certificate(certificates).is_none()
}

fn preferred_current_user_pdf_signing_certificate(
    certificates: &[WindowsPdfSigningCertificate],
) -> Option<&WindowsPdfSigningCertificate> {
    certificates
        .iter()
        .find(|certificate| {
            certificate.pdf_signing_capable
                && certificate.preferred_for_current_user
                && !is_linguahub_generated_signing_certificate(certificate)
        })
        .or_else(|| {
            certificates.iter().find(|certificate| {
                certificate.pdf_signing_capable
                    && certificate.preferred_for_current_user
                    && certificate
                        .friendly_name
                        .eq_ignore_ascii_case(LINGUAHUB_SELF_SIGNED_CERT_FRIENDLY_NAME)
            })
        })
}

#[cfg(windows)]
pub fn list_windows_pdf_signing_certificates() -> anyhow::Result<Vec<WindowsPdfSigningCertificate>>
{
    use std::os::windows::process::CommandExt;
    const SCRIPT: &str = r#"
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false)
$store = [System.Security.Cryptography.X509Certificates.X509Store]::new(
  [System.Security.Cryptography.X509Certificates.StoreName]::My,
  [System.Security.Cryptography.X509Certificates.StoreLocation]::CurrentUser
)
$store.Open([System.Security.Cryptography.X509Certificates.OpenFlags]::ReadOnly)
function Test-LinguaHubPdfSigningCertificate($Certificate) {
  $keyUsageExtension = $Certificate.Extensions | Where-Object { $_.Oid.Value -eq '2.5.29.15' } | Select-Object -First 1
  if ($null -ne $keyUsageExtension) {
    $keyUsage = [System.Security.Cryptography.X509Certificates.X509KeyUsageExtension]::new($keyUsageExtension, $keyUsageExtension.Critical)
    $allowedUsage = [System.Security.Cryptography.X509Certificates.X509KeyUsageFlags]::DigitalSignature -bor [System.Security.Cryptography.X509Certificates.X509KeyUsageFlags]::NonRepudiation
    if (($keyUsage.KeyUsages -band $allowedUsage) -eq 0) { return $false }
  }
  $ekuExtension = $Certificate.Extensions | Where-Object { $_.Oid.Value -eq '2.5.29.37' } | Select-Object -First 1
  if ($null -ne $ekuExtension) {
    $eku = [System.Security.Cryptography.X509Certificates.X509EnhancedKeyUsageExtension]::new($ekuExtension, $ekuExtension.Critical)
    $ekuOids = @($eku.EnhancedKeyUsages | ForEach-Object { $_.Value })
    $allowedEkuOids = @('1.3.6.1.4.1.311.10.3.12', '1.3.6.1.5.5.7.3.4', '2.5.29.37.0')
    if (-not ($ekuOids | Where-Object { $allowedEkuOids -contains $_ })) { return $false }
  }
  return $true
}
try {
  $now = [DateTime]::Now
  $accountName = [Environment]::UserName
  $certificates = @($store.Certificates | Where-Object {
    $_.HasPrivateKey -and $_.NotBefore -le $now -and $_.NotAfter -gt $now
  } | ForEach-Object {
    $subject = $_.GetNameInfo([System.Security.Cryptography.X509Certificates.X509NameType]::SimpleName, $false)
    $pdfSigningCapable = Test-LinguaHubPdfSigningCertificate $_
    [PSCustomObject]@{
      thumbprint = $_.Thumbprint
      subject = $subject
      issuer = $_.Issuer
      expiresAt = $_.NotAfter.ToUniversalTime().ToString('o')
      algorithm = $_.PublicKey.Oid.FriendlyName
      friendlyName = $_.FriendlyName
      preferredForCurrentUser = ($pdfSigningCapable -and ([regex]::Replace($subject, '\s', '') -ieq [regex]::Replace($accountName, '\s', '')))
      pdfSigningCapable = $pdfSigningCapable
    }
  })
  ConvertTo-Json -InputObject $certificates -Compress
} finally {
  $store.Close()
}
"#;
    let output = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", SCRIPT])
        .creation_flags(0x08000000)
        .output()?;
    anyhow::ensure!(
        output.status.success(),
        "Không đọc được chứng thư Windows: {}",
        powershell_error(&output)
    );
    let json = String::from_utf8_lossy(&output.stdout);
    if json.trim().is_empty() {
        return Ok(Vec::new());
    }
    let value: serde_json::Value = serde_json::from_str(&json)?;
    let values = match value {
        serde_json::Value::Null => Vec::new(),
        serde_json::Value::Array(values) => values,
        single => vec![single],
    };
    values
        .into_iter()
        .map(serde_json::from_value)
        .collect::<Result<Vec<_>, _>>()
        .map_err(Into::into)
}

#[cfg(windows)]
pub fn create_windows_pdf_signing_certificate() -> anyhow::Result<WindowsPdfSigningCertificate> {
    use std::os::windows::process::CommandExt;
    const SCRIPT: &str = r#"
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false)
$friendlyName = 'LinguaHub Office PDF - Self-signed'
$accountName = [Environment]::UserName
$store = [System.Security.Cryptography.X509Certificates.X509Store]::new(
  [System.Security.Cryptography.X509Certificates.StoreName]::My,
  [System.Security.Cryptography.X509Certificates.StoreLocation]::CurrentUser
)
$store.Open([System.Security.Cryptography.X509Certificates.OpenFlags]::ReadOnly)
function Test-LinguaHubPdfSigningCertificate($Certificate) {
  $keyUsageExtension = $Certificate.Extensions | Where-Object { $_.Oid.Value -eq '2.5.29.15' } | Select-Object -First 1
  if ($null -ne $keyUsageExtension) {
    $keyUsage = [System.Security.Cryptography.X509Certificates.X509KeyUsageExtension]::new($keyUsageExtension, $keyUsageExtension.Critical)
    $allowedUsage = [System.Security.Cryptography.X509Certificates.X509KeyUsageFlags]::DigitalSignature -bor [System.Security.Cryptography.X509Certificates.X509KeyUsageFlags]::NonRepudiation
    if (($keyUsage.KeyUsages -band $allowedUsage) -eq 0) { return $false }
  }
  $ekuExtension = $Certificate.Extensions | Where-Object { $_.Oid.Value -eq '2.5.29.37' } | Select-Object -First 1
  if ($null -ne $ekuExtension) {
    $eku = [System.Security.Cryptography.X509Certificates.X509EnhancedKeyUsageExtension]::new($ekuExtension, $ekuExtension.Critical)
    $ekuOids = @($eku.EnhancedKeyUsages | ForEach-Object { $_.Value })
    $allowedEkuOids = @('1.3.6.1.4.1.311.10.3.12', '1.3.6.1.5.5.7.3.4', '2.5.29.37.0')
    if (-not ($ekuOids | Where-Object { $allowedEkuOids -contains $_ })) { return $false }
  }
  return $true
}
function Test-LinguaHubGeneratedCertificate($Certificate) {
  $name = ([string]$Certificate.FriendlyName).ToLowerInvariant()
  return ($name -eq 'linguahub office' -or $name -eq 'linguahub office pdf - self-signed' -or
    ($name.StartsWith('linguahub') -and ($name.Contains('self-signed') -or $name.Contains('test'))))
}
try {
  $now = [DateTime]::Now
  $certificate = $store.Certificates | Where-Object {
    $_.HasPrivateKey -and $_.NotBefore -le $now -and $_.NotAfter -gt $now -and
    $_.GetNameInfo([System.Security.Cryptography.X509Certificates.X509NameType]::SimpleName, $false) -ieq $accountName -and
    -not (Test-LinguaHubGeneratedCertificate $_) -and (Test-LinguaHubPdfSigningCertificate $_)
  } | Sort-Object NotAfter -Descending | Select-Object -First 1
  if ($null -eq $certificate) {
    $certificate = $store.Certificates | Where-Object {
      $_.FriendlyName -eq $friendlyName -and $_.HasPrivateKey -and $_.NotBefore -le $now -and $_.NotAfter -gt $now -and
      ([regex]::Replace($_.GetNameInfo([System.Security.Cryptography.X509Certificates.X509NameType]::SimpleName, $false), '\s', '') -ieq [regex]::Replace($accountName, '\s', '')) -and
      (Test-LinguaHubPdfSigningCertificate $_)
    } | Sort-Object NotAfter -Descending | Select-Object -First 1
  }
} finally {
  $store.Close()
}
if ($null -eq $certificate) {
  $userName = [System.Text.RegularExpressions.Regex]::Replace([Environment]::UserName, '[,+"\\<>;]', '-')
  if ([string]::IsNullOrWhiteSpace($userName)) { throw 'Không xác định được tài khoản Windows hiện tại.' }
  $now = Get-Date
  $certificate = New-SelfSignedCertificate `
    -Type Custom `
    -Subject "CN=$userName" `
    -KeyAlgorithm RSA `
    -KeyLength 3072 `
    -KeyUsage DigitalSignature `
    -TextExtension @('2.5.29.37={text}1.3.6.1.4.1.311.10.3.12') `
    -KeyExportPolicy NonExportable `
    -Provider 'Microsoft Software Key Storage Provider' `
    -NotBefore $now.AddMinutes(-5) `
    -NotAfter $now.AddYears(1) `
    -CertStoreLocation 'Cert:\CurrentUser\My' `
    -FriendlyName $friendlyName
}
if (-not $certificate.HasPrivateKey) { throw 'Windows không tạo được khóa riêng cho chứng thư.' }
if (-not (Test-LinguaHubPdfSigningCertificate $certificate)) { throw 'Chứng thư Windows không cho phép ký số tài liệu PDF.' }
[PSCustomObject]@{
  thumbprint = $certificate.Thumbprint
  subject = $certificate.GetNameInfo([System.Security.Cryptography.X509Certificates.X509NameType]::SimpleName, $false)
  issuer = $certificate.Issuer
  expiresAt = $certificate.NotAfter.ToUniversalTime().ToString('o')
  algorithm = $certificate.PublicKey.Oid.FriendlyName
  friendlyName = $certificate.FriendlyName
  preferredForCurrentUser = ([regex]::Replace($certificate.GetNameInfo([System.Security.Cryptography.X509Certificates.X509NameType]::SimpleName, $false), '\s', '') -ieq [regex]::Replace([Environment]::UserName, '\s', ''))
  pdfSigningCapable = $true
} | ConvertTo-Json -Compress
"#;
    let output = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", SCRIPT])
        .creation_flags(0x08000000)
        .output()?;
    anyhow::ensure!(
        output.status.success(),
        "Không tạo được chứng thư ký số Windows: {}",
        powershell_error(&output)
    );
    serde_json::from_slice(&output.stdout).map_err(Into::into)
}

#[cfg(windows)]
pub fn resolve_pdf_signing_settings(
    mut settings: PdfExportSettings,
) -> anyhow::Result<PdfExportSettings> {
    if !settings.auto_sign {
        return Ok(settings);
    }
    let certificates = list_windows_pdf_signing_certificates()?;
    migrate_pdf_signing_certificate(&mut settings, &certificates);
    if needs_current_user_pdf_signing_certificate(&settings, &certificates) {
        let created = create_windows_pdf_signing_certificate()?;
        settings.certificate_thumbprint = Some(created.thumbprint);
    }
    anyhow::ensure!(
        settings.certificate_thumbprint.is_some(),
        "Không tìm thấy chứng thư Windows hợp lệ cho tài khoản hiện tại."
    );
    Ok(settings)
}

#[cfg(not(windows))]
pub fn resolve_pdf_signing_settings(
    _settings: PdfExportSettings,
) -> anyhow::Result<PdfExportSettings> {
    anyhow::bail!("Chỉ hỗ trợ tự ký PDF trên Windows.")
}

#[cfg(not(windows))]
pub fn create_windows_pdf_signing_certificate() -> anyhow::Result<WindowsPdfSigningCertificate> {
    anyhow::bail!("Chỉ hỗ trợ tạo chứng thư ký số Windows trên máy Windows.")
}

#[cfg(not(windows))]
pub fn list_windows_pdf_signing_certificates() -> anyhow::Result<Vec<WindowsPdfSigningCertificate>>
{
    anyhow::bail!("Chỉ hỗ trợ chứng thư ký số Windows trên máy Windows.")
}

#[cfg(windows)]
fn powershell_error(output: &std::process::Output) -> String {
    let message = if output.stderr.is_empty() {
        String::from_utf8_lossy(&output.stdout)
    } else {
        String::from_utf8_lossy(&output.stderr)
    };
    message.trim().chars().take(600).collect()
}

#[cfg(windows)]
fn sign_pdf_bytes_with_windows_certificate(
    pdf_bytes: &[u8],
    certificate_thumbprint: &str,
    appearance_style: PdfSignatureAppearance,
    position: Option<PdfSignaturePosition>,
    page_target: PdfSignaturePage,
) -> anyhow::Result<Vec<u8>> {
    use std::os::windows::process::CommandExt;

    let thumbprint: String = certificate_thumbprint
        .chars()
        .filter(|ch| !ch.is_whitespace())
        .collect::<String>()
        .to_ascii_uppercase();
    anyhow::ensure!(
        (thumbprint.len() == 40 || thumbprint.len() == 64)
            && thumbprint.chars().all(|ch| ch.is_ascii_hexdigit()),
        "Dấu vân tay chứng thư Windows không hợp lệ."
    );

    let signing_base = append_pdf_xref_revision(pdf_bytes)?;
    let certificates = list_windows_pdf_signing_certificates()?;
    let effective_thumbprint = effective_pdf_signing_thumbprint(&thumbprint, &certificates);
    let certificate = certificates
        .into_iter()
        .find(|certificate| {
            certificate
                .thumbprint
                .eq_ignore_ascii_case(&effective_thumbprint)
                && certificate.pdf_signing_capable
        })
        .ok_or_else(|| {
            anyhow::anyhow!("Chứng thư đã chọn không cho phép ký số tài liệu PDF, đã hết hạn hoặc thiếu khóa riêng.")
        })?;
    let (prepared, placeholder_bytes) = prepare_visible_windows_signature(
        &signing_base,
        &certificate.subject,
        &certificate.issuer,
        appearance_style,
        position,
        page_target,
    )?;
    let revision = prepare_pdf_signing_revision(
        prepared.prepared_pdf(),
        signing_base.len(),
        &signing_base,
        placeholder_bytes,
    )?;
    let work_dir =
        std::env::temp_dir().join(format!("linguahub-pdf-sign-{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&work_dir)?;
    let content_path = work_dir.join("bytes-to-sign.bin");
    let cms_path = work_dir.join("signature.p7s");
    let operation = (|| -> anyhow::Result<Vec<u8>> {
        fs::write(&content_path, &revision.bytes_to_sign)?;
        const SCRIPT: &str = r#"
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false)
try {
  Add-Type -AssemblyName System.Security.Cryptography.Pkcs -ErrorAction Stop
} catch {
  # Windows PowerShell 5.1 exposes SignedCms through System.Security.dll.
  Add-Type -AssemblyName System.Security -ErrorAction Stop
}
$store = [System.Security.Cryptography.X509Certificates.X509Store]::new(
  [System.Security.Cryptography.X509Certificates.StoreName]::My,
  [System.Security.Cryptography.X509Certificates.StoreLocation]::CurrentUser
)
$store.Open([System.Security.Cryptography.X509Certificates.OpenFlags]::ReadOnly)
try {
  $thumbprint = ($env:LH_CERT_THUMBPRINT -replace '\s', '').ToUpperInvariant()
  $certificate = $store.Certificates | Where-Object { $_.Thumbprint -eq $thumbprint -and $_.HasPrivateKey } | Select-Object -First 1
  if ($null -eq $certificate) { throw 'Không tìm thấy chứng thư có khóa riêng trong Windows.' }
  $now = [DateTime]::Now
  if ($certificate.NotBefore -gt $now -or $certificate.NotAfter -le $now) {
    throw 'Chứng thư Windows chưa có hiệu lực hoặc đã hết hạn.'
  }
  $content = [System.IO.File]::ReadAllBytes($env:LH_CMS_INPUT)
  $contentInfo = [System.Security.Cryptography.Pkcs.ContentInfo]::new($content)
  $signedCms = [System.Security.Cryptography.Pkcs.SignedCms]::new($contentInfo, $true)
  $cmsSigner = [System.Security.Cryptography.Pkcs.CmsSigner]::new($certificate)
  $cmsSigner.DigestAlgorithm = [System.Security.Cryptography.Oid]::new('2.16.840.1.101.3.4.2.1')
  $cmsSigner.IncludeOption = [System.Security.Cryptography.X509Certificates.X509IncludeOption]::EndCertOnly
  $signedCms.ComputeSignature($cmsSigner, $false)
  $signedCms.CheckSignature($true)
  [System.IO.File]::WriteAllBytes($env:LH_CMS_OUTPUT, $signedCms.Encode())
} finally {
  $store.Close()
}
"#;
        let output = std::process::Command::new("powershell.exe")
            // Do not use -NonInteractive here: smart-card/CNG providers may need to show
            // their own PIN dialog while keeping the private key inside Windows.
            .args(["-NoProfile", "-STA", "-Command", SCRIPT])
            .env("LH_CERT_THUMBPRINT", &effective_thumbprint)
            .env("LH_CMS_INPUT", &content_path)
            .env("LH_CMS_OUTPUT", &cms_path)
            .creation_flags(0x08000000)
            .output()?;
        anyhow::ensure!(
            output.status.success(),
            "Windows không ký được PDF: {}",
            powershell_error(&output)
        );
        let cms = fs::read(&cms_path)?;
        anyhow::ensure!(!cms.is_empty(), "Windows trả về chữ ký rỗng.");
        revision.finalize(&cms)
    })();
    let _ = fs::remove_dir_all(&work_dir);
    operation
}

#[cfg(not(windows))]
fn sign_pdf_bytes_with_windows_certificate(
    _pdf_bytes: &[u8],
    _certificate_thumbprint: &str,
    _appearance_style: PdfSignatureAppearance,
    _position: Option<PdfSignaturePosition>,
    _page_target: PdfSignaturePage,
) -> anyhow::Result<Vec<u8>> {
    anyhow::bail!("Chỉ hỗ trợ ký số bằng chứng thư Windows trên máy Windows.")
}

fn atomic_replace_file(path: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let id = uuid::Uuid::new_v4();
    let temp = parent.join(format!(".linguahub-signed-{id}.tmp"));
    let backup = parent.join(format!(".linguahub-backup-{id}.tmp"));
    fs::write(&temp, bytes)?;
    let had_old_file = path.exists();
    if had_old_file {
        if let Err(error) = fs::rename(path, &backup) {
            let _ = fs::remove_file(&temp);
            return Err(error.into());
        }
    }
    if let Err(error) = fs::rename(&temp, path) {
        if had_old_file {
            let _ = fs::rename(&backup, path);
        }
        let _ = fs::remove_file(&temp);
        return Err(error.into());
    }
    if had_old_file {
        let _ = fs::remove_file(&backup);
    }
    Ok(())
}

fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

fn find_last_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .rposition(|window| window == needle)
}

fn skip_pdf_whitespace(bytes: &[u8], cursor: &mut usize) {
    while bytes
        .get(*cursor)
        .is_some_and(|byte| matches!(byte, b' ' | b'\t' | b'\r' | b'\n' | 0x0c | 0x00))
    {
        *cursor += 1;
    }
}

fn read_pdf_unsigned(bytes: &[u8], cursor: &mut usize) -> Option<u64> {
    skip_pdf_whitespace(bytes, cursor);
    let start = *cursor;
    while bytes.get(*cursor).is_some_and(u8::is_ascii_digit) {
        *cursor += 1;
    }
    if *cursor == start {
        return None;
    }
    std::str::from_utf8(&bytes[start..*cursor])
        .ok()?
        .parse()
        .ok()
}

fn parse_pdf_reference_after(bytes: &[u8], key: &[u8]) -> Option<(u64, u64)> {
    let mut cursor = find_last_bytes(bytes, key)?.checked_add(key.len())?;
    let object = read_pdf_unsigned(bytes, &mut cursor)?;
    let generation = read_pdf_unsigned(bytes, &mut cursor)?;
    skip_pdf_whitespace(bytes, &mut cursor);
    (bytes.get(cursor) == Some(&b'R')).then_some((object, generation))
}

fn parse_pdf_unsigned_after(bytes: &[u8], key: &[u8]) -> Option<u64> {
    let mut cursor = find_last_bytes(bytes, key)?.checked_add(key.len())?;
    read_pdf_unsigned(bytes, &mut cursor)
}

fn parse_pdf_array_after<'a>(bytes: &'a [u8], key: &[u8]) -> Option<&'a [u8]> {
    let mut cursor = find_last_bytes(bytes, key)?.checked_add(key.len())?;
    skip_pdf_whitespace(bytes, &mut cursor);
    if bytes.get(cursor) != Some(&b'[') {
        return None;
    }
    let end = find_bytes(&bytes[cursor..], b"]")?.checked_add(cursor)?;
    Some(&bytes[cursor..=end])
}

fn classic_xref_has_entries(section: &[u8]) -> bool {
    let trailer = find_bytes(section, b"trailer").unwrap_or(section.len());
    let Some(mut cursor) = find_bytes(section, b"xref").map(|value| value + b"xref".len()) else {
        return false;
    };
    while cursor < trailer {
        skip_pdf_whitespace(section, &mut cursor);
        if cursor >= trailer {
            break;
        }
        let Some(_first_object) = read_pdf_unsigned(section, &mut cursor) else {
            return false;
        };
        let Some(count) = read_pdf_unsigned(section, &mut cursor) else {
            return false;
        };
        if count > 0 {
            return true;
        }
        while cursor < trailer && !matches!(section[cursor], b'\r' | b'\n') {
            cursor += 1;
        }
    }
    false
}

/// Add a no-content xref-table revision before external signing. Some Office PDFs
/// use hybrid xref tables (`/XRefStm`) and end with an empty revision. For those,
/// copy the populated xref table into a fresh snapshot so the signer sees the true
/// object count and the PDF reader can retain the compressed-object index.
fn append_pdf_xref_revision(pdf: &[u8]) -> anyhow::Result<Vec<u8>> {
    anyhow::ensure!(
        pdf.starts_with(b"%PDF-"),
        "Tệp nguồn không phải PDF hợp lệ."
    );
    let startxref_marker = find_last_bytes(pdf, b"startxref")
        .ok_or_else(|| anyhow::anyhow!("Không tìm thấy startxref trong PDF."))?;
    let mut offset_cursor = startxref_marker + b"startxref".len();
    let previous_xref = read_pdf_unsigned(pdf, &mut offset_cursor)
        .ok_or_else(|| anyhow::anyhow!("Không đọc được vị trí xref cuối của PDF."))?;
    let previous_xref_index = usize::try_from(previous_xref)
        .map_err(|_| anyhow::anyhow!("Vị trí xref của PDF vượt giới hạn."))?;
    anyhow::ensure!(
        previous_xref_index > 0 && previous_xref_index < startxref_marker,
        "Vị trí xref cuối của PDF không hợp lệ."
    );

    let xref_section = &pdf[previous_xref_index..startxref_marker];
    let dictionary_region = if xref_section.starts_with(b"xref") {
        let trailer = find_last_bytes(xref_section, b"trailer")
            .ok_or_else(|| anyhow::anyhow!("PDF có xref bảng nhưng thiếu trailer."))?;
        &xref_section[trailer + b"trailer".len()..]
    } else if let Some(stream) = find_bytes(xref_section, b"\r\nstream") {
        &xref_section[..stream]
    } else if let Some(stream) = find_bytes(xref_section, b"\nstream") {
        &xref_section[..stream]
    } else {
        xref_section
    };
    let (root_object, root_generation) = parse_pdf_reference_after(dictionary_region, b"/Root")
        .ok_or_else(|| anyhow::anyhow!("Không đọc được /Root từ trailer PDF."))?;
    let size = parse_pdf_unsigned_after(dictionary_region, b"/Size")
        .ok_or_else(|| anyhow::anyhow!("Không đọc được /Size từ trailer PDF."))?;
    anyhow::ensure!(
        size > root_object,
        "Kích thước object trong trailer PDF không hợp lệ."
    );

    let hybrid_xref_stream = parse_pdf_unsigned_after(dictionary_region, b"/XRefStm");
    let needs_hybrid_snapshot = xref_section.starts_with(b"xref")
        && (hybrid_xref_stream.is_some() || !classic_xref_has_entries(xref_section));

    let mut normalized = Vec::with_capacity(pdf.len() + 2048);
    normalized.extend_from_slice(pdf);
    if !normalized.ends_with(b"\n") && !normalized.ends_with(b"\r") {
        normalized.push(b'\n');
    }

    if needs_hybrid_snapshot {
        let mut candidate_offset = previous_xref_index;
        let mut candidate_stream = hybrid_xref_stream;
        let (entries, info, id) = loop {
            let section_and_trailer = pdf
                .get(candidate_offset..)
                .ok_or_else(|| anyhow::anyhow!("Vị trí xref trong PDF không hợp lệ."))?;
            anyhow::ensure!(
                section_and_trailer.starts_with(b"xref"),
                "Không thể chuẩn hóa PDF: cần một xref bảng cổ điển."
            );
            let trailer_start = find_bytes(section_and_trailer, b"trailer")
                .ok_or_else(|| anyhow::anyhow!("PDF có xref bảng nhưng thiếu trailer."))?;
            let section = &section_and_trailer[..trailer_start];
            let dict_start = trailer_start + b"trailer".len();
            let startxref_rel = find_bytes(&section_and_trailer[dict_start..], b"startxref")
                .ok_or_else(|| anyhow::anyhow!("Trailer PDF thiếu startxref."))?;
            let candidate_dict = &section_and_trailer[dict_start..dict_start + startxref_rel];
            if candidate_stream.is_none() {
                candidate_stream = parse_pdf_unsigned_after(candidate_dict, b"/XRefStm");
            }
            let info = parse_pdf_reference_after(candidate_dict, b"/Info");
            let id = parse_pdf_array_after(candidate_dict, b"/ID");
            if classic_xref_has_entries(section) {
                break ((candidate_offset, trailer_start), info, id);
            }
            let previous = parse_pdf_unsigned_after(candidate_dict, b"/Prev")
                .ok_or_else(|| anyhow::anyhow!("PDF có xref rỗng nhưng thiếu /Prev."))?;
            candidate_offset = usize::try_from(previous)
                .map_err(|_| anyhow::anyhow!("Vị trí /Prev của PDF vượt giới hạn."))?;
            anyhow::ensure!(
                candidate_offset < previous_xref_index,
                "Vị trí /Prev của PDF không hợp lệ."
            );
        };
        let entries_start = entries.0;
        let entries_end = entries.0 + entries.1;
        let xref_offset = normalized.len();
        normalized.extend_from_slice(&pdf[entries_start..entries_end]);
        if !normalized.ends_with(b"\n") && !normalized.ends_with(b"\r") {
            normalized.push(b'\n');
        }
        let normalized_xref = u64::try_from(xref_offset)
            .map_err(|_| anyhow::anyhow!("PDF vượt giới hạn kích thước."))?;
        let info_entry = info
            .map(|(object, generation)| format!(" /Info {object} {generation} R"))
            .unwrap_or_default();
        let id_entry = id
            .map(|value| format!(" /ID {}", String::from_utf8_lossy(value)))
            .unwrap_or_default();
        let xref_stream_entry = candidate_stream
            .map(|offset| format!(" /XRefStm {offset}"))
            .unwrap_or_default();
        let trailer = format!(
            "trailer\n<< /Size {size} /Root {root_object} {root_generation} R{info_entry}{id_entry}{xref_stream_entry} >>\nstartxref\n{normalized_xref}\n%%EOF\n"
        );
        normalized.extend_from_slice(trailer.as_bytes());
        return Ok(normalized);
    }

    let normalized_xref = normalized.len();
    let normalized_xref = u64::try_from(normalized_xref)
        .map_err(|_| anyhow::anyhow!("PDF vượt giới hạn kích thước."))?;
    let revision = format!(
        "xref\n0 1\n0000000000 65535 f \ntrailer\n<< /Size {size} /Root {root_object} {root_generation} R /Prev {previous_xref} >>\nstartxref\n{normalized_xref}\n%%EOF\n"
    );
    normalized.extend_from_slice(revision.as_bytes());
    Ok(normalized)
}

struct PdfSigningRevision {
    pdf: Vec<u8>,
    contents_hex: Range<usize>,
    bytes_to_sign: Vec<u8>,
}

impl PdfSigningRevision {
    fn finalize(mut self, cms: &[u8]) -> anyhow::Result<Vec<u8>> {
        anyhow::ensure!(
            cms.len() >= 2 && cms[0] == 0x30,
            "Windows không trả về chữ ký CMS hợp lệ."
        );
        let placeholder_len = self.contents_hex.len() / 2;
        anyhow::ensure!(
            cms.len() <= placeholder_len,
            "Chữ ký Windows dài hơn vùng PDF đã dự trữ."
        );
        self.pdf[self.contents_hex.clone()].fill(b'0');
        for (index, byte) in cms.iter().enumerate() {
            let encoded = format!("{byte:02X}");
            let start = self.contents_hex.start + index * 2;
            self.pdf[start..start + 2].copy_from_slice(encoded.as_bytes());
        }
        Ok(self.pdf)
    }
}

fn find_pdf_object_headers(
    bytes: &[u8],
    start: usize,
    end: usize,
) -> Vec<(usize, u64, u64, usize)> {
    let mut headers = Vec::new();
    let mut line_start = start;
    while line_start < end {
        let line_end = bytes[line_start..end]
            .iter()
            .position(|byte| *byte == b'\n')
            .map(|index| line_start + index)
            .unwrap_or(end);
        let line = bytes[line_start..line_end]
            .strip_suffix(b"\r")
            .unwrap_or(&bytes[line_start..line_end]);
        let mut fields = line
            .split(|byte| byte.is_ascii_whitespace())
            .filter(|field| !field.is_empty());
        if let (Some(object), Some(generation), Some(marker), None) =
            (fields.next(), fields.next(), fields.next(), fields.next())
        {
            if marker == b"obj" {
                if let (Ok(object), Ok(generation)) = (
                    std::str::from_utf8(object)
                        .unwrap_or_default()
                        .parse::<u64>(),
                    std::str::from_utf8(generation)
                        .unwrap_or_default()
                        .parse::<u64>(),
                ) {
                    headers.push((line_start, object, generation, (line_end + 1).min(end)));
                }
            }
        }
        if line_end == end {
            break;
        }
        line_start = line_end + 1;
    }
    headers
}

fn prepare_visible_windows_signature(
    pdf: &[u8],
    signer_name: &str,
    issuer: &str,
    appearance_style: PdfSignatureAppearance,
    position: Option<PdfSignaturePosition>,
    page_target: PdfSignaturePage,
) -> anyhow::Result<(oxidize_pdf::signatures::PreparedSignature, usize)> {
    use oxidize_pdf::signatures::{
        prepare_incremental_signature_with_appearance, SignatureAppearance,
        SignaturePreparationOptions, SignatureRect, SignatureTarget,
    };

    let reader = oxidize_pdf::parser::PdfReader::new(std::io::Cursor::new(pdf))?;
    let document = oxidize_pdf::parser::PdfDocument::new(reader);
    let page_count = document.page_count()?.max(1);
    let target_idx = resolve_signature_page_index(page_target, page_count);
    let page = document.get_page(target_idx)?;
    let [left, bottom, right, top] = page.crop_box.unwrap_or(page.media_box);
    let margin = 18.0_f64.min((right - left).min(top - bottom) * 0.05);
    let available_width = (right - left - margin * 2.0).max(1.0);
    let available_height = (top - bottom - margin * 2.0).max(1.0);
    let (desired_width, desired_height): (f64, f64) = match appearance_style {
        PdfSignatureAppearance::CompactRight => (115.0, 36.0),
        PdfSignatureAppearance::DetailedLeft => (220.0, 99.0),
    };
    let scale = (available_width / desired_width)
        .min(available_height / desired_height)
        .min(1.0);
    let signature_width = desired_width * scale;
    let signature_height = desired_height * scale;
    let position = position.unwrap_or(match appearance_style {
        PdfSignatureAppearance::CompactRight => PdfSignaturePosition::TopRight,
        PdfSignatureAppearance::DetailedLeft => PdfSignaturePosition::TopLeft,
    });
    let signature_left = match position {
        PdfSignaturePosition::TopLeft | PdfSignaturePosition::BottomLeft => left + margin,
        PdfSignaturePosition::TopRight | PdfSignaturePosition::BottomRight => {
            right - margin - signature_width
        }
    };
    let signature_bottom = match position {
        PdfSignaturePosition::TopLeft | PdfSignaturePosition::TopRight => {
            top - margin - signature_height
        }
        PdfSignaturePosition::BottomLeft | PdfSignaturePosition::BottomRight => bottom + margin,
    };
    let mut options = SignaturePreparationOptions::invisible("LinguaHubSignature");
    options.target = SignatureTarget::New {
        field_name: format!("LinguaHubSignature-{}", uuid::Uuid::new_v4()),
        page_index: target_idx as usize,
        rect: Some(SignatureRect {
            left: signature_left,
            bottom: signature_bottom,
            right: signature_left + signature_width,
            top: signature_bottom + signature_height,
        }),
    };
    let signing_date = chrono::Local::now()
        .format("%Y-%m-%d %H:%M:%S %:z")
        .to_string();
    options.signing_time = Some(chrono::Local::now().format("D:%Y%m%d%H%M%S%z").to_string());
    let display_name = certificate_common_name(signer_name);
    let visible_display_name = readable_signer_display_name(&display_name);
    let name_bytes: Vec<u8> = [0xfe, 0xff]
        .into_iter()
        .chain(signer_name.encode_utf16().flat_map(u16::to_be_bytes))
        .collect();
    options.additional_signature_entries.insert(
        "Name".into(),
        oxidize_pdf::parser::objects::PdfObject::String(
            oxidize_pdf::parser::objects::PdfString::new(name_bytes),
        ),
    );
    #[cfg(windows)]
    let detailed_watermark = if appearance_style == PdfSignatureAppearance::DetailedLeft {
        render_detailed_signature_watermark(
            &visible_display_name,
            &signing_date,
            &certificate_common_name(issuer),
            page_count,
        )
        .ok()
    } else {
        None
    };
    #[cfg(not(windows))]
    let detailed_watermark: Option<oxidize_pdf::signatures::SignatureWatermark> = None;

    let (appearance_signer, appearance_date, text) = match appearance_style {
        PdfSignatureAppearance::CompactRight => (
            Some(winansi_signature_name(&compact_signature_name(
                &visible_display_name,
            ))),
            Some(signing_date.clone()),
            vec![format!("Trang / Page: 1/{page_count}")],
        ),
        PdfSignatureAppearance::DetailedLeft if detailed_watermark.is_some() => {
            (None, None, Vec::new())
        }
        PdfSignatureAppearance::DetailedLeft => (
            Some(winansi_signature_name(&visible_display_name)),
            Some(signing_date.clone()),
            vec![
                "Digitally signed via Windows".to_owned(),
                format!("Issuer: {}", certificate_common_name(issuer)),
                "Application: LinguaHub Office".to_owned(),
                format!("Trang / Page: 1/{page_count}"),
            ],
        ),
    };
    let appearance = SignatureAppearance {
        signer_name: appearance_signer,
        signing_date: appearance_date,
        text,
        watermark: detailed_watermark,
        ..Default::default()
    };
    let prepared = prepare_incremental_signature_with_appearance(pdf, &options, &appearance)
        .map_err(|error| anyhow::anyhow!("Không chuẩn bị được chữ ký PDF: {error}"))?;
    Ok((prepared, options.placeholder_bytes))
}

fn certificate_common_name(distinguished_name: &str) -> String {
    let common_name = distinguished_name
        .split(|character| character == ',' || character == '/')
        .filter_map(|attribute| {
            let (key, value) = attribute.trim().split_once('=')?;
            key.trim()
                .eq_ignore_ascii_case("CN")
                .then_some(value.trim())
        })
        .find(|value| !value.is_empty());
    common_name
        .unwrap_or(distinguished_name.trim())
        .chars()
        .take(80)
        .collect()
}

/// Adds spaces at lowercase-to-uppercase word boundaries in the visible name,
/// while leaving the certificate label after " - " intact.
fn readable_signer_display_name(name: &str) -> String {
    fn split_camel_case(value: &str) -> String {
        let mut result = String::with_capacity(value.len() + 4);
        let mut previous = None;
        for character in value.chars() {
            if character.is_uppercase() && previous.is_some_and(|prior: char| prior.is_lowercase())
            {
                result.push(' ');
            }
            result.push(character);
            previous = Some(character);
        }
        result
    }

    if let Some((identity, certificate_label)) = name.rsplit_once(" - ") {
        format!("{} - {certificate_label}", split_camel_case(identity))
    } else {
        split_camel_case(name)
    }
}

fn compact_signature_name(name: &str) -> String {
    let name = certificate_common_name(name);
    if let Some((signer, certificate_label)) = name.rsplit_once(" - ") {
        if certificate_label
            .to_ascii_lowercase()
            .starts_with("linguahub")
            && !signer.trim().is_empty()
        {
            return signer.trim().to_owned();
        }
    }
    name
}

fn winansi_signature_name(name: &str) -> String {
    if name.chars().all(|character| {
        character.is_ascii()
            || (('\u{00a0}'..='\u{00ff}').contains(&character) && !character.is_control())
    }) {
        name.to_owned()
    } else {
        "Windows digital signature".to_owned()
    }
}

#[cfg(windows)]
fn render_detailed_signature_watermark(
    signer_name: &str,
    signing_date: &str,
    issuer: &str,
    page_count: u32,
) -> anyhow::Result<oxidize_pdf::signatures::SignatureWatermark> {
    use std::os::windows::process::CommandExt;

    const WIDTH: u32 = 800;
    const HEIGHT: u32 = 360;
    let output_path = std::env::temp_dir().join(format!(
        "linguahub-signature-stamp-{}.rgb",
        uuid::Uuid::new_v4()
    ));
    const SCRIPT: &str = r#"
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing -ErrorAction Stop
$width = 800
$height = 360
$bitmap = [System.Drawing.Bitmap]::new(
  $width, $height, [System.Drawing.Imaging.PixelFormat]::Format24bppRgb
)
$graphics = [System.Drawing.Graphics]::FromImage($bitmap)
$graphics.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
$graphics.TextRenderingHint = [System.Drawing.Text.TextRenderingHint]::AntiAliasGridFit
$graphics.Clear([System.Drawing.Color]::White)
$format = [System.Drawing.StringFormat]::new()
$format.Trimming = [System.Drawing.StringTrimming]::EllipsisCharacter
$format.LineAlignment = [System.Drawing.StringAlignment]::Center
$leftFormat = [System.Drawing.StringFormat]::new()
$leftFormat.Trimming = [System.Drawing.StringTrimming]::EllipsisCharacter
$leftFormat.LineAlignment = [System.Drawing.StringAlignment]::Near
$leftFormat.Alignment = [System.Drawing.StringAlignment]::Near
$singleLineFormat = [System.Drawing.StringFormat]::new()
$singleLineFormat.Trimming = [System.Drawing.StringTrimming]::EllipsisCharacter
$singleLineFormat.LineAlignment = [System.Drawing.StringAlignment]::Center
$singleLineFormat.FormatFlags = [System.Drawing.StringFormatFlags]::NoWrap
$ink = [System.Drawing.SolidBrush]::new([System.Drawing.Color]::FromArgb(26, 32, 39))
$muted = [System.Drawing.SolidBrush]::new([System.Drawing.Color]::FromArgb(58, 66, 75))
$divider = [System.Drawing.Pen]::new([System.Drawing.Color]::FromArgb(184, 192, 199), 2)
$titleFont = [System.Drawing.Font]::new('Segoe UI', 29, [System.Drawing.FontStyle]::Bold, [System.Drawing.GraphicsUnit]::Pixel)
$detailFont = [System.Drawing.Font]::new('Segoe UI', 25, [System.Drawing.FontStyle]::Regular, [System.Drawing.GraphicsUnit]::Pixel)
$nameRect = [System.Drawing.RectangleF]::new(24, 32, 338, 294)
$nameFormat = [System.Drawing.StringFormat]::new($format)
$nameFormat.Alignment = [System.Drawing.StringAlignment]::Center
$nameSize = 52
do {
  $nameFont = [System.Drawing.Font]::new('Segoe UI', $nameSize, [System.Drawing.FontStyle]::Bold, [System.Drawing.GraphicsUnit]::Pixel)
  $measured = $graphics.MeasureString($env:LH_STAMP_SIGNER, $nameFont, [int]$nameRect.Width)
  if ($measured.Height -le $nameRect.Height -or $nameSize -le 24) { break }
  $nameFont.Dispose()
  $nameSize -= 2
} while ($true)
$graphics.DrawLine($divider, 380, 42, 380, $height - 42)
$graphics.DrawString($env:LH_STAMP_SIGNER, $nameFont, $ink, $nameRect, $nameFormat)
$graphics.DrawString('Digitally signed', $titleFont, $ink, [System.Drawing.RectangleF]::new(407, 48, 369, 44), $singleLineFormat)
$graphics.DrawString(('Date: ' + $env:LH_STAMP_DATE), $detailFont, $muted, [System.Drawing.RectangleF]::new(407, 103, 369, 58), $leftFormat)
$graphics.DrawString(('Issuer: ' + $env:LH_STAMP_ISSUER), $detailFont, $muted, [System.Drawing.RectangleF]::new(407, 171, 369, 102), $leftFormat)
$graphics.DrawString(('Page 1 / ' + $env:LH_STAMP_PAGE), $detailFont, $muted, [System.Drawing.RectangleF]::new(407, 288, 369, 42), $singleLineFormat)
$rectangle = [System.Drawing.Rectangle]::new(0, 0, $width, $height)
$locked = $bitmap.LockBits(
  $rectangle, [System.Drawing.Imaging.ImageLockMode]::ReadOnly,
  [System.Drawing.Imaging.PixelFormat]::Format24bppRgb
)
$stride = $locked.Stride
try {
  $bgr = [byte[]]::new($stride * $height)
  [System.Runtime.InteropServices.Marshal]::Copy($locked.Scan0, $bgr, 0, $bgr.Length)
} finally {
  $bitmap.UnlockBits($locked)
  $graphics.Dispose()
  $bitmap.Dispose()
}
$rgb = [byte[]]::new($width * $height * 3)
for ($y = 0; $y -lt $height; $y++) {
  $sourceRow = $y * $stride
  for ($x = 0; $x -lt $width; $x++) {
    $source = $sourceRow + ($x * 3)
    $target = (($y * $width) + $x) * 3
    $rgb[$target] = $bgr[$source + 2]
    $rgb[$target + 1] = $bgr[$source + 1]
    $rgb[$target + 2] = $bgr[$source]
  }
}
[System.IO.File]::WriteAllBytes($env:LH_STAMP_OUTPUT, $rgb)
"#;

    let operation = (|| -> anyhow::Result<Vec<u8>> {
        let output = std::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-STA", "-Command", SCRIPT])
            .env("LH_STAMP_SIGNER", signer_name)
            .env("LH_STAMP_DATE", signing_date)
            .env("LH_STAMP_ISSUER", issuer)
            .env("LH_STAMP_PAGE", page_count.to_string())
            .env("LH_STAMP_OUTPUT", &output_path)
            .creation_flags(0x08000000)
            .output()?;
        anyhow::ensure!(
            output.status.success(),
            "Không tạo được mẫu chữ ký chi tiết: {}",
            powershell_error(&output)
        );
        let rgb = fs::read(&output_path)?;
        anyhow::ensure!(
            rgb.len() == WIDTH as usize * HEIGHT as usize * 3,
            "Ảnh chữ ký Windows không đúng kích thước RGB."
        );
        Ok(rgb)
    })();
    let _ = fs::remove_file(&output_path);
    Ok(oxidize_pdf::signatures::SignatureWatermark {
        width: WIDTH,
        height: HEIGHT,
        rgb: operation?,
        opacity: 1.0,
    })
}

fn prepare_pdf_signing_revision(
    prepared_pdf: &[u8],
    base_len: usize,
    signing_base: &[u8],
    placeholder_bytes: usize,
) -> anyhow::Result<PdfSigningRevision> {
    anyhow::ensure!(
        prepared_pdf.len() > base_len,
        "Bản PDF chờ ký không có phần cập nhật."
    );
    let xref_marker = find_last_bytes(prepared_pdf, b"startxref")
        .ok_or_else(|| anyhow::anyhow!("Không tìm thấy xref của bản PDF chờ ký."))?;
    let mut xref_cursor = xref_marker + b"startxref".len();
    let xref_offset = usize::try_from(
        read_pdf_unsigned(prepared_pdf, &mut xref_cursor)
            .ok_or_else(|| anyhow::anyhow!("Không đọc được xref của bản PDF chờ ký."))?,
    )?;
    anyhow::ensure!(
        xref_offset >= base_len && xref_offset < prepared_pdf.len(),
        "Vị trí xref của bản PDF chờ ký không hợp lệ."
    );

    let (root_object, root_generation, base_size, previous_xref, info, id) =
        pdf_trailer_metadata(signing_base)?;
    let original_headers = find_pdf_object_headers(prepared_pdf, base_len, xref_offset);
    anyhow::ensure!(
        !original_headers.is_empty(),
        "Không tìm thấy đối tượng chữ ký trong phần PDF được nối thêm."
    );
    let mut signature_id = None;
    let mut field_id = None;
    for (index, (offset, object, generation, body_start)) in original_headers.iter().enumerate() {
        let body_end = original_headers
            .get(index + 1)
            .map(|header| header.0)
            .unwrap_or(xref_offset);
        let body = &prepared_pdf[*body_start..body_end];
        if find_bytes(body, b"/ByteRange").is_some() && find_bytes(body, b"/Contents").is_some() {
            signature_id = Some((*object, *generation, *offset));
        } else if find_bytes(body, b"/FT").is_some()
            && find_bytes(body, b"/Sig").is_some()
            && find_bytes(body, b"/Widget").is_some()
        {
            field_id = Some((*object, *generation, *offset));
        }
    }
    let (old_signature, signature_generation, _) =
        signature_id.ok_or_else(|| anyhow::anyhow!("Không tìm được đối tượng chữ ký PDF."))?;
    let (old_field, field_generation, _) =
        field_id.ok_or_else(|| anyhow::anyhow!("Không tìm được trường ký PDF."))?;
    anyhow::ensure!(
        signature_generation == 0 && field_generation == 0 && base_size > 0,
        "Không thể chuẩn hóa số đối tượng của trường ký PDF."
    );

    // The signer parser may recover only the uncompressed objects in an Office
    // hybrid-xref PDF. The appearance can also add image/form objects which
    // are not all part of `allocated`; start remapped signature objects above
    // every object emitted by the appearance writer to avoid colliding with them.
    let mut allocated = vec![old_signature, old_field];
    let headers = find_pdf_object_headers(prepared_pdf, base_len, xref_offset);
    for (index, &(_, object, generation, body_start)) in headers.iter().enumerate() {
        let end = headers
            .get(index + 1)
            .map_or(xref_offset, |header| header.0);
        let body = &prepared_pdf[body_start..end];
        if old_field.checked_add(1) == Some(object)
            && generation == 0
            && find_bytes(body, b"/Subtype /Form").is_some()
        {
            allocated.push(object);
        }
    }
    let highest_prepared_object = original_headers
        .iter()
        .map(|(_, object, _, _)| *object)
        .max()
        .unwrap_or(0);
    let first = base_size.max(highest_prepared_object.saturating_add(1));
    let size = first
        .checked_add(allocated.len() as u64)
        .ok_or_else(|| anyhow::anyhow!("Số đối tượng PDF đã vượt giới hạn."))?;
    let mut updated = prepared_pdf[base_len..xref_offset].to_vec();
    for (index, old) in allocated.into_iter().enumerate() {
        let new = first + index as u64;
        for suffix in ["obj", "R"] {
            let pattern = regex::bytes::Regex::new(&format!(r"(^|[\s\[]){} 0 {}\b", old, suffix))?;
            let replacement = format!("${{1}}{new} 0 {suffix}");
            updated = pattern
                .replace_all(&updated, replacement.as_bytes())
                .into_owned();
        }
    }
    let mut pdf = prepared_pdf[..base_len].to_vec();
    pdf.extend_from_slice(&updated);

    let changed_objects = find_pdf_object_headers(&pdf, base_len, pdf.len());
    anyhow::ensure!(!changed_objects.is_empty(), "Phần chữ ký PDF bị rỗng.");
    let mut entries = changed_objects
        .iter()
        .map(|(offset, object, generation, _)| (*object, *generation, *offset as u64))
        .collect::<Vec<_>>();
    entries.sort_by_key(|entry| entry.0);
    let duplicate_headers = entries
        .windows(2)
        .filter(|pair| pair[0].0 == pair[1].0)
        .map(|pair| (pair[0].0, pair[0].2, pair[1].2))
        .collect::<Vec<_>>();
    anyhow::ensure!(
        duplicate_headers.is_empty(),
        "Phần chữ ký PDF có số đối tượng trùng nhau: {duplicate_headers:?}"
    );

    if !pdf.ends_with(b"\n") && !pdf.ends_with(b"\r") {
        pdf.push(b'\n');
    }
    let current_xref =
        u64::try_from(pdf.len()).map_err(|_| anyhow::anyhow!("PDF vượt giới hạn kích thước."))?;
    pdf.extend_from_slice(b"xref\n");
    let mut index = 0;
    while index < entries.len() {
        let first = index;
        while index + 1 < entries.len() && entries[index + 1].0 == entries[index].0 + 1 {
            index += 1;
        }
        pdf.extend_from_slice(format!("{} {}\n", entries[first].0, index - first + 1).as_bytes());
        for (_, generation, offset) in &entries[first..=index] {
            anyhow::ensure!(*offset <= 9_999_999_999, "PDF vượt giới hạn kích thước.");
            pdf.extend_from_slice(format!("{offset:010} {generation:05} n \n").as_bytes());
        }
        index += 1;
    }
    let info_entry = info
        .map(|(object, generation)| format!(" /Info {object} {generation} R"))
        .unwrap_or_default();
    let id_entry = id
        .map(|value| format!(" /ID {}", String::from_utf8_lossy(value)))
        .unwrap_or_default();
    let trailer = format!(
        "trailer\n<< /Size {size} /Root {root_object} {root_generation} R /Prev {previous_xref}{info_entry}{id_entry} >>\nstartxref\n{current_xref}\n%%EOF\n"
    );
    pdf.extend_from_slice(trailer.as_bytes());

    let marker = format!("<{}>", "A5".repeat(placeholder_bytes));
    let contents_start = find_bytes(&pdf[base_len..], marker.as_bytes())
        .map(|offset| base_len + offset)
        .ok_or_else(|| anyhow::anyhow!("Không tìm thấy vùng dành cho chữ ký CMS."))?;
    let contents_end = contents_start + marker.len();
    let byte_range_marker = find_bytes(&pdf[base_len..contents_start], b"/ByteRange")
        .map(|offset| base_len + offset)
        .ok_or_else(|| anyhow::anyhow!("Không tìm thấy ByteRange trong trường ký."))?;
    let array_start = find_bytes(&pdf[byte_range_marker..contents_start], b"[")
        .map(|offset| byte_range_marker + offset)
        .ok_or_else(|| anyhow::anyhow!("ByteRange PDF không hợp lệ."))?;
    let array_end = find_bytes(&pdf[array_start..contents_start], b"]")
        .map(|offset| array_start + offset)
        .ok_or_else(|| anyhow::anyhow!("ByteRange PDF không hợp lệ."))?;
    let byte_range = format!(
        "[0 {contents_start:019} {contents_end:019} {:019}]",
        pdf.len() - contents_end
    );
    anyhow::ensure!(
        byte_range.len() == array_end + 1 - array_start,
        "Độ dài ByteRange PDF thay đổi ngoài dự kiến."
    );
    pdf[array_start..=array_end].copy_from_slice(byte_range.as_bytes());

    let contents_hex = contents_start + 1..contents_end - 1;
    let mut bytes_to_sign = Vec::with_capacity(pdf.len() - contents_hex.len() - 2);
    bytes_to_sign.extend_from_slice(&pdf[..contents_start]);
    bytes_to_sign.extend_from_slice(&pdf[contents_end..]);
    Ok(PdfSigningRevision {
        pdf,
        contents_hex,
        bytes_to_sign,
    })
}

fn pdf_trailer_metadata(
    pdf: &[u8],
) -> anyhow::Result<(u64, u64, u64, u64, Option<(u64, u64)>, Option<&[u8]>)> {
    let marker = find_last_bytes(pdf, b"startxref")
        .ok_or_else(|| anyhow::anyhow!("Không tìm thấy startxref trong PDF."))?;
    let mut cursor = marker + b"startxref".len();
    let xref = read_pdf_unsigned(pdf, &mut cursor)
        .ok_or_else(|| anyhow::anyhow!("Không đọc được startxref trong PDF."))?;
    let xref_index =
        usize::try_from(xref).map_err(|_| anyhow::anyhow!("Vị trí xref của PDF vượt giới hạn."))?;
    let section = pdf
        .get(xref_index..marker)
        .ok_or_else(|| anyhow::anyhow!("Vị trí xref của PDF không hợp lệ."))?;
    let dictionary_region = if section.starts_with(b"xref") {
        let trailer = find_last_bytes(section, b"trailer")
            .ok_or_else(|| anyhow::anyhow!("PDF có xref bảng nhưng thiếu trailer."))?;
        &section[trailer + b"trailer".len()..]
    } else if let Some(stream) = find_bytes(section, b"\r\nstream") {
        &section[..stream]
    } else if let Some(stream) = find_bytes(section, b"\nstream") {
        &section[..stream]
    } else {
        section
    };
    anyhow::ensure!(
        find_bytes(dictionary_region, b"/Encrypt").is_none(),
        "Không hỗ trợ ký PDF đã mã hóa."
    );
    let (root, generation) = parse_pdf_reference_after(dictionary_region, b"/Root")
        .ok_or_else(|| anyhow::anyhow!("Không đọc được /Root từ trailer PDF."))?;
    let size = parse_pdf_unsigned_after(dictionary_region, b"/Size")
        .ok_or_else(|| anyhow::anyhow!("Không đọc được /Size từ trailer PDF."))?;
    let info = parse_pdf_reference_after(dictionary_region, b"/Info");
    let id = parse_pdf_array_after(dictionary_region, b"/ID");
    Ok((root, generation, size, xref, info, id))
}

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ErpPageAttachment {
    pub id: String,
    pub field_label: String,
    pub display_name: String,
    pub full_name: String,
    pub href: Option<String>,
}

#[derive(Clone, Serialize, Deserialize, Default, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ErpPageSnapshot {
    pub tab_id: String,
    pub page_title: String,
    pub sample_id: String,
    pub customer: String,
    pub attachments: Vec<ErpPageAttachment>,
}

#[derive(Clone, Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct CapturedErpPayload {
    pub base64: String,
    #[serde(default)]
    pub file_name: String,
    #[serde(default)]
    pub mime_type: String,
}

/// Public wrapper for Tentamus Lab Assistant: sign a PDF file on disk using a Windows Certificate
/// (USB Token or Personal Certificate Store) and write the digitally signed PDF to `output_path`.
pub fn sign_pdf_file(
    input_path: &Path,
    output_path: &Path,
    thumbprint: Option<&str>,
    appearance: PdfSignatureAppearance,
    position: Option<PdfSignaturePosition>,
    page_target: PdfSignaturePage,
) -> anyhow::Result<()> {
    let raw = fs::read(input_path)
        .map_err(|e| anyhow::anyhow!("Không đọc được file PDF nguồn: {}", e))?;
    let mut settings = PdfExportSettings::default();
    settings.auto_sign = true;
    settings.certificate_thumbprint = thumbprint
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    settings.signature_appearance = appearance;
    settings.signature_position = position;
    let resolved = resolve_pdf_signing_settings(settings)?;
    let tp = resolved.certificate_thumbprint.as_deref().unwrap_or("");
    let signed = sign_pdf_bytes_with_windows_certificate(
        &raw,
        tp,
        resolved.signature_appearance,
        resolved.signature_position,
        page_target,
    )?;
    if let Some(parent) = output_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    fs::write(output_path, &signed)
        .map_err(|e| anyhow::anyhow!("Không ghi được file PDF đã ký: {}", e))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn indirect_image_pdf(length_reference: &str, embedded_marker: bool, side: usize) -> Vec<u8> {
        let mut image = vec![240u8; side * side * 3];
        if embedded_marker {
            image[1024..1035].copy_from_slice(b"\nendstream\n");
        }
        let content = b"q 200 0 0 200 30 30 cm /Im1 Do Q";
        let objects = vec![
            b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
            b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
            b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /XObject << /Im1 5 0 R >> >> /Contents 4 0 R >>".to_vec(),
            [format!("<< /Length {} >>\nstream\n", content.len()).as_bytes(), content, b"\nendstream"].concat(),
            [format!("<< /Type /XObject /Subtype /Image /Width {side} /Height {side} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Length {length_reference} >>\nstream\n").as_bytes(), &image, b"\nendstream"].concat(),
            image.len().to_string().into_bytes(),
        ];
        let mut pdf = b"%PDF-1.7\n%\x80\x81\x82\x83\n".to_vec();
        let mut offsets = Vec::new();
        for (index, object) in objects.iter().enumerate() {
            offsets.push(pdf.len());
            pdf.extend_from_slice(format!("{} 0 obj\n", index + 1).as_bytes());
            pdf.extend_from_slice(object);
            pdf.extend_from_slice(b"\nendobj\n");
        }
        let xref = pdf.len();
        pdf.extend_from_slice(
            format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes(),
        );
        for offset in offsets {
            pdf.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
        }
        pdf.extend_from_slice(
            format!(
                "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
                objects.len() + 1
            )
            .as_bytes(),
        );
        pdf
    }

    #[test]
    fn signature_preparation_reads_large_indirect_stream_without_changing_source() {
        let source = indirect_image_pdf("6 0 R", false, 3072);
        let base = append_pdf_xref_revision(&source).unwrap();
        let (prepared, placeholder) = prepare_visible_windows_signature(
            &base,
            "CN=Local regression test",
            "CN=Test issuer",
            PdfSignatureAppearance::CompactRight,
            Some(PdfSignaturePosition::BottomRight),
            PdfSignaturePage::First,
        )
        .expect("A valid stream larger than 10 MiB must be signable");
        assert!(prepared.prepared_pdf().starts_with(&base));
        let revision =
            prepare_pdf_signing_revision(prepared.prepared_pdf(), base.len(), &base, placeholder)
                .unwrap();
        assert!(revision.pdf.starts_with(&source));
        assert!(revision.bytes_to_sign.starts_with(&source));
        assert_eq!(
            LopdfDocument::load_mem(&revision.pdf)
                .unwrap()
                .get_pages()
                .len(),
            1
        );
    }

    #[test]
    fn indirect_stream_length_preserves_binary_markers_and_rejects_bad_references() {
        use oxidize_pdf::parser::{PdfObject, PdfReader};
        let source = indirect_image_pdf("6 0 R", true, 32);
        let mut reader = PdfReader::new(std::io::Cursor::new(&source)).unwrap();
        let PdfObject::Stream(stream) = reader.get_object(5, 0).unwrap() else {
            panic!("Missing image")
        };
        assert_eq!(stream.data.len(), 32 * 32 * 3);
        assert_eq!(&stream.data[1024..1035], b"\nendstream\n");
        for reference in ["0 0 R", "3 0 R", "5 0 R", "7 0 R", "9223372036854775807"] {
            let source = indirect_image_pdf(reference, false, 1);
            let mut reader = PdfReader::new(std::io::Cursor::new(source)).unwrap();
            assert!(
                reader.get_object(5, 0).is_err(),
                "Invalid length {reference} must fail closed"
            );
        }
    }

    #[test]
    fn signing_still_honors_existing_certification_permissions() {
        use oxidize_pdf::signatures::{
            prepare_incremental_signature, CertificationPermission, SignaturePreparationOptions,
        };
        for (permission, allowed) in [
            (CertificationPermission::NoChanges, false),
            (CertificationPermission::FormFillAndSign, true),
        ] {
            let source = append_pdf_xref_revision(&indirect_image_pdf("6 0 R", false, 1)).unwrap();
            let mut options = SignaturePreparationOptions::invisible("Certification");
            options.certification = Some(permission);
            let certified = prepare_incremental_signature(&source, &options)
                .unwrap()
                // Policy-only fixture: DER envelope, not a cryptographic signature.
                .finalize(b"\x30\x02\x05\x00")
                .unwrap();
            let result = prepare_visible_windows_signature(
                &append_pdf_xref_revision(&certified).unwrap(),
                "CN=Test",
                "CN=Test",
                PdfSignatureAppearance::CompactRight,
                None,
                PdfSignaturePage::First,
            );
            assert_eq!(
                result.is_ok(),
                allowed,
                "Permission {permission:?}: {:?}",
                result.err()
            );
        }
    }

    #[test]
    #[cfg(windows)]
    fn two_incremental_signatures_verify_with_windows_without_using_user_certificates() {
        use std::os::windows::process::CommandExt;
        struct TestDirectory(PathBuf);
        impl Drop for TestDirectory {
            fn drop(&mut self) {
                if self.0.is_absolute()
                    && self.0.starts_with(std::env::temp_dir())
                    && self
                        .0
                        .file_name()
                        .unwrap()
                        .to_string_lossy()
                        .starts_with("tentamus-sign-regression-")
                {
                    let _ = fs::remove_dir_all(&self.0);
                }
            }
        }
        let work = TestDirectory(
            std::env::temp_dir().join(format!("tentamus-sign-regression-{}", uuid::Uuid::new_v4())),
        );
        fs::create_dir_all(&work.0).unwrap();
        let payload = work.0.join("payload.bin");
        let cms_path = work.0.join("signature.p7s");
        // All keys and certificates exist only in this process; no store access,
        // user certificate, USB token, network or persistent private key is used.
        const SCRIPT: &str = r#"
$ErrorActionPreference='Stop'
try { Add-Type -AssemblyName System.Security.Cryptography.Pkcs -ErrorAction Stop } catch { Add-Type -AssemblyName System.Security -ErrorAction Stop }
$data=[IO.File]::ReadAllBytes($env:TENTAMUS_TEST_PAYLOAD)
$cms=[Security.Cryptography.Pkcs.SignedCms]::new([Security.Cryptography.Pkcs.ContentInfo]::new($data),$true)
if($env:TENTAMUS_TEST_VERIFY -eq '1') {
    $cms.Decode([IO.File]::ReadAllBytes($env:TENTAMUS_TEST_CMS))
    $cms.CheckSignature($true)
} else {
$rsa=[Security.Cryptography.RSACng]::new(2048)
    $request=[Security.Cryptography.X509Certificates.CertificateRequest]::new('CN=Tentamus local regression test',$rsa,[Security.Cryptography.HashAlgorithmName]::SHA256,[Security.Cryptography.RSASignaturePadding]::Pkcs1)
    $certificate=$request.CreateSelfSigned([DateTimeOffset]::UtcNow.AddMinutes(-5),[DateTimeOffset]::UtcNow.AddHours(1))
    try {
        $signer=[Security.Cryptography.Pkcs.CmsSigner]::new($certificate)
        $signer.DigestAlgorithm=[Security.Cryptography.Oid]::new('2.16.840.1.101.3.4.2.1')
        $cms.ComputeSignature($signer,$true)
        $cms.CheckSignature($true)
        [IO.File]::WriteAllBytes($env:TENTAMUS_TEST_CMS,$cms.Encode())
    } finally { $certificate.Dispose();$rsa.Dispose() }
}
"#;
        let windows_cms = |verify: bool| {
            let output = std::process::Command::new("powershell.exe")
                .args(["-NoProfile", "-NonInteractive", "-Command", SCRIPT])
                .env("TENTAMUS_TEST_PAYLOAD", &payload)
                .env("TENTAMUS_TEST_CMS", &cms_path)
                .env("TENTAMUS_TEST_VERIFY", if verify { "1" } else { "0" })
                .creation_flags(0x08000000)
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "Windows CMS failed: {}",
                powershell_error(&output)
            );
        };
        let mut signed = indirect_image_pdf("6 0 R", false, 3072);
        for _ in 0..2 {
            let base = append_pdf_xref_revision(&signed).unwrap();
            let (prepared, placeholder) = prepare_visible_windows_signature(
                &base,
                "CN=Tentamus local regression test",
                "CN=Test",
                PdfSignatureAppearance::CompactRight,
                Some(PdfSignaturePosition::BottomRight),
                PdfSignaturePage::First,
            )
            .unwrap();
            let revision = prepare_pdf_signing_revision(
                prepared.prepared_pdf(),
                base.len(),
                &base,
                placeholder,
            )
            .unwrap();
            fs::write(&payload, &revision.bytes_to_sign).unwrap();
            windows_cms(false);
            let next = revision.finalize(&fs::read(&cms_path).unwrap()).unwrap();
            assert!(
                next.starts_with(&signed),
                "Signing must preserve all prior revisions"
            );
            signed = next;
        }
        let document = LopdfDocument::load_mem(&signed).unwrap();
        let mut count = 0;
        for object in document.objects.values() {
            let Ok(dictionary) = object.as_dict() else {
                continue;
            };
            if dictionary.get(b"Type").ok().and_then(|v| v.as_name().ok())
                != Some(b"Sig".as_slice())
            {
                continue;
            }
            let ranges = dictionary.get(b"ByteRange").unwrap().as_array().unwrap();
            let mut data = Vec::new();
            for pair in ranges.chunks_exact(2) {
                let start = pair[0].as_i64().unwrap() as usize;
                let length = pair[1].as_i64().unwrap() as usize;
                data.extend_from_slice(&signed[start..start + length]);
            }
            let cms = dictionary.get(b"Contents").unwrap().as_str().unwrap();
            let length_bytes = (cms[1] & 0x7f) as usize;
            let (header, length) = if cms[1] & 0x80 == 0 {
                (2, length_bytes)
            } else {
                (
                    2 + length_bytes,
                    cms[2..2 + length_bytes]
                        .iter()
                        .fold(0usize, |n, b| (n << 8) | usize::from(*b)),
                )
            };
            fs::write(&payload, data).unwrap();
            fs::write(&cms_path, &cms[..header + length]).unwrap();
            windows_cms(true);
            count += 1;
        }
        assert_eq!(count, 2, "Both original and new signatures must verify");
        if let Some(output) = std::env::var_os("TENTAMUS_SIGNING_TEST_OUTPUT") {
            fs::write(PathBuf::from(output), signed).unwrap();
        }
    }
    #[test]
    fn signature_page_index_clamps_first_last_and_custom() {
        assert_eq!(resolve_signature_page_index(PdfSignaturePage::First, 5), 0);
        assert_eq!(resolve_signature_page_index(PdfSignaturePage::Last, 5), 4);
        assert_eq!(resolve_signature_page_index(PdfSignaturePage::Last, 1), 0);
        assert_eq!(
            resolve_signature_page_index(PdfSignaturePage::Number(3), 5),
            2
        );
        assert_eq!(
            resolve_signature_page_index(PdfSignaturePage::Number(0), 5),
            0
        );
        assert_eq!(
            resolve_signature_page_index(PdfSignaturePage::Number(99), 5),
            4
        );
    }
}
