use crate::models::Person;
use crate::timeutil::TICKS_PER_SECOND;
use roxmltree::{Document, Node};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Debug, Clone, Default)]
pub struct NfoMetadata {
    pub title: Option<String>,
    pub original_title: Option<String>,
    pub sort_title: Option<String>,
    pub overview: Option<String>,
    pub year: Option<i64>,
    pub premiere_date: Option<String>,
    pub runtime_minutes: Option<i64>,
    pub community_rating: Option<f64>,
    pub official_rating: Option<String>,
    pub tagline: Option<String>,
    pub genres: Vec<String>,
    pub studios: Vec<String>,
    pub tags: Vec<String>,
    pub people: Vec<Person>,
    pub provider_ids: BTreeMap<String, String>,
    /// Local image files referenced by the NFO, as (image_type, absolute path).
    pub images: Vec<(String, String)>,
    pub track_number: Option<i64>,
    pub disc_number: Option<i64>,
}

impl NfoMetadata {
    pub fn runtime_ticks(&self) -> Option<i64> {
        self.runtime_minutes.map(|m| m * 60 * TICKS_PER_SECOND)
    }
}

fn tag_text(node: Node<'_, '_>, name: &str) -> Option<String> {
    node.children()
        .find(|c| c.is_element() && c.tag_name().name().eq_ignore_ascii_case(name))
        .and_then(|c| c.text())
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
}

fn all_text(node: Node<'_, '_>, name: &str) -> Vec<String> {
    node.children()
        .filter(|c| c.is_element() && c.tag_name().name().eq_ignore_ascii_case(name))
        .filter_map(|c| c.text())
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
        .collect()
}

fn push_unique(target: &mut Vec<String>, value: String) {
    if !value.is_empty() && !target.iter().any(|v| v.eq_ignore_ascii_case(&value)) {
        target.push(value);
    }
}

fn parse_year(value: &str) -> Option<i64> {
    let digits: String = value.chars().skip_while(|c| !c.is_ascii_digit()).take(4).collect();
    digits.parse::<i64>().ok().filter(|y| (1800..=2200).contains(y))
}

fn parse_leading_int(value: &str) -> Option<i64> {
    let digits: String = value.trim().chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}

fn resolve_local_image(base_dir: &Path, value: &str) -> Option<String> {
    let value = value.trim();
    if value.is_empty() || value.starts_with("http://") || value.starts_with("https://") || value.contains("://") {
        return None;
    }
    let p = Path::new(value);
    let candidate = if p.is_absolute() { p.to_path_buf() } else { base_dir.join(p) };
    if candidate.is_file() {
        Some(candidate.to_string_lossy().to_string())
    } else {
        None
    }
}

