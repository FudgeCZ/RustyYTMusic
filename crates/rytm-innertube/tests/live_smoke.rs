use rytm_core::AudioQuality;
use rytm_innertube::{InnertubeClient, LyricsFetcher, StreamResolver};
use std::path::PathBuf;

/// Live end-to-end smoke test verifying anonymous YouTube Music Home, Search,
/// ANDROID_MUSIC synced lyrics (per LYRICS_GUIDE.md), and direct audio stream resolution.
#[tokio::test]
#[ignore = "hits live YouTube Music Innertube API"]
async fn live_innertube_search_lyrics_and_stream() {
    let client = InnertubeClient::new(None).unwrap();

    // 1. Anonymous Home feed
    let home = client.get_home(None).await.expect("get_home failed");
    assert!(!home.sections.is_empty(), "Expected non-empty home sections");

    // 2. Search for song
    let sr = client
        .search("Ed Sheeran Shape of You")
        .await
        .expect("search failed");
    let song = sr
        .songs
        .first()
        .expect("Expected at least one ATV song result");
    assert!(!song.video_id.is_empty());

    // 3. Synced lyrics via ANDROID_MUSIC / LRCLIB
    let fetcher = LyricsFetcher::new(client.clone());
    let lyrics = fetcher
        .fetch_for_track(song)
        .await
        .expect("lyrics fetch failed")
        .expect("expected lyrics for Shape of You");
    assert!(lyrics.is_synced, "Expected synced lyrics");
    assert!(
        lyrics.lines.len() >= 10,
        "Expected >=10 timed lyric lines, got {}",
        lyrics.lines.len()
    );

    // 4. Direct audio stream resolution (with yt-dlp fallback enabled, matching app runtime)
    let yt_dlp_bin = directories::BaseDirs::new()
        .map(|b| b.data_local_dir().join("RustyYTMusic").join("bin").join("yt-dlp.exe"))
        .unwrap_or_else(|| PathBuf::from("yt-dlp.exe"));
    let resolver = StreamResolver::new(client, yt_dlp_bin, true);
    let stream = resolver
        .resolve(&song.video_id, AudioQuality::High)
        .await
        .expect("stream resolution failed");
    assert!(stream.url.starts_with("https://"));
    println!(
        "LIVE SMOKE OK: song='{}' ({}) | lyrics={} ({} lines) | stream={} ({} bps)",
        song.title,
        song.video_id,
        lyrics.source.label(),
        lyrics.lines.len(),
        stream.source_client,
        stream.bitrate
    );
}
