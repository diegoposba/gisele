//! Chargement complet avec un faux réseau : aucun accès à internet.

use std::io::Cursor;
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gisele_core::tile::TileId;
use gisele_io::{
    Fetch, FetchError, HttpFetcher, Pyramid, Response, TileCache, TileEvent, TileLoader,
    TileSource, Trouble, sample,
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
        kept: true,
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
        other => panic!("échec inattendu : {other:?}"),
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
        TileEvent::Failed {
            id: ID,
            why: Trouble::Network
        }
    );
    for _ in 0..10 {
        loader.request(&[ID], &[ID]);
    }
    assert!(events.recv_timeout(Duration::from_millis(200)).is_err());
    assert_eq!(calls.lock().unwrap().len(), 1);
}

#[test]
fn each_refusal_has_its_reason() {
    let folder = tempfile::tempdir().unwrap();
    let cache = TileCache::new(folder.path());
    let text = Ok(Response {
        // ArcGIS répond ainsi, sans code d'erreur, quand la clé manque.
        body: Some(br#"{"error":{"code":499,"message":"Token Required."}}"#.to_vec()),
        ..answer(None).unwrap()
    });
    let failed = |why| TileEvent::Failed { id: ID, why };
    let cases = [
        (Err(FetchError::Status(403)), failed(Trouble::Refused)),
        (Err(FetchError::Status(401)), failed(Trouble::Refused)),
        (text, failed(Trouble::NotImage)),
        (Err(FetchError::Status(404)), TileEvent::Absent { id: ID }),
    ];
    for (answer, expected) in cases {
        let (loader, events, calls) = start(&cache, answer);
        loader.request(&[ID], &[ID]);
        assert_eq!(events.recv_timeout(WAIT).unwrap(), expected);
        // Ni l'une ni l'autre n'est redemandée aussitôt, et rien n'est gardé.
        loader.request(&[ID], &[ID]);
        assert!(events.recv_timeout(Duration::from_millis(100)).is_err());
        assert_eq!(calls.lock().unwrap().len(), 1);
        assert_eq!(cache.read(ID), None);
    }
}

/// Un service qui n'a d'images que de loin.
struct Coarse;

impl Fetch for Coarse {
    fn fetch(&self, url: &str, _: Option<&str>) -> Result<Response, FetchError> {
        match url {
            "https://un/3/4/2" => answer(Some(png([5; 4]))),
            _ => Err(FetchError::Status(404)),
        }
    }
}

#[test]
fn a_sample_is_found_further_away() {
    let source = TileSource::new("https://un/{z}/{x}/{y}");
    let found = sample(&source, &Coarse, ID, 0).ok().unwrap();
    assert_eq!(found.id, TileId::new(3, 4, 2));
    assert_eq!(
        (found.image.width, &found.image.rgba[..4]),
        (2, &[5; 4][..])
    );
    let nothing = sample(&source, &Coarse, ID, 4).err();
    // Un carré hors de la zone d'un service WMTS n'est pas une panne.
    struct Outside;
    impl Fetch for Outside {
        fn fetch(&self, _: &str, _: Option<&str>) -> Result<Response, FetchError> {
            Err(FetchError::Status(400))
        }
    }
    let trouble = |source| sample(source, &Outside, ID, 4).err();
    assert_eq!(trouble(&source), Some(Trouble::Network));
    let pyramid = Pyramid {
        set: "PM".into(),
        crs: 3857,
        corner: [0.0; 2],
        span: [1.0; 2],
        first: 0,
        levels: Vec::new(),
        depth: 1,
        shifts: Vec::new(),
        north_first: false,
        side: 256,
        within: [0.0, 0.0, 1.0, 1.0],
    };
    let whole = TileSource {
        pyramid: Some(pyramid.into()),
        ..source.clone()
    };
    assert_eq!(trouble(&whole), Some(Trouble::Nothing));
    assert_eq!(nothing, Some(Trouble::Nothing));
}

#[test]
fn a_refusal_after_an_image_is_an_absence() {
    /// Comme beaucoup d'entrepôts de fichiers : refuse ce qu'il n'a pas.
    struct Store;
    impl Fetch for Store {
        fn fetch(&self, url: &str, _: Option<&str>) -> Result<Response, FetchError> {
            match url {
                "https://un/5/16/11" => answer(Some(png([5; 4]))),
                _ => Err(FetchError::Status(403)),
            }
        }
    }
    let folder = tempfile::tempdir().unwrap();
    let (sender, events) = channel();
    let source = TileSource::new("https://un/{z}/{x}/{y}");
    let cache = TileCache::new(folder.path());
    let loader = TileLoader::new(source, cache, Box::new(Store), move |event| {
        let _ = sender.send(event);
    });
    let other = TileId::new(5, 0, 0);
    let refused = TileEvent::Failed {
        id: other,
        why: Trouble::Refused,
    };
    loader.request(&[other], &[other]);
    assert_eq!(
        events.recv_timeout(WAIT).unwrap(),
        refused,
        "la clé ne va pas"
    );
    loader.request(&[ID], &[ID]);
    first_pixel(events.recv_timeout(WAIT).unwrap());
    let third = TileId::new(5, 1, 1);
    loader.request(&[third], &[third]);
    let absent = TileEvent::Absent { id: third };
    assert_eq!(
        events.recv_timeout(WAIT).unwrap(),
        absent,
        "elle va, l'image manque"
    );
}

#[test]
fn what_a_server_wants_forgotten_is_not_kept() {
    let folder = tempfile::tempdir().unwrap();
    let cache = TileCache::new(folder.path());
    let secret = Response {
        kept: false,
        ..answer(Some(png([7; 4]))).unwrap()
    };
    let (loader, events, _) = start(&cache, Ok(secret));
    loader.request(&[ID], &[ID]);
    assert_eq!(first_pixel(events.recv_timeout(WAIT).unwrap()).0, [7; 4]);
    assert_eq!(cache.read(ID), None);
}

#[test]
fn another_service_helps_when_the_first_is_down() {
    /// Seul le second répond.
    struct Half;
    impl Fetch for Half {
        fn fetch(&self, url: &str, _: Option<&str>) -> Result<Response, FetchError> {
            match url {
                "https://deux/5/16/11" => answer(Some(png([3; 4]))),
                _ => Err(FetchError::Status(502)),
            }
        }
    }
    let folder = tempfile::tempdir().unwrap();
    let cache = TileCache::new(folder.path());
    let source = TileSource {
        spare: Some("https://deux/{z}/{x}/{y}".into()),
        ..TileSource::new("https://un/{z}/{x}/{y}")
    };
    let (sender, events) = channel();
    let loader = TileLoader::new(source, cache.clone(), Box::new(Half), move |event| {
        let _ = sender.send(event);
    });
    loader.request(&[ID], &[ID]);
    assert_eq!(first_pixel(events.recv_timeout(WAIT).unwrap()).0, [3; 4]);
    assert_eq!(cache.read(ID), None, "le premier peut revenir");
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
