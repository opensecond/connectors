//! # `opensecond-connector-enterprise`
//!
//! Pure zero-I/O enterprise connector manifests and canonical [`SignalEvent`] normalizers for:
//! - Atlassian Confluence
//! - Notion
//! - `GitLab`
//! - Feishu / Lark Wiki & Drive
//! - `DingTalk` Docs & Drive
//! - Microsoft `SharePoint` / `OneDrive`
//! - `WebDAV` / Nextcloud / Seafile
//! - RSS / Atom feeds
//! - S3 / `MinIO` document buckets

use opensecond_connector_core::{
    AuthFlow, Capabilities, ConnectorManifest, CoreError, SignalEvent, SignalKind, TenantKey,
    Timestamp,
};
use serde::{Deserialize, Serialize};

/// Canonical enterprise connector catalog manifests validated against [`ConnectorManifest::validate`].
///
/// # Errors
///
/// Returns [`CoreError`] if any manifest fails schema validation.
pub fn enterprise_manifests() -> Result<Vec<ConnectorManifest>, CoreError> {
    let specs: [(&str, &str, &str, AuthFlow, &str); 9] = [
        (
            "confluence",
            "Confluence",
            "Incremental Atlassian Confluence Cloud & Data Center pages, spaces, and attachments",
            AuthFlow::ApiKey,
            "Provide Confluence base URL, account email, and read-only API token",
        ),
        (
            "notion",
            "Notion",
            "Incremental Notion workspace pages, blocks, and database items",
            AuthFlow::OAuth2Pkce,
            "Authorize Notion read-only integration access",
        ),
        (
            "gitlab",
            "GitLab",
            "Incremental GitLab repositories, wikis, issues, and merge requests",
            AuthFlow::ApiKey,
            "Provide GitLab instance URL and read_api personal/project access token",
        ),
        (
            "feishu-lark",
            "Feishu / Lark",
            "Incremental Feishu/Lark Wiki spaces and Cloud Drive documents",
            AuthFlow::OAuth2Pkce,
            "Authorize Feishu/Lark app read permissions for Wiki & Drive",
        ),
        (
            "dingtalk",
            "DingTalk",
            "Incremental DingTalk Docs, Knowledge Bases, and Drive files",
            AuthFlow::OAuth2Pkce,
            "Authorize DingTalk enterprise read-only document access",
        ),
        (
            "sharepoint",
            "SharePoint",
            "Incremental Microsoft SharePoint sites and OneDrive document libraries",
            AuthFlow::OAuth2Pkce,
            "Authorize Microsoft Graph Sites.Read.All / Files.Read.All scopes",
        ),
        (
            "webdav",
            "WebDAV / Nextcloud",
            "Recursive WebDAV, Nextcloud, and Seafile document synchronization",
            AuthFlow::ApiKey,
            "Provide WebDAV root URL and read-only app password",
        ),
        (
            "rss",
            "RSS / Atom",
            "Incremental RSS 2.0 and Atom feed article ingestion",
            AuthFlow::LocalPermission,
            "Provide one or more HTTPS RSS/Atom feed URLs",
        ),
        (
            "s3-bucket",
            "S3 / MinIO Bucket",
            "Prefix-scoped S3-compatible object storage document synchronization",
            AuthFlow::ApiKey,
            "Provide bucket endpoint, region, prefix, and read-only access credentials",
        ),
    ];

    let mut manifests = Vec::with_capacity(specs.len());
    for (id, name, desc, auth, step) in specs {
        let m = ConnectorManifest::new(id, name, desc, auth)
            .with_capabilities(Capabilities::read_only())
            .with_setup_step(step);
        m.validate()?;
        manifests.push(m);
    }
    Ok(manifests)
}

/// Normalized document item received from any enterprise `SaaS` or file connector.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnterpriseDocumentItem {
    /// Connector slug (e.g. `"confluence"`, `"notion"`, `"gitlab"`).
    pub source: String,
    /// Account / tenant / site identifier.
    pub account: String,
    /// Stable external item ID (attachments use `<parent_id>#<attachment_id>`).
    pub external_id: String,
    /// Document or page title.
    pub title: String,
    /// Extracted text or Markdown body.
    pub body: String,
    /// Optional web URL for provenance citations.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// Optional author display name or email.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    /// Optional parent container or folder path.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder_path: Option<String>,
    /// Last updated timestamp (Unix seconds).
    pub updated_at_secs: i64,
}

/// Converts an [`EnterpriseDocumentItem`] into a validated canonical [`SignalEvent`].
///
/// # Errors
///
/// Returns [`CoreError`] if the resulting event fails validation.
pub fn normalize_enterprise_item(
    tenant: TenantKey,
    item: &EnterpriseDocumentItem,
    observed_at: Timestamp,
) -> Result<SignalEvent, CoreError> {
    let occurred_at = Timestamp::from_unix_secs(item.updated_at_secs);
    let body = if item.title.trim().is_empty() {
        item.body.clone()
    } else {
        format!("# {}\n\n{}", item.title.trim(), item.body)
    };
    let mut ev = SignalEvent::new(
        tenant,
        &item.source,
        &item.account,
        &item.external_id,
        occurred_at,
        observed_at,
        SignalKind::Document,
        body,
    );
    if !item.title.trim().is_empty() {
        ev = ev.with_header("title", item.title.trim());
    }
    if let Some(url) = item.url.as_deref().filter(|s| !s.trim().is_empty()) {
        ev = ev.with_header("url", url.trim());
    }
    if let Some(folder) = item.folder_path.as_deref().filter(|s| !s.trim().is_empty()) {
        ev = ev.with_header("folder_path", folder.trim());
    }
    if let Some(author) = item.author.as_deref().filter(|s| !s.trim().is_empty()) {
        ev = ev.with_sender_key(author.trim());
    }
    ev.validate()?;
    Ok(ev)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_nine_enterprise_manifests_validate_and_normalize_cleanly() {
        let manifests = enterprise_manifests().expect("manifests");
        assert_eq!(manifests.len(), 9);
        assert!(manifests.iter().any(|m| m.id == "confluence"));
        assert!(manifests.iter().any(|m| m.id == "notion"));
        assert!(manifests.iter().any(|m| m.id == "gitlab"));
        assert!(manifests.iter().any(|m| m.id == "feishu-lark"));

        let item = EnterpriseDocumentItem {
            source: "confluence".into(),
            account: "acme.atlassian.net".into(),
            external_id: "page-42".into(),
            title: "Production Runbook".into(),
            body: "Rotate keys every 90 days.".into(),
            url: Some("https://acme.atlassian.net/wiki/pages/42".into()),
            author: Some("alice@acme.example".into()),
            folder_path: Some("ops/runbooks".into()),
            updated_at_secs: 1_767_182_400,
        };
        let ev = normalize_enterprise_item(
            TenantKey::owner("confluence-acme"),
            &item,
            Timestamp::from_unix_secs(1_767_182_405),
        )
        .expect("normalize");
        assert_eq!(ev.external_id, "page-42");
        assert!(ev.body.contains("Production Runbook"));
    }
}
