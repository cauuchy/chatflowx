use std::collections::HashSet;
use std::path::Path;

use base64::Engine;
use reqwest::StatusCode;
use serde::Deserialize;

use crate::chat_log::{ChatRoot, Comment, EmbeddedData, Fragment};
use crate::emote::registry::EmoteRegistry;
use crate::error::{Error, Result};

const TWITCH_EMOTE_URL: &str =
    "https://static-cdn.jtvnw.net/emoticons/v2/{id}/default/dark/2.0";

pub async fn load_emote_registry(
    client: &reqwest::Client,
    root: &ChatRoot,
    cache_dir: impl AsRef<Path>,
) -> Result<EmoteRegistry> {
    let cache_dir = cache_dir.as_ref();
    std::fs::create_dir_all(cache_dir)?;

    let mut registry = EmoteRegistry::empty();
    load_embedded_emotes(root.embedded_data.as_ref(), &mut registry)?;

    let twitch_ids = collect_twitch_emote_ids(&root.comments);
    fetch_twitch_emotes(client, &twitch_ids, cache_dir, &mut registry).await?;

    if let Some(streamer_id) = root.streamer.as_ref().and_then(|s| s.id) {
        fetch_third_party_emotes(client, &root.comments, streamer_id, cache_dir, &mut registry)
            .await?;
    }

    Ok(registry)
}

fn load_embedded_emotes(
    embedded: Option<&EmbeddedData>,
    registry: &mut EmoteRegistry,
) -> Result<()> {
    let Some(embedded) = embedded else {
        return Ok(());
    };

    for value in &embedded.first_party {
        if let Some(emote) = parse_embed_emote(value) {
            let _ = registry.insert_twitch(emote.id, &emote.bytes);
        }
    }

    for value in &embedded.third_party {
        if let Some(emote) = parse_embed_emote(value) {
            let _ = registry.insert_named(emote.name, &emote.bytes);
        }
    }

    Ok(())
}

struct ParsedEmbedEmote {
    id: String,
    name: String,
    bytes: Vec<u8>,
}

fn parse_embed_emote(value: &serde_json::Value) -> Option<ParsedEmbedEmote> {
    let id = value.get("id")?.as_str()?.to_string();
    let name = value
        .get("name")
        .and_then(|n| n.as_str())
        .unwrap_or(&id)
        .to_string();
    let data_b64 = value.get("data")?.as_str()?;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data_b64)
        .ok()?;
    Some(ParsedEmbedEmote { id, name, bytes })
}

fn collect_twitch_emote_ids(comments: &[Comment]) -> HashSet<String> {
    let mut ids = HashSet::new();
    for comment in comments {
        let Some(message) = comment.message.as_ref() else {
            continue;
        };
        for fragment in &message.fragments {
            if let Some(id) = fragment_emoticon_id(fragment) {
                ids.insert(id);
            }
        }
    }
    ids
}

fn fragment_emoticon_id(fragment: &Fragment) -> Option<String> {
    fragment.emoticon.as_ref().and_then(|value| {
        value
            .get("emoticon_id")
            .or_else(|| value.get("emoticonID"))
            .and_then(|id| id.as_str())
            .map(str::to_string)
    })
}

async fn fetch_twitch_emotes(
    client: &reqwest::Client,
    ids: &HashSet<String>,
    cache_dir: &Path,
    registry: &mut EmoteRegistry,
) -> Result<()> {
    for id in ids {
        if registry.get_twitch(id).is_some() {
            continue;
        }

        let cache_path = cache_dir.join(format!("{id}.png"));
        let bytes = if cache_path.exists() {
            std::fs::read(&cache_path)?
        } else {
            let url = TWITCH_EMOTE_URL.replace("{id}", id);
            let response = client.get(&url).send().await?;
            if response.status() == StatusCode::NOT_FOUND {
                continue;
            }
            if !response.status().is_success() {
                return Err(Error::Other(format!(
                    "failed to fetch twitch emote {id}: {}",
                    response.status()
                )));
            }
            let bytes = response.bytes().await?.to_vec();
            std::fs::write(&cache_path, &bytes)?;
            bytes
        };

        let _ = registry.insert_twitch(id.clone(), &bytes);
    }
    Ok(())
}

async fn fetch_third_party_emotes(
    client: &reqwest::Client,
    comments: &[Comment],
    streamer_id: u64,
    cache_dir: &Path,
    registry: &mut EmoteRegistry,
) -> Result<()> {
    let metadata = fetch_third_party_metadata(client, streamer_id).await;
    let used_codes = collect_third_party_codes(comments);

    for item in metadata {
        if !used_codes.contains(&item.code) || registry.get_named(&item.code).is_some() {
            continue;
        }

        let url = item.image_url.replace("[scale]", "2");
        let cache_path = cache_dir
            .join(item.provider.as_str())
            .join(format!("{}.{}", item.id, item.image_type));
        let Ok(bytes) = read_or_fetch_image(client, &url, &cache_path).await else {
            continue;
        };
        let _ = registry.insert_named(item.code, &bytes);
    }

    Ok(())
}

