//! Container Registry (ACR equivalent): the CNCF Distribution registry (`registry:2`) speaks the same
//! OCI/Docker v2 protocol as ACR, so a real `docker push localhost:<port>/app:v1` works unchanged.
//! Local-first: no auth for now (full access); the image is pulled once, then it works offline.
use crate::net;
use crate::*;
use docker_driver::{free_port, LABEL_RESOURCE};
use portal_core::Error;
use serde_json::json;
use std::time::Duration;

pub struct Registry;

pub const TYPE: &str = "Microsoft.ContainerRegistry/registries";
const IMAGE: &str = "registry:2";

const ACCEPT: &str = "application/vnd.docker.distribution.manifest.v2+json, application/vnd.oci.image.manifest.v1+json, application/vnd.oci.image.index.v1+json, application/vnd.docker.distribution.manifest.list.v2+json";

/// Summary of one tag: top-level digest, plus size / platform / build time from the (child) image manifest.
/// Recent Docker pushes an OCI index (one entry per platform + attestations); we look through it.
async fn tag_summary(http: &reqwest::Client, base: &str, repo: &str, tag: &str) -> Result<Option<Value>> {
    let fetch = |url: String| {
        let http = http.clone();
        async move { http.get(url).header("Accept", ACCEPT).send().await.map_err(|e| Error::Provider(e.to_string())) }
    };
    let resp = fetch(format!("{base}/v2/{repo}/manifests/{tag}")).await?;
    if resp.status() == 404 {
        return Ok(None);
    }
    let digest = resp.headers().get("docker-content-digest").and_then(|v| v.to_str().ok()).unwrap_or_default().to_string();
    let top: Value = resp.json().await.unwrap_or(json!({}));
    let mut manifest = top.clone();
    if let Some(children) = top["manifests"].as_array() {
        let real = children.iter().find(|c| c["platform"]["os"].as_str().is_some_and(|o| o != "unknown") && c["platform"]["architecture"].as_str().is_some_and(|a| a != "unknown")).or(children.first());
        if let Some(d) = real.and_then(|c| c["digest"].as_str()) {
            manifest = fetch(format!("{base}/v2/{repo}/manifests/{d}")).await?.json().await.unwrap_or(json!({}));
        }
    }
    let size: i64 = manifest["layers"].as_array().map(|l| l.iter().filter_map(|x| x["size"].as_i64()).sum()).unwrap_or(0);
    let mut cfg = json!({});
    if let Some(d) = manifest["config"]["digest"].as_str() {
        if let Ok(r) = fetch(format!("{base}/v2/{repo}/blobs/{d}")).await {
            cfg = r.json().await.unwrap_or(json!({}));
        }
    }
    Ok(Some(json!({"name": tag, "digest": digest, "sizeBytes": size, "created": cfg["created"], "os": cfg["os"], "architecture": cfg["architecture"], "manifest": top})))
}

