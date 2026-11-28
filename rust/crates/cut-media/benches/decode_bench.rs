#![forbid(unsafe_code)]

#[cfg(feature = "ffmpeg-native")]
fn main() {
    use cut_media::{export_mp4_native, VideoDecoder};
    use std::time::Instant;

    let width = 1920u32;
    let height = 1080u32;
    let fps = 30u32;
    let total_frames = 24u64;
    let path = std::env::temp_dir().join(format!("cut_decode_bench_{}.mp4", std::process::id()));

    // Pre-generate a simple 1080p moving-bar test clip once outside the decode timer.
    let report = export_mp4_native(width, height, fps, total_frames, &path, &mut |f| {
        let mut rgba = vec![40u8; (width * height * 4) as usize];
        let bar_x = ((f * 40) % u64::from(width)) as u32;
        for y in 0..height {
            for x in bar_x..(bar_x + 80).min(width) {
                let idx = ((y * width + x) * 4) as usize;
                rgba[idx] = 220;
                rgba[idx + 1] = 160;
                rgba[idx + 2] = 60;
                rgba[idx + 3] = 255;
            }
        }
        rgba
    })
    .expect("generate 1080p decode benchmark clip");

    // Disable caching (capacity=1) so every decode call exercises real H.264 decoding.
    let mut decoder = VideoDecoder::open(&path, 1).expect("open benchmark clip");

    let sample_frames = [0u64, 1, 6, 12, 13, 18, 23];
    let start = Instant::now();
    for &f in &sample_frames {
        let decoded = decoder.decode_frame(f).expect("decode benchmark frame");
        assert_eq!((decoded.width, decoded.height), (width, height));
    }
    let elapsed = start.elapsed();
    let ms_per_frame = elapsed.as_secs_f64() * 1000.0 / sample_frames.len() as f64;
    let fps_throughput = 1000.0 / ms_per_frame.max(1e-6);

    println!(
        "[bench] 1080p_decode_throughput ({}, encoder={}): {ms_per_frame:.2} ms/frame ({fps_throughput:.1} fps across {} random/GOP seeks)",
        report.codec_name,
        report.encoder_used,
        sample_frames.len()
    );

    let _ = std::fs::remove_file(&path);

    if let Some(max_ms) = std::env::var("CUT_DECODE_BENCH_MAX_MS_PER_FRAME")
        .ok()
        .and_then(|v| v.parse::<f64>().ok())
    {
        assert!(
            ms_per_frame <= max_ms,
            "Decode benchmark regression: {ms_per_frame:.2} ms/frame exceeded threshold {max_ms:.2} ms/frame"
        );
    }
}

#[cfg(not(feature = "ffmpeg-native"))]
fn main() {
    println!("[bench] 1080p_decode_throughput skipped (ffmpeg-native feature disabled)");
}
