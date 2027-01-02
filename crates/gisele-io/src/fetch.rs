//! Accès au réseau, derrière un contrat remplaçable dans les tests.

use std::io::Read;
use std::time::Duration;

use flate2::read::MultiGzDecoder;
use reqwest::blocking::RequestBuilder;

use crate::TileSource;

/// Durée de cache quand le serveur n'en indique pas : 7 jours, comme le demande OpenStreetMap.
const DEFAULT_MAX_AGE: Duration = Duration::from_secs(7 * 24 * 3600);
/// Temps laissé à une image dessinée à la demande.
const SLOW: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Response {
    /// `None` : la version en cache est toujours la bonne (réponse 304).
    pub body: Option<Vec<u8>>,
    pub etag: Option<String>,
    /// Durée pendant laquelle la tuile peut être réutilisée sans redemander.
    pub max_age: Duration,
    /// Le serveur permet de la garder.
    pub kept: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FetchError {
    /// Pas de réponse : hors ligne, délai dépassé, etc.
    Network,
    /// Le serveur a refusé.
    Status(u16),
}

pub trait Fetch: Send + Sync {
    /// `etag` : version déjà en cache, pour ne pas retélécharger une tuile inchangée.
    fn fetch(&self, url: &str, etag: Option<&str>) -> Result<Response, FetchError>;
}

#[derive(Clone)]
pub struct HttpFetcher {
    client: reqwest::blocking::Client,
    /// Pour de longues réponses, lues au fil de leur arrivée : c'est chaque attente qui est limitée, et
    /// non leur durée.
    long: reqwest::blocking::Client,
    referer: Option<String>,
    login: Option<(String, String)>,
    /// Temps laissé à une réponse, si ce n'est pas celui d'une image.
    patience: Option<Duration>,
}

impl HttpFetcher {
    /// `user_agent` doit identifier l'application : OpenStreetMap bloque les valeurs génériques.
    pub fn new(user_agent: &str) -> Result<Self, FetchError> {
        let client = |patience| {
            reqwest::blocking::Client::builder()
                .user_agent(user_agent)
                .connect_timeout(Duration::from_secs(8))
                .timeout(patience)
                .build()
                .map_err(|_| FetchError::Network)
        };
        Ok(Self {
            client: client(Duration::from_secs(20))?,
            long: client(2 * SLOW)?,
            referer: None,
            login: None,
            patience: None,
        })
    }

    /// Le même, avec ce qu'un service demande à chaque fois.
    pub fn to(&self, source: &TileSource) -> Self {
        Self {
            client: self.client.clone(),
            long: self.long.clone(),
            referer: source.referer.clone(),
            login: source.login.clone(),
            // Un service entier dessine souvent ses images à la demande, et prend son temps.
            patience: (source.pyramid.as_ref()).map_or(self.patience, |_| Some(SLOW)),
        }
    }

    /// Demande une longue réponse, à lire au fil de son arrivée. Compressée, elle est souvent dix fois
    /// plus légère.
    /// `patience` : pour la réponse entière.
    pub fn stream(
        &self,
        url: &str,
        patience: Option<Duration>,
    ) -> Result<Box<dyn Read + Send>, FetchError> {
        let mut request = self.long.get(url).header("Accept-Encoding", "gzip");
        if let Some(patience) = patience {
            request = request.timeout(patience);
        }
        let response = self.sign(request).send();
        let response = response.map_err(|_| FetchError::Network)?;
        match response.status().as_u16() {
            200 => {}
            status => return Err(FetchError::Status(status)),
        }
        let encoding = response.headers().get("content-encoding");
        let packed = encoding.is_some_and(|own| own.as_bytes().eq_ignore_ascii_case(b"gzip"));
        Ok(if packed {
            Box::new(MultiGzDecoder::new(response))
        } else {
            Box::new(response)
        })
    }

    /// Ajoute ce que le service demande à chaque fois.
    fn sign(&self, mut request: RequestBuilder) -> RequestBuilder {
        if let Some(referer) = &self.referer {
            request = request.header("Referer", referer);
        }
        if let Some((name, password)) = &self.login {
            request = request.basic_auth(name, Some(password));
        }
        request
    }

    /// Le même, qui attend plus longtemps : certains services mettent près d'une minute à donner la
    /// liste de leurs couches.
    pub fn patient(mut self) -> Self {
        self.patience = Some(2 * SLOW);
        self
    }
}

impl Fetch for HttpFetcher {
    fn fetch(&self, url: &str, etag: Option<&str>) -> Result<Response, FetchError> {
        let mut request = self.client.get(url);
        if let Some(etag) = etag {
            request = request.header("If-None-Match", etag);
        }
        request = self.sign(request);
        if let Some(patience) = self.patience {
            request = request.timeout(patience);
        }
        let response = request.send().map_err(|_| FetchError::Network)?;
        let header = |name: &str| {
            let value = response.headers().get(name)?;
            value.to_str().ok().map(str::to_owned)
        };
        let etag = header("etag");
        let control = header("cache-control");
        let kept = !control.as_deref().is_some_and(|c| c.contains("no-store"));
        let max_age = max_age(control.as_deref(), header("age").as_deref());
        let status = response.status().as_u16();
        let body = match status {
            200 => Some(response.bytes().map_err(|_| FetchError::Network)?.to_vec()),
            304 => None,
            _ => return Err(FetchError::Status(status)),
        };
        Ok(Response {
            body,
            etag,
            max_age,
            kept,
        })
    }
}

/// Durée restante selon les en-têtes : `max-age`, moins l'âge déjà passé dans les relais.
fn max_age(cache_control: Option<&str>, age: Option<&str>) -> Duration {
    let seconds = cache_control.and_then(|value| {
        value
            .split(',')
            .find_map(|part| part.trim().strip_prefix("max-age="))
            .and_then(|v| v.parse::<u64>().ok())
    });
    match seconds {
        Some(seconds) => {
            let age = age.and_then(|v| v.trim().parse().ok()).unwrap_or(0);
            Duration::from_secs(seconds.saturating_sub(age))
        }
        None => DEFAULT_MAX_AGE,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_openstreetmap_cache_headers() {
        let header = "max-age=89784, stale-while-revalidate=604800, stale-if-error=604800";
        assert_eq!(max_age(Some(header), Some("49167")).as_secs(), 40617);
        assert_eq!(max_age(Some("max-age=10"), Some("60")).as_secs(), 0);
        assert_eq!(max_age(None, None), DEFAULT_MAX_AGE);
    }
}
