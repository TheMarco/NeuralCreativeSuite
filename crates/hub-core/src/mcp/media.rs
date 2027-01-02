//! Convert an MCP result into the existing, typed review contract. A URL
//! never reaches an editor, and an asset request never inherits credentials.
use super::*;
use base64::{engine::general_purpose::STANDARD, Engine};
use std::io::Cursor;

const INVALID: Error = Error("INVALID_ARTIFACT");
const LARGE: Error = Error("QUOTA_EXCEEDED");
enum Source {
    Inline(Vec<u8>),
    Link(String),
}
fn matching(kind: &str, mime: &str) -> bool {
    let mime = mime
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    matches!(
        (kind, mime.as_str()),
        (_, "application/octet-stream")
            | (
                "audio.wav.v1",
                "audio/mpeg" | "audio/mp3" | "audio/wav" | "audio/x-wav"
            )
            | ("video.mp4.v1", "video/mp4")
            | ("image.png.v1", "image/jpeg" | "image/png" | "image/webp")
            | ("svg.v1", "image/svg+xml")
    )
}
// Type-specific fields may hold either a base64 file or an opaque ID.
// Ignore obvious non-media before the candidate cap and still visit siblings.
// convert() validates the full file before it can be delivered.
fn embedded(value: &Value, kind: &str, out: &mut Vec<Source>) {
    if out.len() >= 16 {
        return;
    }
    let Some(raw) = value.as_str() else {
        return;
    };
    let Ok(data) = STANDARD.decode(raw.trim()) else {
        return;
    };
    let plausible = match kind {
        "image.png.v1" => matches!(
            image::guess_format(&data),
            Ok(image::ImageFormat::Png | image::ImageFormat::Jpeg | image::ImageFormat::WebP)
        ),
        "video.mp4.v1" => data.get(4..8) == Some(b"ftyp"),
        "audio.wav.v1" => {
            data.starts_with(b"RIFF")
                || data.starts_with(b"ID3")
                || matches!(data.as_slice(), [0xff, second, ..] if second & 0xe0 == 0xe0)
        }
        "svg.v1" => data.trim_ascii_start().starts_with(b"<"),
        _ => false,
    };
    if plausible {
        out.push(Source::Inline(data));
    }
}
// Follow only known media containers, never arbitrary URLs in prose,
// thumbnails, licensing links or job/status pages.
fn candidates(v: &Value, kind: &str, depth: u8, out: &mut Vec<Source>) {
    if depth > 12 || out.len() >= 16 || v["isError"] == true {
        return;
    }
    if let Some(list) = v.as_array() {
        for n in list.iter().take(32) {
            candidates(n, kind, depth + 1, out);
        }
        return;
    }
    if let Some(s) = v.as_str() {
        let s = s.trim();
        if s.starts_with("https://") && s.len() <= 8192 {
            let path = s.split('?').next().unwrap_or("").to_ascii_lowercase();
            let expected = match path.rsplit('.').next().unwrap_or("") {
                "png" | "jpg" | "jpeg" | "webp" => "image.png.v1",
                "svg" => "svg.v1",
                "wav" | "mp3" => "audio.wav.v1",
                "mp4" => "video.mp4.v1",
                _ => kind,
            };
            if expected == kind {
                out.push(Source::Link(s.to_string()));
            }
        } else if kind == "svg.v1" && (s.starts_with("<svg") || s.starts_with("<?xml")) {
            out.push(Source::Inline(s.as_bytes().to_vec()));
        } else if let Some((mime, data)) = s
            .strip_prefix("data:")
            .and_then(|a| a.split_once(";base64,"))
        {
            if matching(kind, mime) {
                if let Ok(b) = STANDARD.decode(data) {
                    out.push(Source::Inline(b));
                }
            }
        } else if depth < 4 && (s.starts_with('{') || s.starts_with('[')) {
            if let Ok(n) = serde_json::from_str(s) {
                candidates(&n, kind, depth + 1, out);
            }
        }
        return;
    }
    if !v.is_object() {
        return;
    }
    if v["mimeType"]
        .as_str()
        .or_else(|| v["mime_type"].as_str())
        .is_some_and(|m| !matching(kind, m))
    {
        return;
    }
    let keys = match kind {
        "audio.wav.v1" => ["audio_base64", "audio", "audio_url"],
        "video.mp4.v1" => ["video_base64", "video", "video_url"],
        "svg.v1" => ["svg_base64", "svg", "svg_url"],
        _ => ["image_base64", "image", "image_url"],
    };
    for key in ["blob", "data", "base64", keys[0], keys[1]] {
        embedded(&v[key], kind, out);
    }
    for key in [
        "structuredContent",
        "output",
        "result",
        "resource",
        keys[1],
        keys[2],
        "assets",
        "downloadUrl",
        "download_url",
        "data",
        "content",
        "url",
        "uri",
        "text",
    ] {
        if let Some(child) = v.get(key) {
            candidates(child, kind, depth + 1, out);
        }
    }
    let plural = match kind {
        "video.mp4.v1" => "videos",
        "audio.wav.v1" => "audios",
        "svg.v1" => "svgs",
        _ => "images",
    };
    if let Some(child) = v.get(plural) {
        if let Some(entries) = child.as_array() {
            for entry in entries.iter().take(32) {
                if out.len() >= 16 {
                    break;
                }
                embedded(entry, kind, out);
                candidates(entry, kind, depth + 1, out);
            }
        } else {
            embedded(child, kind, out);
            candidates(child, kind, depth + 1, out);
        }
    }
}
// Signed download URLs often lack file extensions. Prefer a completed,
// explicitly typed result to any dashboard, thumbnail or preview. Delivery
// still goes through the public-address checks and the full file decoder.
fn completed_links(v: &Value, kind: &str) -> Vec<Source> {
    let mut found = Vec::new();
    if v["structuredContent"].is_object() && v["structuredContent"]["all_completed"] != true {
        return found;
    }
    let Some(body) = gateway::body(v) else {
        return found;
    };
    if body["all_completed"] != true || body["has_failures"] == true || v["isError"] == true {
        return found;
    }
    let tag = match kind {
        "audio.wav.v1" => "audio",
        "video.mp4.v1" => "video",
        "image.png.v1" => "image",
        _ => return found,
    };
    for (collection, fields) in [
        (
            "generation_links",
            &["download_url", "fallback_download_url"][..],
        ),
        ("media", &["master_url"][..]),
    ] {
        for item in body[collection].as_array().into_iter().flatten().take(32) {
            if item["kind"] != tag {
                continue;
            }
            for key in fields {
                if item[*key]
                    .as_str()
                    .is_some_and(|s| s.starts_with("https://"))
                {
                    candidates(&item[*key], kind, 0, &mut found);
                }
            }
        }
    }
    found
}
pub(super) fn has_artifact(v: &Value, kind: &str) -> bool {
    if !completed_links(v, kind).is_empty() {
        return true;
    }
    let mut found = vec![];
    candidates(v, kind, 0, &mut found);
    found.iter().any(|src| match src {
        Source::Inline(_) => true,
        Source::Link(url) => {
            let path = url
                .split(['?', '#'])
                .next()
                .unwrap_or_default()
                .to_ascii_lowercase();
            matches!(
                path.rsplit('.').next(),
                Some("mp4" | "wav" | "mp3" | "svg" | "png" | "jpg" | "jpeg" | "webp")
            ) || [
                "image_url",
                "audio_url",
                "video_url",
                "svg_url",
                "downloadUrl",
                "download_url",
            ]
            .iter()
            .any(|k| v["structuredContent"][k] == *url)
        }
    })
}
pub(super) fn has_candidates(v: &Value, kind: &str) -> bool {
    let mut found = completed_links(v, kind);
    if found.is_empty() {
        candidates(v, kind, 0, &mut found);
    }
    !found.is_empty()
}
pub(super) async fn product(
    v: &Value,
    kind: &'static str,
    local: bool,
    policy: Policy,
) -> Result<catalog::Product> {
    if v["isError"] == true {
        return Err(Error("PROVIDER_ERROR"));
    }
    let mut found = completed_links(v, kind);
    if found.is_empty() {
        candidates(v, kind, 0, &mut found);
    }
    let priority = |s: &Source| match s {
        Source::Inline(_) => 0,
        Source::Link(url) => {
            let path = url.split('?').next().unwrap_or("").to_ascii_lowercase();
            if [
                ".wav", ".mp3", ".mp4", ".jpg", ".jpeg", ".png", ".webp", ".svg",
            ]
            .iter()
            .any(|ext| path.ends_with(ext))
            {
                1
            } else {
                2
            }
        }
    };
    found.sort_by_key(priority);
    let mut seen = std::collections::HashSet::new();
    found.retain(|s| {
        use sha2::{Digest, Sha256};
        let bytes = match s {
            Source::Inline(b) => b.as_slice(),
            Source::Link(url) => url.as_bytes(),
        };
        seen.insert(Sha256::digest(bytes))
    });
    // A link can point to the same embedded file, or to a provider dashboard.
    // Only count distinct results of the same representation.
    let mut remaining = [0usize; 3];
    for candidate in &found {
        remaining[priority(candidate)] += 1;
    }
    let mut reason = Error("UNSUPPORTED_OUTPUT");
    for candidate in found.into_iter().take(3) {
        let rank = priority(&candidate);
        remaining[rank] -= 1;
        match decode(candidate, kind, local, &policy).await {
            Ok(mut product) => {
                product.output["providerMedia"] = json!(true);
                if rank < 2 && remaining[rank] > 0 {
                    product.output["additionalResults"] = json!(true);
                }
                return Ok(product);
            }
            Err(e) if e == OFFLINE || e == LARGE => return Err(e),
            Err(e) => reason = e,
        }
    }
    Err(reason)
}
async fn decode(
    src: Source,
    kind: &'static str,
    local: bool,
    policy: &Policy,
) -> Result<catalog::Product> {
    let max = match kind {
        "svg.v1" => 32768,
        "image.png.v1" => 64 << 20,
        _ => 200 << 20,
    };
    let data = match src {
        Source::Inline(b) => b,
        Source::Link(s) => {
            // Allow a signed query only on the single GET, after validating
            // and pinning the origin. No redirects, local endpoints or cookies.
            if local
                || s.contains(['#', '\\'])
                || s.chars().any(|c| c.is_whitespace() || c.is_control())
            {
                return Err(net::DENIED);
            }
            let (base, query) = s
                .split_once('?')
                .map_or((s.as_str(), None), |(b, q)| (b, Some(q)));
            let mut url = net::address(base, false)?;
            if url.port().is_some() {
                return Err(net::DENIED);
            }
            let client = net::client(&url, false).await?;
            url.set_query(query);
            policy.check()?;
            let res = client
                .get(url)
                .timeout(Duration::from_secs(120))
                .send()
                .await
                .map_err(net::network_error)?;
            if res.status() != reqwest::StatusCode::OK {
                return Err(INVALID);
            }
            let mut bytes = net::bounded(res, max).await?;
            std::mem::take(&mut *bytes)
        }
    };
    if data.is_empty() || data.len() > max {
        return Err(INVALID);
    }
    tokio::task::spawn_blocking(move || convert(data, kind))
        .await
        .map_err(|_| INVALID)?
}
fn convert(data: Vec<u8>, kind: &str) -> Result<catalog::Product> {
    let (mime, bytes, output) = match kind {
        "image.png.v1" => {
            let mut reader = image::ImageReader::new(Cursor::new(data))
                .with_guessed_format()
                .map_err(|_| INVALID)?;
            if !matches!(
                reader.format(),
                Some(image::ImageFormat::Png | image::ImageFormat::WebP | image::ImageFormat::Jpeg)
            ) {
                return Err(INVALID);
            }
            let mut limits = image::Limits::default();
            limits.max_image_width = Some(8192);
            limits.max_image_height = Some(8192);
            limits.max_alloc = Some(128 << 20);
            reader.limits(limits);
            let image = reader.decode().map_err(|_| INVALID)?;
            let (width, height) = (image.width(), image.height());
            if width * height > 33_554_432 {
                return Err(LARGE);
            }
            let mut out = Cursor::new(Vec::new());
            image
                .write_to(&mut out, image::ImageFormat::Png)
                .map_err(|_| INVALID)?;
            if out.get_ref().len() > 64 << 20 {
                return Err(LARGE);
            }
            (
                "image/png",
                out.into_inner(),
                json!({"kind":kind,"width":width,"height":height,"message":format!("{width} × {height} PNG")}),
            )
        }
        "audio.wav.v1" => {
            let (wav, rate, channels) = audio(data)?;
            let samples = (wav.len() - 44) / (2 * channels);
            (
                "audio/wav",
                wav,
                json!({"kind":kind,"samples":samples,"rate":rate,"channels":channels,"message":format!("PCM · {channels} ch · {rate} Hz")}),
            )
        }
        "video.mp4.v1" if video(&data) => (
            "video/mp4",
            data,
            json!({"kind":kind,"message":"MP4 video"}),
        ),
        "svg.v1" => {
            let raw = std::str::from_utf8(&data).map_err(|_| INVALID)?.trim();
            let svg = if raw.starts_with("<?xml ") {
                raw.split_once("?>").ok_or(INVALID)?.1.trim()
            } else {
                raw
            };
            if !vector(svg.as_bytes()) {
                return Err(INVALID);
            }
            (
                "image/svg+xml",
                svg.as_bytes().to_vec(),
                json!({"kind":kind,"message":"SVG artwork"}),
            )
        }
        _ => return Err(INVALID),
    };
    Ok(catalog::Product {
        output,
        media: Some((mime, bytes)),
    })
}

