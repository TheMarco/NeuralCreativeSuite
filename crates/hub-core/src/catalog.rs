use crate::{field, Error, Result};
use serde_json::{json, Value};
use std::collections::BTreeMap;
pub const APPS: [&str; 4] = ["chroma", "vektor", "audacity", "ovp"];
const DESIGN: &[&str] = &["chroma", "vektor"];
pub struct Operation {
    pub id: &'static str,
    pub provider: &'static str,
    pub name: &'static str,
    pub apps: &'static [&'static str],
    pub kind: &'static str,
    pub description: &'static str,
}
macro_rules! op {
    ($id:expr,$provider:expr,$name:expr,$apps:expr,$kind:expr,$description:expr) => {
        Operation {
            id: $id,
            provider: $provider,
            name: $name,
            apps: $apps,
            kind: $kind,
            description: $description,
        }
    };
}
// Manager-only media deliveries. These have independent grants and never
// enter calls.prepare, preview.run, or the public list of callable operations.
pub(crate) static DELIVERIES: &[Operation] = &[
    op!(
        "mcp.image.v1",
        "mcp.media",
        "Provider images",
        &["chroma", "ovp"],
        "image.png.v1",
        "Provider images"
    ),
    op!(
        "mcp.audio.v1",
        "mcp.media",
        "Provider audio",
        &["audacity", "ovp"],
        "audio.wav.v1",
        "Provider audio"
    ),
    op!(
        "mcp.video.v1",
        "mcp.media",
        "Provider video",
        &["ovp"],
        "video.mp4.v1",
        "Provider video"
    ),
    op!(
        "mcp.vector.v1",
        "mcp.media",
        "Provider vectors",
        &["vektor"],
        "svg.v1",
        "Provider vectors"
    ),
];
pub static OPS: &[Operation] = &[
    op!(
        "icon.search.v1",
        "suite.icons.core",
        "Lucide",
        DESIGN,
        "svg.v1",
        "Search 12 editable SVG icons. Lucide contributors · ISC license."
    ),
    op!(
        "palette.local.v1",
        "suite.color.local",
        "Local color",
        DESIGN,
        "paletteRoles.v1",
        "Create a three-role sRGB palette with a contrasting foreground."
    ),
    op!(
        "font.search.v1",
        "suite.fonts.index",
        "Font index",
        DESIGN,
        "fontMatches.v1",
        "Look up family names. Check availability in your editor."
    ),
    op!(
        "audio.tone.v1",
        "suite.audio.tone",
        "Reference tone",
        &["audacity", "ovp"],
        "audio.wav.v1",
        "Create a mono 48 kHz reference tone with short fades."
    ),
    op!(
        "image.swatch.v1",
        "suite.image.swatch",
        "Color card",
        &["chroma", "ovp"],
        "image.png.v1",
        "Create a solid 512 × 512 sRGB color card."
    ),
    op!(
        "palette.generate.v1",
        "google.design",
        "Google Design",
        DESIGN,
        "paletteRoles.v1",
        "Get Material color roles for one color from design.googleapis.com."
    ),
    op!(
        "font.find.v1",
        "google.design",
        "Google Design",
        DESIGN,
        "fontMatches.v1",
        "Search for Google font names."
    ),
    op!(
        "icon.find.v1",
        "google.design",
        "Google Design",
        DESIGN,
        "iconMatches.v1",
        "Search Material Symbols names."
    ),
];
impl Operation {
    pub fn local(&self) -> bool {
        self.provider.starts_with("suite.")
    }
    pub fn eligible(&self, app: &str) -> bool {
        self.apps.contains(&app)
    }
    pub fn normalize(&self, args: &Value) -> Result<Value> {
        let map = args.as_object().ok_or(Error("INVALID_PARAMS"))?;
        if self.kind == "audio.wav.v1" {
            let f = args["frequency"]
                .as_f64()
                .filter(|n| (20.0..=20000.0).contains(n))
                .ok_or(Error("INVALID_PARAMS"))?;
            let d = args["duration"]
                .as_f64()
                .filter(|n| (0.05..=10.0).contains(n))
                .ok_or(Error("INVALID_PARAMS"))?;
            if map.len() != 2 {
                return Err(Error("INVALID_PARAMS"));
            }
            return Ok(json!({"frequency":f,"duration":d}));
        }
        if map.len() != 1 {
            return Err(Error("INVALID_PARAMS"));
        }
        if matches!(self.kind, "paletteRoles.v1" | "image.png.v1") {
            let seed = field(args, "seed")?;
            if !color(seed) {
                return Err(Error("INVALID_PARAMS"));
            }
            Ok(json!({"seed":seed.to_ascii_uppercase()}))
        } else {
            let q = field(args, "query")?.trim();
            if q.is_empty()
                || q.len() > 64
                || !q.chars().all(|c| c.is_alphanumeric() || " -_".contains(c))
            {
                return Err(Error("INVALID_PARAMS"));
            }
            Ok(json!({"query":q}))
        }
    }
}
pub fn color(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|b| b.is_ascii_hexdigit())
}
pub fn lookup(op: &str) -> Result<&'static Operation> {
    OPS.iter()
        .find(|x| x.id == op)
        .ok_or(Error("FEATURE_UNAVAILABLE"))
}
pub fn cards(app: &str) -> Vec<Value> {
    let mut rows = vec![];
    for op in OPS {
        if app != "manager" && !op.eligible(app) {
            continue;
        }
        if rows.iter().any(|v: &Value| v["id"] == op.provider) {
            continue;
        }
        let ops = OPS
            .iter()
            .filter(|v| v.provider == op.provider)
            .map(|v| v.id)
            .collect::<Vec<_>>();
        rows.push(json!({"id":op.provider,"name":op.name,"offline":op.local(),"apps":op.apps,"operations":ops,"status":"available","category":op.kind.split('.').next(),"description":op.description}));
    }
    let mut add = |id: &str, name: &str, apps: &[&str], category: &str, desc: &str| {
        if app == "manager" || apps.contains(&app) {
            rows.push(json!({"id":id,"name":name,"apps":apps,"category":category,"description":desc,"offline":false,"operations":[],"status":"unverified"}))
        }
    };
    for p in legacy()["providers"].as_array().unwrap() {
        // Discovery hints only. Execution is gated by the connected
        // account's tools and the specific editor request.
        let apps: &[&str] = match p["id"].as_str() {
            Some("fal" | "scenario" | "replicate" | "huggingface" | "hedra") => {
                &["chroma", "audacity", "ovp"]
            }
            _ => &["chroma", "ovp"],
        };
        add(
            p["definitionId"].as_str().unwrap(),
            p["name"].as_str().unwrap(),
            apps,
            p["category"].as_str().unwrap(),
            p["tagline"].as_str().unwrap(),
        )
    }
    add(
        "dreamina.remote",
        "Dreamina",
        &["chroma", "ovp"],
        "video",
        "Generate images and video with Dreamina.",
    );
    add(
        "recraft.remote",
        "Recraft",
        &["chroma", "vektor", "ovp"],
        "vector",
        "Vector illustration and graphic design.",
    );
    for (id, n) in [
        ("audio.suno", "Suno"),
        ("audio.elevenlabs", "ElevenLabs"),
        ("audio.tts-local", "Local speech server"),
    ] {
        add(
            id,
            n,
            &["audacity", "ovp"],
            "audio",
            match id {
                "audio.suno" => "Music and sound generation.",
                "audio.elevenlabs" => "Speech, voices and sound effects.",
                _ => "Use an installed speech server on this Mac.",
            },
        )
    }
    rows
}
pub fn legacy() -> &'static Value {
    static DATA: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
    DATA.get_or_init(|| serde_json::from_str(include_str!("../../../catalog/chroma.json")).unwrap())
}
pub struct Product {
    pub output: Value,
    pub media: Option<(&'static str, Vec<u8>)>,
}
pub fn execute(op: &Operation, args: &Value) -> Result<Product> {
    let a = op.normalize(args)?;
    let mut media = None;
    let output = match op.id {
        "palette.local.v1" | "image.swatch.v1" => {
            let s = a["seed"].as_str().unwrap();
            let rgb = hex::decode(&s[1..]).unwrap();
            if op.kind == "image.png.v1" {
                let mut bytes = vec![];
                {
                    let mut enc = png::Encoder::new(&mut bytes, 512, 512);
                    enc.set_color(png::ColorType::Rgb);
                    enc.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
                    let mut writer = enc.write_header().map_err(|_| Error("INVALID_ARTIFACT"))?;
                    writer
                        .write_image_data(&rgb.repeat(512 * 512))
                        .map_err(|_| Error("INVALID_ARTIFACT"))?;
                }
                media = Some(("image/png", bytes));
                json!({"kind":op.kind,"width":512,"height":512,"message":"512 × 512 PNG"})
            } else {
                let l: f64 = rgb
                    .iter()
                    .zip([0.2126, 0.7152, 0.0722])
                    .map(|(n, m)| {
                        let v = *n as f64 / 255.;
                        m * if v <= 0.04045 {
                            v / 12.92
                        } else {
                            ((v + 0.055) / 1.055).powf(2.4)
                        }
                    })
                    .sum();
                let tint = rgb.iter().map(|x| 255 - (255 - *x) / 4).collect::<Vec<_>>();
                json!({"kind":op.kind,"theme":"LIGHT","roles":{"primary":s,"on_primary":if l>0.179{"#000000"}else{"#FFFFFF"},"primary_container":format!("#{}",hex::encode_upper(tint))},"contrast":((l+0.05)/0.05).max(1.05/(l+0.05))})
            }
        }
        "icon.search.v1" => {
            let q = a["query"].as_str().unwrap().to_lowercase();
            let q = if q == "home" { "house" } else { &q };
            let icons: BTreeMap<String, String> =
                serde_json::from_str(include_str!("../../../catalog/lucide.json")).unwrap();
            let matches = icons.keys().filter(|n| n.contains(q)).collect::<Vec<_>>();
            let name = matches.first().ok_or(Error("TOOL_MISSING"))?;
            let svg = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="24" height="24">{}</svg>"#,
                icons[*name]
            );
            media = Some(("image/svg+xml", svg.into_bytes()));
            json!({"kind":"svg.v1","matches":matches,"name":name,"set":"Lucide","license":"ISC","attribution":"Lucide contributors","version":"1.2.171"})
        }
        "font.search.v1" => {
            let q = a["query"].as_str().unwrap().to_lowercase();
            let matches = [
                "Inter",
                "Lato",
                "Noto Sans",
                "Noto Serif",
                "Open Sans",
                "Roboto",
                "Source Sans 3",
                "Work Sans",
            ]
            .into_iter()
            .filter(|x| x.to_lowercase().contains(&q))
            .collect::<Vec<_>>();
            json!({"kind":op.kind,"matches":matches,"availability":"checkInstalled","source":"Google Fonts"})
        }
        "audio.tone.v1" => {
            let f = a["frequency"].as_f64().unwrap();
            let n = (48000. * a["duration"].as_f64().unwrap()).round() as u32;
            let mut b = b"RIFF".to_vec();
            b.extend((36 + 2 * n).to_le_bytes());
            b.extend(b"WAVEfmt ");
            for v in [16u32, 65537, 48000, 96000, 0x00100002] {
                b.extend(v.to_le_bytes())
            }
            b.extend(b"data");
            b.extend((n * 2).to_le_bytes());
            for i in 0..n {
                let gain = i.min(n - 1 - i).min(240) as f64 / 240.;
                let sample =
                    (gain * 8192. * (std::f64::consts::TAU * f * i as f64 / 48000.).sin()) as i16;
                b.extend(sample.to_le_bytes());
            }
            media = Some(("audio/wav", b));
            json!({"kind":op.kind,"samples":n,"rate":48000,"channels":1,"message":"Mono PCM · 48 kHz"})
        }
        _ => return Err(Error("FEATURE_UNAVAILABLE")),
    };
    Ok(Product { output, media })
}
