//! Live tests against LRCLIB and the iTunes Search API (network needed):
//!   cargo test --test online -- --ignored --nocapture
use yorify_lib::online;

#[test]
#[ignore]
fn lyrics_and_artwork() {
    tauri::async_runtime::block_on(async {
        let l = online::find_lyrics(
            "Wish You Were Here",
            "Pink Floyd",
            "Wish You Were Here",
            334.0,
        )
        .await
        .unwrap()
        .unwrap();
        let parsed = yorify_lib::lyrics::parse(&l, "online").unwrap();
        println!(
            "lyrics: synced={} lines={} first={:?}",
            parsed.synced,
            parsed.lines.len(),
            parsed
                .lines
                .iter()
                .find(|l| !l.text.is_empty())
                .map(|l| &l.text)
        );
        assert!(parsed.synced && parsed.lines.len() > 10);

        let choices = online::find_artwork("The Wall", "Pink Floyd")
            .await
            .unwrap();
        println!(
            "artwork: {} choices, first: {} — {}",
            choices.len(),
            choices[0].artist,
            choices[0].title
        );
        assert!(!choices.is_empty());
        let bytes = online::download_image(&choices[0].full).await.unwrap();
        let out = std::env::temp_dir().join("yorify-art.jpg");
        let color = yorify_lib::scanner::cover_from_bytes(&bytes, &out).unwrap();
        let img = image::open(&out).unwrap();
        println!(
            "downloaded {} KB → thumbnail {}×{}, accent {color}",
            bytes.len() / 1024,
            img.width(),
            img.height()
        );
        assert_eq!(img.width(), 512);
        // Only Apple's image servers are accepted.
        assert!(online::download_image("https://example.com/x.jpg")
            .await
            .is_err());
    });
}

#[test]
#[ignore]
fn album_from_musicbrainz() {
    tauri::async_runtime::block_on(async {
        let found = online::find_releases("The Dark Side of the Moon", "Pink Floyd").await.unwrap();
        println!("{} releases, first: {:?}", found.len(), found.first());
        let r = found.iter().find(|r| r.tracks == 10).expect("a 10-song edition");
        let d = online::release(&r.id).await.unwrap();
        println!("{} songs, genre {:?}, first {:?}", d.tracks.len(), d.genre, d.tracks.first());
        assert_eq!(d.tracks.len(), 10);
        assert!(d.tracks.iter().any(|t| t.title.contains("Money")));
    });
}

#[test]
#[ignore]
fn autoeq_profiles() {
    use yorify_lib::correction;
    tauri::async_runtime::block_on(async {
        let dir = std::env::temp_dir().join(format!("yorify-autoeq-{}", std::process::id()));
        let list = correction::index(&dir).await.unwrap();
        println!("AutoEQ: {} headphones", list.len());
        assert!(list.len() > 1000);
        let hd650 = list.iter().find(|h| h.name == "Sennheiser HD 650" && h.source.starts_with("oratory1990")).unwrap();
        let (pre, filters) = correction::profile(hd650).await.unwrap();
        println!("HD 650: preamp {pre} dB, {} filters", filters.len());
        assert!(pre < 0.0 && filters.len() >= 5);
        let _ = std::fs::remove_dir_all(&dir);
    });
}