fn collect_third_party_codes(comments: &[Comment]) -> HashSet<String> {
    let mut codes = HashSet::new();
    for comment in comments {
        let Some(body) = comment.message.as_ref().and_then(|m| m.body.as_ref()) else {
            continue;
        };
        for word in body.split(' ').filter(|w| !w.is_empty()) {
            codes.insert(word.to_string());
        }
    }
    codes
}

async fn read_or_fetch_image(
    client: &reqwest::Client,
    url: &str,
    cache_path: &Path,
) -> Result<Vec<u8>> {
    if cache_path.exists() {
        return Ok(std::fs::read(cache_path)?);
    }
    if let Some(parent) = cache_path.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let response = client.get(url).send().await?;
    if response.status() == StatusCode::NOT_FOUND {
        return Err(Error::Other(format!("emote not found: {url}")));
    }
    if !response.status().is_success() {
        return Err(Error::Other(format!(
            "failed to fetch emote {url}: {}",
            response.status()
        )));
    }
    let bytes = response.bytes().await?.to_vec();
    std::fs::write(cache_path, &bytes)?;
    Ok(bytes)
}

#[derive(Debug, Clone)]
struct ThirdPartyEmoteMeta {
    provider: ThirdPartyProvider,
    id: String,
    code: String,
    image_type: String,
    image_url: String,
}

#[derive(Debug, Clone, Copy)]
enum ThirdPartyProvider {
    Bttv,
    Ffz,
    Stv,
}

impl ThirdPartyProvider {
    fn as_str(self) -> &'static str {
        match self {
            Self::Bttv => "bttv",
            Self::Ffz => "ffz",
            Self::Stv => "stv",
        }
    }
}

async fn fetch_third_party_metadata(
    client: &reqwest::Client,
    streamer_id: u64,
) -> Vec<ThirdPartyEmoteMeta> {
    let mut all = Vec::new();
    if let Ok(items) = fetch_bttv_metadata(client, streamer_id).await {
        all.extend(items);
    }
    if let Ok(items) = fetch_ffz_metadata(client, streamer_id).await {
        all.extend(items);
    }
    if let Ok(items) = fetch_stv_metadata(client, streamer_id).await {
        all.extend(items);
    }
    all
}

#[derive(Debug, Deserialize)]
struct BttvEmote {
    id: String,
    code: String,
    #[serde(rename = "imageType")]
    image_type: String,
}

#[derive(Debug, Deserialize)]
struct BttvChannelResponse {
    #[serde(rename = "channelEmotes", default)]
    channel_emotes: Vec<BttvEmote>,
    #[serde(rename = "sharedEmotes", default)]
    shared_emotes: Vec<BttvEmote>,
}

async fn fetch_bttv_metadata(
    client: &reqwest::Client,
    streamer_id: u64,
) -> Result<Vec<ThirdPartyEmoteMeta>> {
    let mut emotes = fetch_bttv_list(
        client,
        "https://api.betterttv.net/3/cached/emotes/global",
    )
    .await?;

    if let Ok(channel) = fetch_bttv_channel(client, streamer_id).await {
        emotes.extend(channel.channel_emotes);
        emotes.extend(channel.shared_emotes);
    }

    Ok(emotes
        .into_iter()
        .map(|emote| ThirdPartyEmoteMeta {
            provider: ThirdPartyProvider::Bttv,
            id: emote.id.clone(),
            code: emote.code,
            image_type: emote.image_type,
            image_url: format!("https://cdn.betterttv.net/emote/{}/[scale]x", emote.id),
        })
        .collect())
}

async fn fetch_bttv_list(client: &reqwest::Client, url: &str) -> Result<Vec<BttvEmote>> {
    let response = client.get(url).send().await?;
    if !response.status().is_success() {
        return Ok(Vec::new());
    }
    Ok(response.json().await.unwrap_or_default())
}

async fn fetch_bttv_channel(
    client: &reqwest::Client,
    streamer_id: u64,
) -> Result<BttvChannelResponse> {
    let url = format!("https://api.betterttv.net/3/cached/users/twitch/{streamer_id}");
    let response = client.get(url).send().await?;
    if response.status() == StatusCode::NOT_FOUND {
        return Err(Error::Other("bttv channel not found".into()));
    }
    Ok(response.json().await?)
}

#[derive(Debug, Deserialize)]
struct FfzEmote {
    id: u64,
    code: String,
    #[serde(rename = "imageType", default = "default_image_type")]
    image_type: String,
    #[serde(default)]
    animated: Option<serde_json::Value>,
}

fn default_image_type() -> String {
    "png".into()
}

