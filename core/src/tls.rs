//! Szyfrowane połączenie. Windows używa biblioteki systemowej (mniejszy program), reszta rustls.

use tokio::{
    io::{AsyncRead, AsyncWrite},
    net::TcpStream,
};

pub trait Stream: AsyncRead + AsyncWrite + Send + Unpin {}
impl<T: AsyncRead + AsyncWrite + Send + Unpin> Stream for T {}

#[cfg(windows)]
pub async fn connect(host: &'static str, tcp: TcpStream) -> Result<Box<dyn Stream>, String> {
    let tls = tokio_native_tls::TlsConnector::from(native_tls::TlsConnector::new().map_err(|e| e.to_string())?);
    Ok(Box::new(tls.connect(host, tcp).await.map_err(|e| e.to_string())?))
}

#[cfg(not(windows))]
pub async fn connect(host: &'static str, tcp: TcpStream) -> Result<Box<dyn Stream>, String> {
    use tokio_rustls::rustls::{crypto::ring, pki_types::ServerName, ClientConfig, RootCertStore};
    let roots = RootCertStore { roots: webpki_roots::TLS_SERVER_ROOTS.into() };
    // `ring` buduje się na Androida bez dodatkowych narzędzi; brakuje mu tylko wymiany kluczy postkwantowej.
    #[allow(deprecated)]
    let config = ClientConfig::builder_with_provider(ring::default_provider().into())
        .with_safe_default_protocol_versions()
        .map_err(|e| e.to_string())?
        .with_root_certificates(roots)
        .with_no_client_auth();
    let tls = tokio_rustls::TlsConnector::from(std::sync::Arc::new(config));
    let name = ServerName::try_from(host).map_err(|e| e.to_string())?;
    Ok(Box::new(tls.connect(name, tcp).await.map_err(|e| e.to_string())?))
}
