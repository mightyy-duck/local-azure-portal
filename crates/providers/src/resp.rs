//! Small RESP2 client used by the Redis data plane (console, key browser).
use crate::{net, port_prop};
use portal_core::{Error, Resource, Result};
use serde_json::{json, Value};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;

pub struct Conn {
    r: BufReader<TcpStream>,
}

fn perr(e: impl std::fmt::Display) -> Error {
    Error::Provider(format!("redis: {e}"))
}

impl Conn {
    pub async fn open(res: &Resource) -> Result<Conn> {
        let (host, port) = net::target(res, "main", port_prop(res, "main").unwrap_or(6379), 6379);
        let s = tokio::time::timeout(Duration::from_secs(5), TcpStream::connect((host.as_str(), port)))
            .await
            .map_err(|_| perr("connect timeout"))?
            .map_err(perr)?;
        let mut c = Conn { r: BufReader::new(s) };
        let pw = res.secret_str("password").unwrap_or_default().to_string();
        c.cmd(&["AUTH", &pw]).await?;
        Ok(c)
    }

    /// Run one command; Redis error replies become `Err`.
    pub async fn cmd<S: AsRef<str>>(&mut self, args: &[S]) -> Result<Value> {
        let mut buf = format!("*{}\r\n", args.len()).into_bytes();
        for a in args {
            let a = a.as_ref().as_bytes();
            buf.extend(format!("${}\r\n", a.len()).as_bytes());
            buf.extend(a);
            buf.extend(b"\r\n");
        }
        self.r.get_mut().write_all(&buf).await.map_err(perr)?;
        match tokio::time::timeout(Duration::from_secs(10), self.read_reply()).await.map_err(|_| perr("timeout"))?? {
            Reply::Err(e) => Err(Error::Invalid(e)),
            Reply::Val(v) => Ok(v),
        }
    }

    /// Like `cmd` but a Redis error reply is returned as data (for the console).
    pub async fn raw<S: AsRef<str>>(&mut self, args: &[S]) -> Result<Reply> {
        let mut buf = format!("*{}\r\n", args.len()).into_bytes();
        for a in args {
            let a = a.as_ref().as_bytes();
            buf.extend(format!("${}\r\n", a.len()).as_bytes());
            buf.extend(a);
            buf.extend(b"\r\n");
        }
        self.r.get_mut().write_all(&buf).await.map_err(perr)?;
        tokio::time::timeout(Duration::from_secs(10), self.read_reply()).await.map_err(|_| perr("timeout"))?
    }

    fn read_reply(&mut self) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<Reply>> + Send + '_>> {
        Box::pin(async move {
            let mut line = String::new();
            if self.r.read_line(&mut line).await.map_err(perr)? == 0 {
                return Err(perr("connection closed"));
            }
            let line = line.trim_end_matches(['\r', '\n']);
            let (kind, rest) = line.split_at(1.min(line.len()));
            Ok(match kind {
                "+" => Reply::Val(json!(rest)),
                "-" => Reply::Err(rest.to_string()),
                ":" => Reply::Val(json!(rest.parse::<i64>().unwrap_or(0))),
                "$" => {
                    let n: i64 = rest.parse().map_err(perr)?;
                    if n < 0 {
                        Reply::Val(Value::Null)
                    } else {
                        let mut b = vec![0u8; n as usize + 2];
                        self.r.read_exact(&mut b).await.map_err(perr)?;
                        b.truncate(n as usize);
                        Reply::Val(json!(String::from_utf8_lossy(&b)))
                    }
                }
                "*" => {
                    let n: i64 = rest.parse().map_err(perr)?;
                    if n < 0 {
                        Reply::Val(Value::Null)
                    } else {
                        let mut out = Vec::new();
                        for _ in 0..n {
                            out.push(match self.read_reply().await? {
                                Reply::Val(v) => v,
                                Reply::Err(e) => json!({ "error": e }),
                            });
                        }
                        Reply::Val(Value::Array(out))
                    }
                }
                other => return Err(perr(format!("unexpected reply type '{other}'"))),
            })
        })
    }
}

pub enum Reply {
    Val(Value),
    Err(String),
}