/// Parses an Emby/Kodi-style NFO document. Unknown roots and malformed XML simply yield None;
/// metadata is strictly best-effort and never prevents direct playback.
pub fn parse_nfo(xml: &str, base_dir: &Path) -> Option<NfoMetadata> {
    let cleaned = xml.trim_start_matches('\u{feff}').trim();
    let doc = Document::parse(cleaned).ok()?;
    let root = doc.root_element();
    let root_name = root.tag_name().name().to_ascii_lowercase();
    if !matches!(root_name.as_str(), "movie" | "episodedetails" | "tvshow" | "album" | "artist" | "musicvideo" | "season") {
        return None;
    }
    let mut m = NfoMetadata::default();
    m.title = tag_text(root, "title").or_else(|| tag_text(root, "name"));
    m.original_title = tag_text(root, "originaltitle");
    m.sort_title = tag_text(root, "sorttitle");
    m.overview = tag_text(root, "plot").or_else(|| tag_text(root, "outline")).or_else(|| tag_text(root, "review")).or_else(|| tag_text(root, "biography"));
    m.premiere_date = tag_text(root, "premiered").or_else(|| tag_text(root, "aired")).or_else(|| tag_text(root, "releasedate"));
    m.year = tag_text(root, "year").and_then(|v| parse_year(&v)).or_else(|| m.premiere_date.as_deref().and_then(parse_year));
    m.runtime_minutes = tag_text(root, "runtime").and_then(|v| parse_leading_int(&v)).filter(|v| *v > 0);
    m.community_rating = tag_text(root, "rating").and_then(|v| v.split_whitespace().next().and_then(|n| n.parse::<f64>().ok())).filter(|v| *v > 0.0);
    m.official_rating = tag_text(root, "mpaa").or_else(|| tag_text(root, "certification"));
    m.tagline = tag_text(root, "tagline");
    m.track_number = tag_text(root, "track").and_then(|v| parse_leading_int(&v));
    m.disc_number = tag_text(root, "disc").and_then(|v| parse_leading_int(&v));

    for genre in all_text(root, "genre") {
        for part in genre.split(['/', ',']) {
            push_unique(&mut m.genres, part.trim().to_string());
        }
    }
    for studio in all_text(root, "studio") {
        push_unique(&mut m.studios, studio);
    }
    for tag in all_text(root, "tag") {
        push_unique(&mut m.tags, tag);
    }
    // Album artist is a useful fallback when <artist> is absent.
    if !all_text(root, "artist").is_empty() && m.studios.is_empty() {
        // Deliberately do not treat artists as studios; artists are handled by the scanner.
    }

    // Unique provider ids: <uniqueid type="imdb">tt...</uniqueid> plus legacy direct tags.
    for node in root.children().filter(|c| c.is_element() && c.tag_name().name().eq_ignore_ascii_case("uniqueid")) {
        if let (Some(kind), Some(value)) = (node.attribute("type"), node.text()) {
            let kind = kind.trim().to_ascii_lowercase();
            let value = value.trim();
            if !kind.is_empty() && !value.is_empty() {
                m.provider_ids.entry(kind).or_insert_with(|| value.to_string());
            }
        }
    }
    for (tag, key) in [("imdbid", "imdb"), ("tmdbid", "tmdb"), ("tvdbid", "tvdb"), ("musicbrainzalbumid", "musicbrainzalbum"), ("musicbrainzartistid", "musicbrainzartist"), ("musicbrainztrackid", "musicbrainztrack")] {
        if let Some(v) = tag_text(root, tag) {
            m.provider_ids.entry(key.to_string()).or_insert(v);
        }
    }
    if let Some(id) = tag_text(root, "id") {
        if root_name == "movie" && m.provider_ids.is_empty() && id.starts_with("tt") {
            m.provider_ids.insert("imdb".to_string(), id);
        }
    }

    // People: directors, writers/credits and actors.
    for (i, name) in all_text(root, "director").into_iter().enumerate() {
        m.people.push(Person::new(&name, None, "Director", Some(i as i64)));
    }
    for (i, name) in all_text(root, "credits").into_iter().enumerate() {
        for part in name.split(',') {
            let part = part.trim();
            if !part.is_empty() {
                m.people.push(Person::new(part, None, "Writer", Some(i as i64)));
            }
        }
    }
    for actor in root.children().filter(|c| c.is_element() && c.tag_name().name().eq_ignore_ascii_case("actor")) {
        if let Some(name) = tag_text(actor, "name") {
            let role = tag_text(actor, "role");
            let order = tag_text(actor, "order").and_then(|v| parse_leading_int(&v));
            m.people.push(Person::new(&name, role.as_deref(), "Actor", order));
        }
    }
    // Music artists are not "people"; expose them in a synthetic key for the scanner.
    if matches!(root_name.as_str(), "album" | "artist") {
        if let Some(artist) = tag_text(root, "albumartist").or_else(|| tag_text(root, "artist")).or_else(|| if root_name == "artist" { tag_text(root, "name") } else { None }) {
            m.provider_ids.entry("_artist".to_string()).or_insert(artist);
        }
        if let Some(album) = tag_text(root, "album") {
            m.provider_ids.entry("_album".to_string()).or_insert(album);
        }
    }

    // Local artwork references.
    for thumb in root.children().filter(|c| c.is_element() && c.tag_name().name().eq_ignore_ascii_case("thumb")) {
        let aspect = thumb.attribute("aspect").unwrap_or("").to_ascii_lowercase();
        let kind = match aspect.as_str() {
            "poster" | "cover" => "Primary",
            "fanart" | "backdrop" | "background" => "Backdrop",
            "banner" => "Banner",
            "logo" | "clearlogo" => "Logo",
            "thumb" => "Thumb",
            _ => "Primary",
        };
        if let Some(path) = thumb.text().and_then(|v| resolve_local_image(base_dir, v)) {
            m.images.push((kind.to_string(), path));
        }
    }
    for fanart in root.children().filter(|c| c.is_element() && c.tag_name().name().eq_ignore_ascii_case("fanart")) {
        for thumb in fanart.children().filter(|c| c.is_element() && c.tag_name().name().eq_ignore_ascii_case("thumb")) {
            if let Some(path) = thumb.text().and_then(|v| resolve_local_image(base_dir, v)) {
                m.images.push(("Backdrop".to_string(), path));
            }
        }
    }
    Some(m)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_movie_nfo() {
        let xml = r#"<?xml version="1.0" encoding="utf-8"?>
<movie>
  <title>The Example Film</title><originaltitle>Original</originaltitle><sorttitle>example</sorttitle>
  <plot>An example plot.</plot><year>2020</year><premiered>2020-05-01</premiered><runtime>121</runtime>
  <rating>7.8</rating><mpaa>PG-13</mpaa><tagline>Something happens</tagline>
  <genre>Drama</genre><genre>Science Fiction</genre><studio>Example Studios</studio><tag>space</tag>
  <director>Jane Director</director><credits>Alice Writer, Bob Writer</credits>
  <actor><name>Tom Actor</name><role>Hero</role><order>0</order></actor>
  <uniqueid type="tmdb">12345</uniqueid><imdbid>tt0000001</imdbid>
</movie>"#;
        let m = parse_nfo(xml, Path::new(".")).unwrap();
        assert_eq!(m.title.as_deref(), Some("The Example Film"));
        assert_eq!(m.year, Some(2020));
        assert_eq!(m.runtime_ticks(), Some(121 * 60 * TICKS_PER_SECOND));
        assert_eq!(m.community_rating, Some(7.8));
        assert_eq!(m.genres, vec!["Drama", "Science Fiction"]);
        assert_eq!(m.studios, vec!["Example Studios"]);
        assert_eq!(m.provider_ids.get("tmdb").map(String::as_str), Some("12345"));
        assert_eq!(m.provider_ids.get("imdb").map(String::as_str), Some("tt0000001"));
        assert!(m.people.iter().any(|p| p.name == "Jane Director" && p.person_type == "Director"));
        assert!(m.people.iter().any(|p| p.name == "Bob Writer" && p.person_type == "Writer"));
        assert!(m.people.iter().any(|p| p.name == "Tom Actor" && p.role.as_deref() == Some("Hero")));
    }

    #[test]
    fn parses_episode_and_rejects_garbage() {
        let xml = "<episodedetails><title>Pilot</title><season>1</season><episode>2</episode><aired>2021-03-04</aired><plot>Start.</plot><director>D</director></episodedetails>";
        let m = parse_nfo(xml, Path::new(".")).unwrap();
        assert_eq!(m.title.as_deref(), Some("Pilot"));
        assert_eq!(m.year, Some(2021));
        assert_eq!(m.premiere_date.as_deref(), Some("2021-03-04"));
        assert!(parse_nfo("not xml at all", Path::new(".")).is_none());
        assert!(parse_nfo("<html><title>x</title></html>", Path::new(".")).is_none());
    }
}
