//! Thin wrapper over bollard: network, image pull, container lifecycle, volumes, logs.
use bollard::models::{ContainerCreateBody, HostConfig, PortBinding, RestartPolicy, RestartPolicyNameEnum};
use bollard::query_parameters::{
    CreateContainerOptionsBuilder, CreateImageOptionsBuilder, LogsOptionsBuilder, RemoveContainerOptionsBuilder,
    StopContainerOptionsBuilder,
};
use bollard::Docker;
use futures_util::StreamExt;
use std::collections::{BTreeMap, HashMap};
use std::time::Duration;
use thiserror::Error;

pub const NETWORK: &str = "localazure";
pub const LABEL_RESOURCE: &str = "localazure.resource";
pub const LABEL_MANAGED: &str = "localazure.managed";

#[derive(Debug, Error)]
pub enum DockerError {
    #[error("{0}")]
    Docker(String),
    #[error("timeout: {0}")]
    Timeout(String),
}
impl From<bollard::errors::Error> for DockerError {
    fn from(e: bollard::errors::Error) -> Self {
        DockerError::Docker(e.to_string())
    }
}
pub type Result<T> = std::result::Result<T, DockerError>;

#[derive(Debug, Clone, Default)]
pub struct ContainerSpec {
    pub name: String,
    pub image: String,
    pub env: Vec<(String, String)>,
    pub cmd: Option<Vec<String>>,
    pub entrypoint: Option<Vec<String>>,
    /// (host port, container port) published on 127.0.0.1
    pub ports: Vec<(u16, u16)>,
    /// (named volume, container path)
    pub volumes: Vec<(String, String)>,
    pub labels: BTreeMap<String, String>,
    pub platform: Option<String>,
    pub memory_mb: Option<i64>,
    /// (absolute path in the container, content) written after create, before start
    pub files: Vec<(String, Vec<u8>)>,
}

#[derive(Clone)]
pub struct DockerHost {
    docker: Docker,
}

impl DockerHost {
    pub fn connect() -> Result<Self> {
        Ok(Self { docker: Docker::connect_with_local_defaults()? })
    }
    pub async fn ping(&self) -> Result<()> {
        self.docker.ping().await?;
        Ok(())
    }
    /// Docker server architecture, e.g. "x86_64" / "aarch64".
    pub async fn arch(&self) -> Result<String> {
        let v = self.docker.version().await?;
        Ok(v.arch.unwrap_or_default())
    }

    /// Memory available to Docker (MB): the whole machine on Linux, the VM size on Docker Desktop.
    pub async fn memory_mb(&self) -> Result<u64> {
        let i = self.docker.info().await?;
        Ok(i.mem_total.unwrap_or(0).max(0) as u64 / (1024 * 1024))
    }

    /// When the portal runs in a container, join the resource network so it can reach siblings by name.
    pub async fn join_network_as_self(&self) -> Result<()> {
        let Ok(me) = std::env::var("HOSTNAME") else { return Ok(()) };
        self.ensure_network().await?;
        match self
            .docker
            .connect_network(NETWORK, bollard::models::NetworkConnectRequest { container: me, ..Default::default() })
            .await
        {
            Ok(()) => Ok(()),
            Err(bollard::errors::Error::DockerResponseServerError { status_code: 403, .. }) => Ok(()), // already connected
            Err(e) => Err(e.into()),
        }
    }

    pub async fn ensure_network(&self) -> Result<()> {
        if self.docker.inspect_network(NETWORK, None).await.is_ok() {
            return Ok(());
        }
        self.docker
            .create_network(bollard::models::NetworkCreateRequest { name: NETWORK.into(), ..Default::default() })
            .await?;
        Ok(())
    }

    pub async fn image_present(&self, image: &str) -> bool {
        let image = &with_tag(image);
        self.docker.inspect_image(image, None::<bollard::query_parameters::InspectImageOptions>).await.is_ok()
    }

    /// Pull an image if missing. `progress` receives status lines.
    /// CPU architecture of the Docker engine in Docker's naming (`amd64`, `arm64`, ...).
    pub async fn host_arch(&self) -> String {
        let a = self.arch().await.unwrap_or_default().to_lowercase();
        match a.as_str() {
            "x86_64" | "amd64" => "amd64".into(),
            "aarch64" | "arm64" => "arm64".into(),
            "" => std::env::consts::ARCH.replace("x86_64", "amd64").replace("aarch64", "arm64"),
            other => other.to_string(),
        }
    }

