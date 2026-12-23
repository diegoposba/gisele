//! Chargement complet avec un faux réseau : aucun accès à internet.

use std::io::Cursor;
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gisele_core::tile::TileId;
use gisele_io::{
    Fetch, FetchError, HttpFetcher, Response, TileCache, TileEvent, TileLoader, TileSource,
};

const ID: TileId = TileId::new(5, 16, 11);
const HOUR: Duration = Duration::from_secs(3600);
const WAIT: Duration = Duration::from_secs(5);

type Calls = Arc<Mutex<Vec<(String, Option<String>)>>>;

struct FakeNetwork {
    calls: Calls,
    answer: Result<Response, FetchError>,
}

impl Fetch for FakeNetwork {
    fn fetch(&self, url: &str, etag: Option<&str>) -> Result<Response, FetchError> {
        let call = (url.to_owned(), etag.map(str::to_owned));
        self.calls.lock().unwrap().push(call);
        self.answer.clone()
    }
}

fn png(color: [u8; 4]) -> Vec<u8> {
    let mut bytes = Cursor::new(Vec::new());
    image::RgbaImage::from_pixel(2, 2, image::Rgba(color))
        .write_to(&mut bytes, image::ImageFormat::Png)
        .unwrap();
    bytes.into_inner()
}

fn answer(body: Option<Vec<u8>>) -> Result<Response, FetchError> {
    Ok(Response {
        body,
        etag: Some("\"v2\"".into()),
        max_age: HOUR,
    })
}

fn start(
    cache: &TileCache,
    answer: Result<Response, FetchError>,
) -> (TileLoader, Receiver<TileEvent>, Calls) {
    let calls = Calls::default();
    let network = FakeNetwork {
        calls: calls.clone(),
        answer,
    };
    let (sender, receiver) = channel();
    let loader = TileLoader::new(
        TileSource::openstreetmap(),
        cache.clone(),
        Box::new(network),
        move |event| {
            let _ = sender.send(event);
        },
    );
    (loader, receiver, calls)
}

fn first_pixel(event: TileEvent) -> ([u8; 4], bool) {
    match event {
        TileEvent::Loaded {
            image,
            from_network,
            ..
        } => (image.rgba[..4].try_into().unwrap(), from_network),
        TileEvent::Failed { id } => panic!("échec inattendu de {id:?}"),
    }
}

#[test]
fn downloads_once_then_reads_from_disk() {
    let folder = tempfile::tempdir().unwrap();
    let cache = TileCache::new(folder.path());
    let red = [200, 10, 10, 255];

    let (loader, events, calls) = start(&cache, answer(Some(png(red))));
    loader.request(&[ID], &[ID]);
    assert_eq!(first_pixel(events.recv_timeout(WAIT).unwrap()), (red, true));
    let url = "https://tile.openstreetmap.org/5/16/11.png".to_owned();
    assert_eq!(*calls.lock().unwrap(), [(url, None)]);

    // Second lancement, hors ligne : la tuile vient du disque, sans aucune requête.
    let (loader, events, calls) = start(&cache, Err(FetchError::Network));
    loader.request(&[ID], &[ID]);
    assert_eq!(
        first_pixel(events.recv_timeout(WAIT).unwrap()),
        (red, false)
    );
    assert!(events.recv_timeout(Duration::from_millis(200)).is_err());
    assert!(calls.lock().unwrap().is_empty());
}

#[test]
fn expired_tile_is_shown_then_checked() {
    let folder = tempfile::tempdir().unwrap();
    let cache = TileCache::new(folder.path());
    let (old, new) = ([1, 2, 3, 255], [4, 5, 6, 255]);
    cache
        .write(ID, &png(old), Some("\"v1\""), Duration::ZERO)
        .unwrap();

    let (loader, events, calls) = start(&cache, answer(Some(png(new))));
    loader.request(&[ID], &[ID]);
    assert_eq!(
        first_pixel(events.recv_timeout(WAIT).unwrap()),
        (old, false)
    );
    assert_eq!(first_pixel(events.recv_timeout(WAIT).unwrap()), (new, true));
    assert_eq!(calls.lock().unwrap()[0].1.as_deref(), Some("\"v1\""));
    assert!(cache.read(ID).unwrap().fresh);
}

#[test]
fn unchanged_tile_is_kept_and_extended() {
    let folder = tempfile::tempdir().unwrap();
    let cache = TileCache::new(folder.path());
    cache
        .write(ID, &png([9; 4]), Some("\"v1\""), Duration::ZERO)
        .unwrap();
    let (loader, events, _) = start(&cache, answer(None));
    loader.request(&[ID], &[ID]);
    events.recv_timeout(WAIT).unwrap();
    let deadline = std::time::Instant::now() + WAIT;
    while !cache.read(ID).unwrap().fresh {
        assert!(std::time::Instant::now() < deadline, "durée non prolongée");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn failure_is_reported_and_not_hammered() {
    let folder = tempfile::tempdir().unwrap();
    let cache = TileCache::new(folder.path());
    let (loader, events, calls) = start(&cache, Err(FetchError::Status(503)));
    loader.request(&[ID], &[ID]);
    assert_eq!(
        events.recv_timeout(WAIT).unwrap(),
        TileEvent::Failed { id: ID }
    );
    for _ in 0..10 {
        loader.request(&[ID], &[ID]);
    }
    assert!(events.recv_timeout(Duration::from_millis(200)).is_err());
    assert_eq!(calls.lock().unwrap().len(), 1);
}

/// Vérification manuelle du vrai service : `cargo test -p gisele-io -- --ignored`.
#[test]
#[ignore = "accède à internet"]
fn real_openstreetmap_tile() {
    let agent = "Gisele/0.0.1 (+https://github.com/diegoposba/gisele)";
    let url = TileSource::openstreetmap().tile_url(ID);
    let response = HttpFetcher::new(agent).unwrap().fetch(&url, None).unwrap();
    assert!(image::load_from_memory(&response.body.unwrap()).is_ok());
    assert!(response.etag.is_some());
}
