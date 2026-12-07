//! Posters of shows from AniList (https://anilist.co), whose ids Jimaku's entries give. Its API
//! needs no key.

use std::io::Read;
use std::time::Duration;

use serde_json::{Value, json};

use crate::{Error, Service};

const API: &str = "https://graphql.anilist.co";
/// The most bytes of a poster: AniList's largest covers are about 200 KB.
const MAX_IMAGE: u64 = 8 << 20;

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(30)))
        .user_agent("matsutake-bundler")
        .build()
        .into()
}

/// The URL of the cover of the show `id`: its largest, else the next.
pub fn cover_url(id: u32) -> Result<String, Error> {
    let query = "query($id:Int){Media(id:$id,type:ANIME){coverImage{extraLarge large}}}";
    let mut res = agent()
        .post(API)
        .header("Accept", "application/json")
        .send_json(json!({"query": query, "variables": {"id": id}}))
        .map_err(|e| Error::Unreachable {
            service: Service::AniList,
            detail: e.to_string(),
        })?;
    let status = res.status().as_u16();
    let body: Value = res
        .body_mut()
        .read_json()
        .map_err(|e| Error::Unreachable {
            service: Service::AniList,
            detail: e.to_string(),
        })?;
    if status != 200 {
        return Err(Error::Refused {
            service: Service::AniList,
            status,
            detail: String::new(),
        });
    }
    cover_of(&body).ok_or(Error::NoCover(id))
}

fn cover_of(body: &Value) -> Option<String> {
    let cover = &body["data"]["Media"]["coverImage"];
    ["extraLarge", "large"]
        .iter()
        .find_map(|size| cover[size].as_str())
        .map(str::to_owned)
}

/// The bytes of the cover of the show `id`.
pub fn cover(id: u32) -> Result<Vec<u8>, Error> {
    let url = cover_url(id)?;
    let mut res = agent()
        .get(&url)
        .call()
        .map_err(|e| Error::Unreachable {
            service: Service::AniList,
            detail: e.to_string(),
        })?;
    let status = res.status().as_u16();
    if status != 200 {
        return Err(Error::Refused {
            service: Service::AniList,
            status,
            detail: String::new(),
        });
    }
    let mut bytes = Vec::new();
    res.body_mut()
        .with_config()
        .limit(MAX_IMAGE)
        .reader()
        .read_to_end(&mut bytes)?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cover_is_the_largest_there_is() {
        let both = json!({"data": {"Media": {"coverImage": {"extraLarge": "xl", "large": "l"}}}});
        assert_eq!(cover_of(&both).as_deref(), Some("xl"));
        let large = json!({"data": {"Media": {"coverImage": {"extraLarge": null, "large": "l"}}}});
        assert_eq!(cover_of(&large).as_deref(), Some("l"));
        let none = json!({"data": {"Media": null}});
        assert_eq!(cover_of(&none), None);
    }
}