    /// Decide which platform to run `image` on, so every service works on any host (Apple Silicon,
    /// Windows/Linux ARM, Intel/AMD): native if the image offers the host architecture, otherwise
    /// the other architecture under emulation (Docker Desktop: Rosetta/QEMU), otherwise a clear error.
    /// `forced` (e.g. a service that must be amd64) wins. Returns `(platform, emulated)`;
    /// `platform` is None when Docker's default (native) is right.
    pub async fn resolve_platform(&self, image: &str, forced: Option<&str>) -> Result<(Option<String>, bool)> {
        let image = &with_tag(image);
        let host = self.host_arch().await;
        let offered: Vec<String> = match self.docker.inspect_image(image, None::<bollard::query_parameters::InspectImageOptions>).await {
            Ok(i) => vec![i.architecture.unwrap_or_default()],
            Err(_) => match self.docker.inspect_registry_image(image, None).await {
                Ok(d) => d.platforms.into_iter().filter(|p| p.os.as_deref().unwrap_or("linux") == "linux").filter_map(|p| p.architecture).collect(),
                // offline / private registry / old engine: don't guess, let Docker decide (or use `forced`)
                Err(_) => vec![],
            },
        };
        if let Some(f) = forced {
            return Ok((Some(f.to_string()), f.rsplit('/').next() != Some(host.as_str())));
        }
        if offered.is_empty() || offered.contains(&host) {
            return Ok((None, false));
        }
        // emulation only works for amd64 images on arm64 hosts (and the reverse via binfmt, less common)
        for alt in ["amd64", "arm64"] {
            if offered.iter().any(|a| a == alt) {
                return Ok((Some(format!("linux/{alt}")), true));
            }
        }
        Err(DockerError::Docker(format!(
            "image {image} is built for {} but this machine is {host}; no compatible variant exists",
            offered.join(", ")
        )))
    }

    pub async fn ensure_image(&self, image: &str, platform: Option<&str>, progress: impl Fn(String)) -> Result<()> {
        let image = &with_tag(image);
        if self.image_present(image).await {
            return Ok(());
        }
        self.pull_image(image, platform, progress).await
    }

    /// Always pull (used for images from the portal's own registries, so a redeploy sees new pushes).
    pub async fn pull_image(&self, image: &str, platform: Option<&str>, progress: impl Fn(String)) -> Result<()> {
        let image = &with_tag(image);
        progress(format!("Pulling image {image}"));
        let mut ob = CreateImageOptionsBuilder::new().from_image(image);
        if let Some(p) = platform {
            ob = ob.platform(p); // e.g. linux/amd64 images on Apple Silicon (run emulated)
        }
        let opts = ob.build();
        let mut s = self.docker.create_image(Some(opts), None, None);
        while let Some(item) = s.next().await {
            let info = item?;
            if let Some(e) = info.error_detail.and_then(|d| d.message) {
                return Err(DockerError::Docker(e));
            }
            if let Some(st) = info.status {
                progress(format!("{} {}", st, info.id.unwrap_or_default()).trim().to_string());
            }
        }
        Ok(())
    }

    pub async fn create_volume(&self, name: &str) -> Result<()> {
        self.docker
            .create_volume(bollard::models::VolumeCreateRequest { name: Some(name.into()), ..Default::default() })
            .await?;
        Ok(())
    }
    pub async fn remove_volume(&self, name: &str) -> Result<()> {
        match self.docker.remove_volume(name, None::<bollard::query_parameters::RemoveVolumeOptions>).await {
            Ok(()) => Ok(()),
            Err(bollard::errors::Error::DockerResponseServerError { status_code: 404, .. }) => Ok(()),
            Err(e) => Err(e.into()),
        }
    }

