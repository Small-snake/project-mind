//! Shared outbound TLS policy for the CLI, MCP and model clients.
use reqwest::{Certificate, Client, ClientBuilder, redirect::Policy};
use std::{env, fs, path::PathBuf};

pub fn builder() -> Result<ClientBuilder, &'static str> {
    let mut builder = Client::builder().redirect(Policy::none());
    let Some(path) = env::var_os("PMIND_CA_FILE").filter(|p| !p.is_empty()) else {
        return Ok(builder);
    };
    // Never resolve a trust anchor relative to an untrusted checkout.
    let path = PathBuf::from(path);
    if !path.is_absolute() {
        return Err("PMIND_CA_FILE must be an absolute path");
    }
    let pem = fs::read(path).map_err(|_| "Cannot read PMIND_CA_FILE")?;
    let certs = Certificate::from_pem_bundle(&pem).map_err(|_| "Invalid PEM in PMIND_CA_FILE")?;
    if certs.is_empty() {
        return Err("No certificates in PMIND_CA_FILE");
    }
    for cert in certs {
        builder = builder.add_root_certificate(cert);
    }
    Ok(builder)
}