async fn fetch_ffz_metadata(
    client: &reqwest::Client,
    streamer_id: u64,
) -> Result<Vec<ThirdPartyEmoteMeta>> {
    let mut emotes = fetch_ffz_list(
        client,
        "https://api.betterttv.net/3/cached/frankerfacez/emotes/global",
    )
    .await?;

    if let Ok(channel) = fetch_ffz_channel(client, streamer_id).await {
        emotes.extend(channel);
    }

    Ok(emotes
        .into_iter()
        .map(|emote| {
            let id = emote.id.to_string();
            let image_url = if emote.animated.is_some() {
                format!("https://cdn.betterttv.net/frankerfacez_emote/{id}/animated/[scale]")
            } else {
                format!("https://cdn.betterttv.net/frankerfacez_emote/{id}/[scale]")
            };
            ThirdPartyEmoteMeta {
                provider: ThirdPartyProvider::Ffz,
                id,
                code: emote.code,
                image_type: emote.image_type,
                image_url,
            }
        })
        .collect())
}

async fn fetch_ffz_list(client: &reqwest::Client, url: &str) -> Result<Vec<FfzEmote>> {
    let response = client.get(url).send().await?;
    if !response.status().is_success() {
        return Ok(Vec::new());
    }
    Ok(response.json().await.unwrap_or_default())
}

async fn fetch_ffz_channel(client: &reqwest::Client, streamer_id: u64) -> Result<Vec<FfzEmote>> {
    let url = format!("https://api.betterttv.net/3/cached/frankerfacez/users/twitch/{streamer_id}");
    let response = client.get(url).send().await?;
    if response.status() == StatusCode::NOT_FOUND {
        return Err(Error::Other("ffz channel not found".into()));
    }
    Ok(response.json().await?)
}

#[derive(Debug, Deserialize)]
struct StvGlobalResponse {
    emotes: Vec<StvEmote>,
}

#[derive(Debug, Deserialize)]
struct StvUserResponse {
    emote_set: Option<StvEmoteSet>,
}

#[derive(Debug, Deserialize)]
struct StvEmoteSet {
    emotes: Vec<StvEmote>,
}

#[derive(Debug, Deserialize)]
struct StvEmote {
    name: String,
    data: StvEmoteData,
}

#[derive(Debug, Deserialize)]
struct StvEmoteData {
    id: String,
    flags: Option<u64>,
    host: StvHost,
}

#[derive(Debug, Deserialize)]
struct StvHost {
    url: String,
    files: Vec<StvFile>,
}

#[derive(Debug, Deserialize)]
struct StvFile {
    name: String,
    format: String,
}

async fn fetch_stv_metadata(
    client: &reqwest::Client,
    streamer_id: u64,
) -> Result<Vec<ThirdPartyEmoteMeta>> {
    let mut emotes = fetch_stv_global(client).await?;
    if let Ok(channel) = fetch_stv_channel(client, streamer_id).await {
        emotes.extend(channel);
    }

    let mut out = Vec::new();
    for emote in emotes {
        if !stv_emote_allowed(&emote) {
            continue;
        }
        let webp = emote
            .data
            .host
            .files
            .iter()
            .find(|file| file.format.eq_ignore_ascii_case("webp"));
        let Some(webp) = webp else {
            continue;
        };
        let image_url = format!(
            "https:{}/[scale]/{}.{}",
            emote.data.host.url, webp.name, webp.format
        );
        out.push(ThirdPartyEmoteMeta {
            provider: ThirdPartyProvider::Stv,
            id: emote.data.id,
            code: emote.name,
            image_type: webp.format.clone(),
            image_url,
        });
    }
    Ok(out)
}

fn stv_emote_allowed(emote: &StvEmote) -> bool {
    let flags = emote.data.flags.unwrap_or(0);
    const CONTENT_TWITCH_DISALLOWED: u64 = 1 << 25;
    const PRIVATE: u64 = 1 << 10;
    flags & CONTENT_TWITCH_DISALLOWED == 0 && flags & PRIVATE == 0
}

async fn fetch_stv_global(client: &reqwest::Client) -> Result<Vec<StvEmote>> {
    let response = client
        .get("https://7tv.io/v3/emote-sets/global")
        .send()
        .await?;
    if !response.status().is_success() {
        return Ok(Vec::new());
    }
    let body: StvGlobalResponse = response.json().await?;
    Ok(body.emotes)
}

async fn fetch_stv_channel(client: &reqwest::Client, streamer_id: u64) -> Result<Vec<StvEmote>> {
    let url = format!("https://7tv.io/v3/users/twitch/{streamer_id}");
    let response = client.get(url).send().await?;
    if response.status() == StatusCode::NOT_FOUND {
        return Err(Error::Other("7tv user not found".into()));
    }
    let body: StvUserResponse = response.json().await?;
    Ok(body
        .emote_set
        .map(|set| set.emotes)
        .unwrap_or_default())
}