    /// Create (replacing any same-named container) and start a container.
    pub async fn run(&self, spec: &ContainerSpec) -> Result<()> {
        let _ = self.remove(&spec.name, false).await;
        let mut port_bindings: HashMap<String, Option<Vec<PortBinding>>> = HashMap::new();
        let mut exposed: Vec<String> = vec![];
        for (host, cont) in &spec.ports {
            let key = format!("{cont}/tcp");
            exposed.push(key.clone());
            port_bindings.insert(
                key,
                Some(vec![PortBinding { host_ip: Some("127.0.0.1".into()), host_port: Some(host.to_string()) }]),
            );
        }
        let binds: Vec<String> = spec.volumes.iter().map(|(v, p)| format!("{v}:{p}")).collect();
        let host_config = HostConfig {
            port_bindings: Some(port_bindings),
            binds: if binds.is_empty() { None } else { Some(binds) },
            network_mode: Some(NETWORK.into()),
            restart_policy: Some(RestartPolicy {
                name: Some(RestartPolicyNameEnum::UNLESS_STOPPED),
                maximum_retry_count: None,
            }),
            memory: spec.memory_mb.map(|m| m * 1024 * 1024),
            ..Default::default()
        };
        let mut labels: HashMap<String, String> = spec.labels.clone().into_iter().collect();
        labels.insert(LABEL_MANAGED.into(), "true".into());
        // Group under the portal's own stack in Docker Desktop (it groups by the compose project label).
        let project = std::env::var("PORTAL_COMPOSE_PROJECT").unwrap_or_else(|_| "local-azure-portal".into());
        labels.entry("com.docker.compose.project".into()).or_insert(project);
        labels.entry("com.docker.compose.service".into()).or_insert_with(|| spec.name.clone());
        labels.entry("com.docker.compose.container-number".into()).or_insert("1".into());
        labels.entry("com.docker.compose.oneoff".into()).or_insert("False".into());
        let body = ContainerCreateBody {
            image: Some(with_tag(&spec.image)),
            env: Some(spec.env.iter().map(|(k, v)| format!("{k}={v}")).collect()),
            cmd: spec.cmd.clone(),
            entrypoint: spec.entrypoint.clone(),
            exposed_ports: Some(exposed),
            labels: Some(labels),
            host_config: Some(host_config),
            ..Default::default()
        };
        let mut b = CreateContainerOptionsBuilder::new().name(&spec.name);
        if let Some(p) = &spec.platform {
            b = b.platform(p);
        }
        self.docker.create_container(Some(b.build()), body).await?;
        for (path, content) in &spec.files {
            // upload at "/" with the full path as the tar entry so missing parent directories are created
            self.put_files(&spec.name, "/", &[(path.trim_start_matches('/').to_string(), content.clone())]).await?;
        }
        self.docker.start_container(&spec.name, None).await?;
        Ok(())
    }

