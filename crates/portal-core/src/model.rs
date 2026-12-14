use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResourceGroup {
    pub name: String,
    pub location: String,
    #[serde(default)]
    pub tags: BTreeMap<String, String>,
    pub created: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "PascalCase")]
pub enum ProvisioningState {
    Creating,
    Succeeded,
    Failed,
    Deleting,
}

impl ProvisioningState {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Creating => "Creating",
            Self::Succeeded => "Succeeded",
            Self::Failed => "Failed",
            Self::Deleting => "Deleting",
        }
    }
    pub fn parse(s: &str) -> Self {
        match s {
            "Succeeded" => Self::Succeeded,
            "Failed" => Self::Failed,
            "Deleting" => Self::Deleting,
            _ => Self::Creating,
        }
    }
}

/// Runtime power state of a resource (container(s) up or down).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub enum PowerState {
    Running,
    Stopped,
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Resource {
    pub id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub rtype: String,
    pub location: String,
    #[serde(skip)]
    pub resource_group: String,
    #[serde(default)]
    pub tags: BTreeMap<String, String>,
    /// Non-secret, user visible properties (includes `provisioningState`).
    pub properties: Value,
    /// Secrets (keys, passwords). Never serialized into plain ARM responses.
    #[serde(skip)]
    pub secrets: Value,
    pub created: String,
}

impl Resource {
    pub fn prop_str(&self, k: &str) -> Option<&str> {
        self.properties.get(k).and_then(|v| v.as_str())
    }
    pub fn secret_str(&self, k: &str) -> Option<&str> {
        self.secrets.get(k).and_then(|v| v.as_str())
    }
    pub fn state(&self) -> ProvisioningState {
        ProvisioningState::parse(self.prop_str("provisioningState").unwrap_or("Creating"))
    }
    pub fn set_prop(&mut self, k: &str, v: Value) {
        if !self.properties.is_object() {
            self.properties = json!({});
        }
        self.properties[k] = v;
    }
    pub fn set_secret(&mut self, k: &str, v: Value) {
        if !self.secrets.is_object() {
            self.secrets = json!({});
        }
        self.secrets[k] = v;
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Operation {
    pub id: String,
    pub resource_id: String,
    pub kind: String,
    /// InProgress | Succeeded | Failed
    pub status: String,
    pub message: String,
    pub started: String,
    pub finished: Option<String>,
}

/// One entry in the "Create a resource" marketplace.
#[derive(Debug, Clone, Serialize)]
pub struct ProviderInfo {
    pub resource_type: String,
    pub title: String,
    pub description: String,
    pub category: String,
    pub est_ram_mb: u32,
    /// JSON schema for the provider-specific create form.
    pub schema: Value,
    pub eula: Option<String>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct ConnectionInfo {
    pub endpoints: BTreeMap<String, String>,
    pub keys: BTreeMap<String, String>,
    pub connection_strings: BTreeMap<String, String>,
}
