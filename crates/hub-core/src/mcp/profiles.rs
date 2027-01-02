//! Only these reviewed definitions can choose an authentication header or login origin.
//! The UI sends an identifier, never an override for a provider's HTTPS destination.
use super::*;
use serde::Serialize;

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Profile {
    pub id: &'static str,
    pub name: &'static str,
    pub address: &'static str,
    pub modes: &'static [&'static str],
    pub category: &'static str,
    pub guide: &'static str,
    pub keys: Option<&'static str>,
    pub issuer: Option<&'static str>,
    #[serde(skip)]
    pub scope: &'static str,
    #[serde(skip)]
    pub header: Option<(&'static str, &'static str)>,
}

impl Profile {
    pub fn reviewed(id: &str) -> Result<Self> {
        let mut p = Profile {
            id: "",
            name: "",
            address: "",
            modes: &["oauth", "token"],
            category: "",
            guide: "",
            keys: None,
            issuer: None,
            scope: "",
            header: None,
        };
        let mut oauth = |issuer, scope| {
            p.issuer = Some(issuer);
            p.scope = scope;
        };
        let (identity, category, guide) = match id {
            "google.design" => {
                p.address = "https://design.googleapis.com/mcp";
                p.name = "Google Design";
                p.modes = &["none"];
                (
                    "google.design",
                    "Material colors, fonts and symbols",
                    "https://developers.google.com/design-mcp/overview",
                )
            }
            "chroma.fal" => {
                oauth("https://authkit.fal.ai", "openid");
                p.header = Some(("authorization", "Key "));
                (
                    "chroma.fal",
                    "Images, video and audio",
                    "https://fal.ai/docs/documentation/setting-up/mcp",
                )
            }
            "chroma.scenario" => {
                oauth("https://mcp.scenario.com", "");
                // This MCP endpoint uses a key AND a secret with HTTP Basic.
                // The editor's older catalog describes a single bearer token.
                p.modes = &["oauth", "key", "token"];
                p.keys = Some("https://app.scenario.com/team");
                (
                    "chroma.scenario",
                    "Images, game assets and audio",
                    "https://mcp.scenario.com/docs",
                )
            }
            "chroma.magnific" => {
                oauth(
                    "https://auth.magnific.com/realms/mcp",
                    "openid mcp:custom-audience",
                );
                p.header = Some(("x-magnific-api-key", ""));
                (
                    "chroma.magnific",
                    "Upscale and relight images",
                    "https://docs.magnific.com/introduction",
                )
            }
            "chroma.replicate" => {
                oauth("https://mcp.replicate.com", "");
                p.header = Some(("authorization", "Bearer "));
                (
                    "chroma.replicate",
                    "Image, video and audio models",
                    "https://mcp.replicate.com/",
                )
            }
            "chroma.hedra" => {
                oauth("https://auth.hedra.com", "openid");
                p.header = Some(("x-api-key", ""));
                (
                    "chroma.hedra",
                    "Talking characters and video",
                    "https://www.hedra.com/mcp",
                )
            }
            "chroma.higgsfield" => {
                // Higgsfield API keys belong to its separate developer API.
                oauth("https://higgsfield.ai/_clerk", "openid");
                ("chroma.higgsfield","Images, video and camera motion","https://higgsfield.ai/creator-hub/help-center/integrations/what-is-higgsfield-mcp")
            }
            "chroma.huggingface" => {
                oauth("https://huggingface.co", "openid read-mcp");
                p.header = Some(("authorization", "Bearer "));
                (
                    "chroma.huggingface",
                    "Models, datasets and Spaces",
                    "https://huggingface.co/mcp",
                )
            }
            "chroma.bfl" => {
                oauth("https://flux.bfl.ai", "");
                ("chroma.bfl", "FLUX image models", "https://docs.bfl.ai/")
            }
            "chroma.comfyui-local" => {
                p.modes = &["none"];
                (
                    "chroma.comfyui-local",
                    "Local ComfyUI bridge",
                    "https://github.com/comfyanonymous/ComfyUI",
                )
            }
            "dreamina.remote" => {
                p.name = "Dreamina";
                p.address = "https://www.dreamina.com/mcp";
                // Creating a private canvas and rendering require write access.
                // Team access is separate and is never requested.
                oauth(
                    "https://dreamina.capcut.com",
                    "canvas:mcp:read canvas:mcp:write",
                );
                (
                    "dreamina.remote",
                    "AI images and video",
                    "https://dreamina.capcut.com/tools/dreamina-mcp",
                )
            }
            "recraft.remote" => {
                p.name = "Recraft";
                p.address = "https://mcp.recraft.ai/mcp";
                oauth("https://mcp.recraft.ai", "openid");
                (
                    "recraft.remote",
                    "Vector and raster graphics",
                    "https://www.recraft.ai/docs/mcp-reference/remote-server",
                )
            }
            "audio.elevenlabs" => {
                p.name = "ElevenLabs";
                p.address = "https://api.elevenlabs.io/v1/mcp";
                // The directory is visible with user_read alone, but model
                // schemas, one-shot effects and their results use Flows.
                oauth("https://api.us.elevenlabs.io", "flows user_read");
                (
                    "audio.elevenlabs",
                    "Speech, voices and sound effects",
                    "https://elevenlabs.io/docs/eleven-api/resources/mcp-server",
                )
            }
            "audio.suno" => {
                p.name = "Suno";
                p.address = "https://api.suno.com/mcp";
                oauth(
                    "https://studio-api-prod.suno.com/api/v2/external/oauth",
                    "api:v0",
                );
                ("audio.suno", "Music and sound", "https://suno.com/mcp")
            }
            "audio.tts-local" => {
                p.name = "Local speech server";
                p.modes = &["stdio"];
                (
                    "audio.tts-local",
                    "Installed text-to-speech program",
                    "https://github.com/blacktop/mcp-tts",
                )
            }
            "custom.http" => {
                p.name = "Custom URL";
                p.modes = &["oauth", "none", "token"];
                (
                    "custom.http",
                    "Streamable HTTP",
                    "https://modelcontextprotocol.io/",
                )
            }
            "custom.stdio" => {
                p.name = "Local program";
                p.modes = &["stdio"];
                (
                    "custom.stdio",
                    "Installed MCP executable",
                    "https://modelcontextprotocol.io/",
                )
            }
            _ => return Err(Error("INVALID_PARAMS")),
        };
        (p.id, p.category, p.guide) = (identity, category, guide);
        if id.starts_with("chroma.") {
            let r = catalog::legacy()["providers"]
                .as_array()
                .and_then(|rows| rows.iter().find(|r| r["definitionId"] == id))
                .ok_or(Error("CONFIGURATION_ERROR"))?;
            p.name = r["name"].as_str().ok_or(Error("CONFIGURATION_ERROR"))?;
            p.address = r["url"].as_str().ok_or(Error("CONFIGURATION_ERROR"))?;
            if id == "chroma.scenario" && p.address != "https://mcp.scenario.com/mcp" {
                return Err(Error("CONFIGURATION_ERROR"));
            }
            if id == "chroma.bfl" {
                // The legacy /mcp API-key service has closed. Never forward
                // its X-Key credentials to the new OAuth resource.
                p.address = "https://mcp.bfl.ai/";
            }
            if let Some((name, prefix)) = p.header {
                // Fail closed on a catalog/header mismatch.
                if !r["headerKey"]
                    .as_str()
                    .is_some_and(|n| n.eq_ignore_ascii_case(name))
                    || r["headerPrefix"] != prefix
                {
                    return Err(Error("CONFIGURATION_ERROR"));
                }
                p.keys = r["keysUrl"].as_str();
                if p.issuer.is_some() {
                    p.modes = match id {
                        "chroma.huggingface" => &["none", "key", "oauth"],
                        _ if name == "authorization" && prefix == "Bearer " => &["oauth", "key"],
                        _ => &["oauth", "key", "token"],
                    };
                }
            }
        }
        Ok(p)
    }
}

pub fn definitions() -> Result<Value> {
    let mut rows = vec![];
    for card in catalog::cards("manager")
        .into_iter()
        .filter(|c| c["offline"] != true)
    {
        rows.push(Profile::reviewed(field(&card, "id")?)?);
    }
    for id in ["custom.http", "custom.stdio"] {
        rows.push(Profile::reviewed(id)?);
    }
    Ok(json!(rows))
}