#[async_trait]
impl ServiceProvider for Registry {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            resource_type: TYPE.into(),
            title: "Container registry".into(),
            description: "Private Docker/OCI image registry. Push app images here, then run them in App Service.".into(),
            category: "Containers".into(),
            est_ram_mb: 32,
            schema: json!({
                "type": "object",
                "properties": {
                    "sku": {"type":"string","title":"Pricing plan (cosmetic)","enum":["Basic","Standard","Premium"],"default":"Basic"}
                }
            }),
            eula: None,
        }
    }

    fn prepare(&self, res: &mut Resource, req: &Value) -> Result<()> {
        let sku = req.get("sku").and_then(|v| v.as_str()).unwrap_or("Basic");
        if !["Basic", "Standard", "Premium"].contains(&sku) {
            return Err(Error::Invalid(format!("unsupported SKU '{sku}'")));
        }
        res.set_prop("sku", json!({"name": sku, "tier": sku}));
        res.set_prop("adminUserEnabled", json!(false));
        let port = free_port();
        res.set_prop("ports", json!({"main": port}));
        res.set_prop("loginServer", json!(format!("localhost:{port}")));
        Ok(())
    }

    fn containers(&self, res: &Resource) -> Vec<ContainerSpec> {
        vec![ContainerSpec {
            name: container_name(res, "main"),
            image: IMAGE.into(),
            env: vec![("REGISTRY_STORAGE_DELETE_ENABLED".into(), "true".into())],
            ports: vec![(port_prop(res, "main").unwrap_or(5000), 5000)],
            volumes: vec![(volume_name(res, "main"), "/var/lib/registry".into())],
            memory_mb: Some(128),
            labels: [(LABEL_RESOURCE.to_string(), res.id.clone())].into(),
            ..Default::default()
        }]
    }

    fn ready_port(&self, res: &Resource) -> Option<u16> {
        port_prop(res, "main")
    }

    fn connection(&self, res: &Resource) -> ConnectionInfo {
        let port = port_prop(res, "main").unwrap_or(5000);
        let mut c = ConnectionInfo::default();
        c.endpoints.insert("loginServer".into(), format!("localhost:{port}"));
        c.endpoints.insert("internal".into(), format!("{}:5000", container_name(res, "main")));
        c.connection_strings.insert("docker-push".into(),
            format!("docker tag myapp:latest localhost:{port}/myapp:v1 && docker push localhost:{port}/myapp:v1"));
        c.connection_strings.insert("docker-pull".into(), format!("docker pull localhost:{port}/myapp:v1"));
        c
    }

    async fn data(&self, res: &Resource, req: DataRequest) -> Result<DataResponse> {
        let port = port_prop(res, "main").unwrap_or(5000);
        let t = net::target(res, "main", port, 5000);
        let base = format!("http://{}:{}", t.0, t.1);
        let http = reqwest::Client::builder().timeout(Duration::from_secs(20)).build().map_err(|e| Error::Provider(e.to_string()))?;
        let get = |url: String| {
            let http = http.clone();
            async move {
                http.get(url).header("Accept", "application/vnd.docker.distribution.manifest.v2+json, application/vnd.oci.image.manifest.v1+json, application/vnd.oci.image.index.v1+json")
                    .send().await.map_err(|e| Error::Provider(e.to_string()))
            }
        };
        let q = |k: &str| req.query.get(k).cloned().unwrap_or_default();
        match (req.method.as_str(), req.path.as_str()) {
            // repositories with their tags
            ("GET", "repositories") => {
                let cat: Value = get(format!("{base}/v2/_catalog?n=500")).await?.json().await.map_err(|e| Error::Provider(e.to_string()))?;
                let mut out = Vec::new();
                for r in cat["repositories"].as_array().cloned().unwrap_or_default() {
                    let name = r.as_str().unwrap_or_default();
                    let tags: Value = get(format!("{base}/v2/{name}/tags/list")).await?.json().await.unwrap_or(json!({}));
                    out.push(json!({"name": name, "tags": tags["tags"].as_array().cloned().unwrap_or_default()}));
                }
                Ok(DataResponse::json(200, &json!({"repositories": out})))
            }
            // one repository: tags with digest + build time, manifest count, last updated (like the portal's repository page)
            ("GET", "repository") => {
                let name = q("name");
                let tags: Value = get(format!("{base}/v2/{name}/tags/list")).await?.json().await.unwrap_or(json!({}));
                let mut out = Vec::new();
                for t in tags["tags"].as_array().cloned().unwrap_or_default() {
                    if let Some(mut sum) = tag_summary(&http, &base, &name, t.as_str().unwrap_or_default()).await? {
                        sum.as_object_mut().map(|o| o.remove("manifest"));
                        out.push(sum);
                    }
                }
                // newest first (RFC3339 strings sort chronologically)
                out.sort_by(|a, b| b["created"].as_str().unwrap_or("").cmp(a["created"].as_str().unwrap_or("")));
                let manifests: std::collections::HashSet<&str> = out.iter().filter_map(|t| t["digest"].as_str()).collect();
                let last = out.first().map(|t| t["created"].clone()).unwrap_or(Value::Null);
                Ok(DataResponse::json(200, &json!({"name": name, "tagCount": out.len(), "manifestCount": manifests.len(), "lastUpdated": last, "tags": out})))
            }
            // delete every tag of a repository
            ("DELETE", "repository") => {
                let name = q("name");
                let tags: Value = get(format!("{base}/v2/{name}/tags/list")).await?.json().await.unwrap_or(json!({}));
                let mut n = 0;
                for t in tags["tags"].as_array().cloned().unwrap_or_default() {
                    let tag = t.as_str().unwrap_or_default();
                    let resp = get(format!("{base}/v2/{name}/manifests/{tag}")).await?;
                    let digest = resp.headers().get("docker-content-digest").and_then(|v| v.to_str().ok()).unwrap_or_default().to_string();
                    if !digest.is_empty() && http.delete(format!("{base}/v2/{name}/manifests/{digest}")).send().await.is_ok() { n += 1; }
                }
                Ok(DataResponse::json(200, &json!({"deletedTags": n})))
            }
            // manifest summary: digest, size, platform
            ("GET", "manifest") => {
                let (repo, tag) = (q("repo"), q("tag"));
                let sum = tag_summary(&http, &base, &repo, &tag).await?.ok_or_else(|| Error::NotFound(format!("{repo}:{tag}")))?;
                Ok(DataResponse::json(200, &json!({"digest": sum["digest"], "sizeBytes": sum["sizeBytes"],
                    "platform": {"os": sum["os"], "architecture": sum["architecture"], "created": sum["created"]}, "manifest": sum["manifest"]})))
            }
            // delete a tag (by manifest digest) or a whole repository (all its tags)
            ("DELETE", "tag") => {
                let (repo, tag) = (q("repo"), q("tag"));
                let resp = get(format!("{base}/v2/{repo}/manifests/{tag}")).await?;
                let digest = resp.headers().get("docker-content-digest").and_then(|v| v.to_str().ok()).unwrap_or_default().to_string();
                if digest.is_empty() {
                    return Err(Error::NotFound(format!("{repo}:{tag}")));
                }
                http.delete(format!("{base}/v2/{repo}/manifests/{digest}")).send().await.map_err(|e| Error::Provider(e.to_string()))?;
                Ok(DataResponse::json(200, &json!({"deleted": format!("{repo}:{tag}")})))
            }
            _ => Err(Error::NotFound(format!("data path '{}'", req.path))),
        }
    }
}