    /// Write files (relative path, content) under `dir` in a created/running/stopped container.
    pub async fn put_files(&self, name: &str, dir: &str, files: &[(String, Vec<u8>)]) -> Result<()> {
        let mut b = tar::Builder::new(Vec::new());
        for (path, content) in files {
            let mut h = tar::Header::new_gnu();
            h.set_size(content.len() as u64);
            h.set_mode(0o644);
            h.set_mtime(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0));
            b.append_data(&mut h, path, content.as_slice()).map_err(|e| DockerError::Docker(e.to_string()))?;
        }
        let data = b.into_inner().map_err(|e| DockerError::Docker(e.to_string()))?;
        let opts = bollard::query_parameters::UploadToContainerOptionsBuilder::new().path(dir).build();
        self.docker.upload_to_container(name, Some(opts), bollard::body_full(bytes::Bytes::from(data))).await?;
        Ok(())
    }

    /// Read a file or directory tree (relative path, bytes) from a container; files over `max_file` bytes are skipped.
    pub async fn get_files(&self, name: &str, path: &str, max_file: u64) -> Result<Vec<(String, Vec<u8>)>> {
        use std::io::Read;
        let opts = bollard::query_parameters::DownloadFromContainerOptionsBuilder::new().path(path).build();
        let mut stream = self.docker.download_from_container(name, Some(opts));
        let mut raw = Vec::new();
        while let Some(chunk) = stream.next().await {
            raw.extend_from_slice(&chunk?);
        }
        let mut ar = tar::Archive::new(raw.as_slice());
        let mut out = Vec::new();
        for entry in ar.entries().map_err(|e| DockerError::Docker(e.to_string()))? {
            let mut e = entry.map_err(|e| DockerError::Docker(e.to_string()))?;
            if !e.header().entry_type().is_file() || e.size() > max_file {
                continue;
            }
            let rel = e.path().map_err(|e| DockerError::Docker(e.to_string()))?.to_string_lossy().replace('\\', "/");
            let mut buf = Vec::new();
            e.read_to_end(&mut buf).map_err(|e| DockerError::Docker(e.to_string()))?;
            out.push((rel, buf));
        }
        Ok(out)
    }

    pub async fn start(&self, name: &str) -> Result<()> {
        match self.docker.start_container(name, None).await {
            Ok(_) => Ok(()),
            Err(e) => Err(e.into()),
        }
    }
    pub async fn stop(&self, name: &str) -> Result<()> {
        let opts = StopContainerOptionsBuilder::new().t(10).build();
        match self.docker.stop_container(name, Some(opts)).await {
            Ok(_) => Ok(()),
            Err(bollard::errors::Error::DockerResponseServerError { status_code: 404, .. }) => Ok(()),
            Err(e) => Err(e.into()),
        }
    }
    pub async fn remove(&self, name: &str, volumes: bool) -> Result<()> {
        let opts = RemoveContainerOptionsBuilder::new().force(true).v(volumes).build();
        match self.docker.remove_container(name, Some(opts)).await {
            Ok(()) => Ok(()),
            Err(bollard::errors::Error::DockerResponseServerError { status_code: 404, .. }) => Ok(()),
            Err(e) => Err(e.into()),
        }
    }
    /// Total network bytes (rx+tx) of a container, used to tell whether anything is talking to it.
    pub async fn net_bytes(&self, name: &str) -> Result<u64> {
        let opts = bollard::query_parameters::StatsOptionsBuilder::new().stream(false).one_shot(true).build();
        let mut s = self.docker.stats(name, Some(opts));
        let st = match s.next().await {
            Some(r) => r?,
            None => return Ok(0),
        };
        Ok(st
            .networks
            .unwrap_or_default()
            .values()
            .map(|n| n.rx_bytes.unwrap_or(0) + n.tx_bytes.unwrap_or(0))
            .sum())
    }
    /// Some(true)=running, Some(false)=exists but stopped, None=missing.
    pub async fn is_running(&self, name: &str) -> Result<Option<bool>> {
        match self.docker.inspect_container(name, None).await {
            Ok(i) => Ok(Some(i.state.and_then(|s| s.running).unwrap_or(false))),
            Err(bollard::errors::Error::DockerResponseServerError { status_code: 404, .. }) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }
    pub async fn logs(&self, name: &str, tail: u32) -> Result<String> {
        let opts = LogsOptionsBuilder::new().stdout(true).stderr(true).tail(&tail.to_string()).build();
        let mut s = self.docker.logs(name, Some(opts));
        let mut out = String::new();
        while let Some(chunk) = s.next().await {
            out.push_str(&chunk?.to_string());
        }
        Ok(out)
    }
}

/// Docker pulls *every* tag when none is given; default to `latest`.
pub fn with_tag(image: &str) -> String {
    let last = image.rsplit('/').next().unwrap_or(image);
    if last.contains(':') || last.contains('@') {
        image.to_string()
    } else {
        format!("{image}:latest")
    }
}

/// Find a free TCP port on 127.0.0.1.
pub fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0").and_then(|l| l.local_addr()).map(|a| a.port()).unwrap_or(0)
}

/// Wait until a TCP port on 127.0.0.1 is served by the container. Docker's port proxy accepts
/// connections before the service inside is up (then closes them), so after connecting we require
/// the connection to stay open briefly (or the server to speak first).
pub async fn wait_tcp(host: &str, port: u16, timeout: Duration) -> Result<()> {
    use tokio::io::AsyncReadExt;
    let start = std::time::Instant::now();
    loop {
        if let Ok(mut s) = tokio::net::TcpStream::connect((host, port)).await {
            let mut buf = [0u8; 1];
            match tokio::time::timeout(Duration::from_millis(400), s.read(&mut buf)).await {
                Err(_) => return Ok(()),         // open and quiet: server waiting for a request
                Ok(Ok(n)) if n > 0 => return Ok(()), // server spoke first
                _ => {}                           // closed by proxy: backend not ready yet
            }
        }
        if start.elapsed() > timeout {
            return Err(DockerError::Timeout(format!("{host}:{port} not ready after {timeout:?}")));
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
}