// Decode, then rebuild a plain PCM file. Preserve the original rate and
// channel layout rather than silently downmixing music or retiming speech.
fn audio(data: Vec<u8>) -> Result<(Vec<u8>, u32, usize)> {
    use symphonia::core::{
        audio::SampleBuffer, errors::Error as DecodeError, io::MediaSourceStream, probe::Hint,
    };
    let stream = MediaSourceStream::new(Box::new(Cursor::new(data)), Default::default());
    let mut demux = symphonia::default::get_probe()
        .format(
            &Hint::new(),
            stream,
            &Default::default(),
            &Default::default(),
        )
        .map_err(|_| INVALID)?
        .format;
    let track = demux.default_track().ok_or(INVALID)?;
    let track_id = track.id;
    let mut codec = symphonia::default::get_codecs()
        .make(&track.codec_params, &Default::default())
        .map_err(|_| INVALID)?;
    let mut spec = None;
    let mut wav = vec![0u8; 44];
    loop {
        let packet = match demux.next_packet() {
            Ok(p) => p,
            Err(DecodeError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            _ => return Err(INVALID),
        };
        if packet.track_id() != track_id {
            continue;
        }
        let audio = codec.decode(&packet).map_err(|_| INVALID)?;
        let s = *audio.spec();
        if !(1..=2).contains(&s.channels.count())
            || !(8000..=192000).contains(&s.rate)
            || spec.is_some_and(|v| v != s)
        {
            return Err(INVALID);
        }
        spec = Some(s);
        let mut samples = SampleBuffer::<i16>::new(audio.capacity() as u64, s);
        samples.copy_interleaved_ref(audio);
        if wav.len() + samples.len() * 2 > 200 << 20 {
            return Err(LARGE);
        }
        for v in samples.samples() {
            wav.extend_from_slice(&v.to_le_bytes());
        }
    }
    let s = spec.filter(|_| wav.len() > 44).ok_or(INVALID)?;
    let ch = s.channels.count() as u16;
    let count = wav.len() as u32 - 44;
    let mut head = b"RIFF".to_vec();
    head.extend((36 + count).to_le_bytes());
    head.extend(b"WAVEfmt ");
    head.extend(16u32.to_le_bytes());
    head.extend(1u16.to_le_bytes());
    head.extend(ch.to_le_bytes());
    head.extend(s.rate.to_le_bytes());
    head.extend((s.rate * ch as u32 * 2).to_le_bytes());
    head.extend((ch * 2).to_le_bytes());
    head.extend(16u16.to_le_bytes());
    head.extend(b"data");
    head.extend(count.to_le_bytes());
    wav[..44].copy_from_slice(&head);
    Ok((wav, s.rate, ch as usize))
}

// Require a movie container with a video track, not just an MP4 suffix or
// an audio-only M4A. The editor probes the codecs before importing media.
fn boxes(mut b: &[u8], path: &[&[u8; 4]]) -> bool {
    while b.len() >= 8 {
        let size = u32::from_be_bytes(b[..4].try_into().unwrap());
        let (n, h) = match size {
            0 => (b.len(), 8),
            1 if b.len() >= 16 => (
                u64::from_be_bytes(b[8..16].try_into().unwrap()) as usize,
                16,
            ),
            n => (n as usize, 8),
        };
        if n < h || n > b.len() {
            return false;
        }
        if &b[4..8] == path[0] {
            let body = &b[h..n];
            if path.len() == 1 {
                return if path[0] == b"hdlr" {
                    body.get(8..12) == Some(b"vide")
                } else {
                    !body.is_empty()
                };
            }
            if boxes(body, &path[1..]) {
                return true;
            }
        }
        b = &b[n..];
    }
    false
}
fn video(b: &[u8]) -> bool {
    b.get(4..8) == Some(b"ftyp")
        && boxes(b, &[b"mdat"])
        && boxes(b, &[b"moov", b"trak", b"mdia", b"hdlr"])
}
fn vector(data: &[u8]) -> bool {
    use quick_xml::{events::Event, Reader};
    if data.len() > 32768 || std::str::from_utf8(data).is_err() {
        return false;
    }
    let mut reader = Reader::from_reader(data);
    reader.config_mut().expand_empty_elements = true;
    let (mut depth, mut count) = (0, 0);
    loop {
        match reader.read_event() {
            Ok(Event::Start(tag)) => {
                let name = tag.name();
                if depth == 0 {
                    if count != 0
                        || name.as_ref() != "svg"
                        || tag
                            .try_get_attribute("xmlns")
                            .ok()
                            .flatten()
                            .is_none_or(|a| a.value.as_ref() != "http://www.w3.org/2000/svg")
                        || tag.try_get_attribute("viewBox").ok().flatten().is_none()
                    {
                        return false;
                    }
                } else if !matches!(
                    name.as_ref(),
                    "g" | "path" | "rect" | "circle" | "ellipse" | "line" | "polyline" | "polygon"
                ) {
                    return false;
                }
                for attr in tag.attributes() {
                    let Ok(a) = attr else { return false };
                    if !matches!(
                        a.key.as_ref(),
                        "xmlns"
                            | "viewBox"
                            | "width"
                            | "height"
                            | "d"
                            | "x"
                            | "y"
                            | "x1"
                            | "x2"
                            | "y1"
                            | "y2"
                            | "rx"
                            | "ry"
                            | "cx"
                            | "cy"
                            | "r"
                            | "points"
                            | "stroke"
                            | "fill"
                            | "stroke-width"
                            | "opacity"
                            | "stroke-linejoin"
                            | "stroke-linecap"
                            | "stroke-opacity"
                            | "fill-opacity"
                            | "fill-rule"
                    ) {
                        return false;
                    }
                    if a.key.as_ref() == "xmlns" {
                        if depth != 0 || a.value.as_ref() != "http://www.w3.org/2000/svg" {
                            return false;
                        }
                    } else if a.value.len() > 4096
                        || !a.value.chars().all(|c| {
                            c.is_ascii_alphanumeric()
                                || c.is_ascii_whitespace()
                                || " .,#+-".contains(c)
                        })
                    {
                        return false;
                    }
                }
                count += 1;
                depth += 1;
                if count > 33 {
                    return false;
                }
            }
            Ok(Event::End(_)) if depth > 0 => depth -= 1,
            Ok(Event::Text(t)) if t.as_ref().trim().is_empty() => {}
            Ok(Event::Eof) => return depth == 0 && count > 1,
            _ => return false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nested_results_in_text_are_found() {
        let mut results = vec![];
        let text =
            json!({"images":[{"url":"https://example.org/result.png?expires=test"}]}).to_string();
        candidates(
            &json!({"content":[{"type":"text","text":text}]}),
            "image.png.v1",
            0,
            &mut results,
        );
        assert!(matches!(&results[..],[Source::Link(s)] if s.ends_with("expires=test")));
        results.clear();
        candidates(
            &json!({"structuredContent":{"videos":[{"url":"https://example.org/movie.mp4"}]}}),
            "video.mp4.v1",
            0,
            &mut results,
        );
        assert!(matches!(&results[..],[Source::Link(s)] if s.ends_with("movie.mp4")));
        let (_, png) = catalog::execute(
            catalog::lookup("image.swatch.v1").unwrap(),
            &json!({"seed":"#337788"}),
        )
        .unwrap()
        .media
        .unwrap();
        results.clear();
        candidates(
            &json!({"structuredContent":{"image":STANDARD.encode(&png)}}),
            "image.png.v1",
            0,
            &mut results,
        );
        assert!(matches!(&results[..],[Source::Inline(bytes)] if bytes == &png));
        results.clear();
        candidates(
            &json!({"structuredContent":{"images":[STANDARD.encode(&png)]}}),
            "image.png.v1",
            0,
            &mut results,
        );
        assert!(matches!(&results[..],[Source::Inline(bytes)] if bytes == &png));
        results.clear();
        candidates(
            &json!({"structuredContent":{"video":"vid12345","video_url":"https://example.org/movie.mp4"}}),
            "video.mp4.v1",
            0,
            &mut results,
        );
        assert!(matches!(&results[..],[Source::Link(s)] if s.ends_with("movie.mp4")));
    }
    #[tokio::test]
    async fn selects_matching_media_ignores_thumbnail_and_refuses_mislabeled_data() {
        let (_temp, db) = super::super::tests::database(true);
        let video = include_bytes!("../../../../fixtures/editor/gray.mp4");
        let encoded = STANDARD.encode(video);
        let reply = json!({"content":[
            {"type":"image","mimeType":"image/png","data":STANDARD.encode(b"thumbnail")},
            {"type":"text","text":"https://example.org/dashboard"},
            {"type":"resource","resource":{"mimeType":"video/mp4","blob":encoded}}
        ]});
        let p = product(&reply, "video.mp4.v1", true, Policy(db.clone()))
            .await
            .unwrap();
        assert_eq!(p.media.unwrap().1, video);
        assert!(p.output.get("additionalResults").is_none());
        let mut linked = reply.clone();
        linked["content"][1]["text"] = json!("https://example.org/copy.mp4");
        let linked = product(&linked, "video.mp4.v1", true, Policy(db.clone()))
            .await
            .unwrap();
        assert!(linked.output.get("additionalResults").is_none());
        for kind in ["svg.v1", "image.png.v1", "audio.wav.v1"] {
            assert!(product(&reply, kind, true, Policy(db.clone()))
                .await
                .is_err());
            assert!(convert(video.to_vec(), kind).is_err());
        }
        let mut audio_only = video.to_vec();
        let i = audio_only.windows(4).position(|v| v == b"vide").unwrap();
        audio_only[i..i + 4].copy_from_slice(b"soun");
        assert!(convert(audio_only, "video.mp4.v1").is_err());
        for v in [
            json!({"isError":true,"data":encoded}),
            json!({"structuredContent":{"job_id":"abc"}}),
            json!({"content":[{"text":"https://127.0.0.1/asset.mp4?key=test"}]}),
            json!({"content":[{"text":"http://localhost/a.mp4"}]}),
        ] {
            assert!(product(&v, "video.mp4.v1", false, Policy(db.clone()))
                .await
                .is_err());
        }
        assert!(convert(
            br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1 1"><script/></svg>"#
                .to_vec(),
            "svg.v1"
        )
        .is_err());
    }
}
