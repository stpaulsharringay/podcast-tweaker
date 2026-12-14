use rss::extension::itunes::ITunesItemExtension;
use rss::Channel;
use std::str::FromStr;

const FEED_URL: &str = "https://stpaulsharringay.com/wp-content/uploads/podcast.xml";

pub async fn get_updated_feed() -> Result<Channel, Box<dyn std::error::Error>> {
    let feed = get_feed(FEED_URL).await?;
    transform_feed(&feed)
}

/// Transforms the WordPress feed:
/// 1. The episode title becomes "{title} ({passage})", where the passage is the
///    first line of the upstream description. No passage means no suffix.
/// 2. The speaker (upstream itunes:author, trimmed) becomes the description,
///    itunes:summary and itunes:subtitle. itunes:author is left alone. With no
///    author, those fields stay as they are upstream.
pub(crate) fn transform_feed(xml: &str) -> Result<Channel, Box<dyn std::error::Error>> {
    let mut channel = Channel::from_str(xml)?;
    for item in channel.items_mut() {
        let passage = item
            .description
            .as_deref()
            .map(passage_from_description)
            .unwrap_or_default();

        item.title = match (item.title.take(), passage.is_empty()) {
            (Some(title), false) => Some(format!("{title} ({passage})")),
            (Some(title), true) => Some(title),
            (None, false) => Some(passage),
            (None, true) => None,
        };

        let speaker = item
            .itunes_ext
            .as_ref()
            .and_then(|e| e.author.as_deref())
            .map(|a| a.trim().to_owned())
            .filter(|a| !a.is_empty());

        if let Some(speaker) = speaker {
            item.description = Some(speaker.clone());
            let ext = item
                .itunes_ext
                .get_or_insert_with(ITunesItemExtension::default);
            ext.summary = Some(speaker.clone());
            ext.subtitle = Some(speaker);
        }
    }

    Ok(channel)
}

/// Passage reference from an upstream description.
///
/// The first line of the description, or empty when that line is itself the
/// "Watch online…" line (episodes that have no passage).
fn passage_from_description(description: &str) -> String {
    let line = first_line_text(description);
    if line.to_ascii_lowercase().starts_with("watch online") {
        String::new()
    } else {
        line
    }
}

/// The first line of a (possibly HTML) description as plain text: the text
/// before the first `<br>` or line break, with tags removed and entities decoded.
///
/// WordPress has at times emitted the markup escaped (`&lt;p&gt;...`), so decode
/// once, and a second time if it is still escaped afterwards.
fn first_line_text(description: &str) -> String {
    let mut text = decode_entities(description);
    if text.contains("&lt;") {
        text = decode_entities(&text);
    }
    let lower = text.to_ascii_lowercase();
    let mut end = text.len();
    if let Some(i) = lower.find("<br") {
        end = end.min(i);
    }
    if let Some(i) = text.find(|c| c == '\n' || c == '\r') {
        end = end.min(i);
    }
    // Strip tags from what is left (the leading <p>, for example).
    let mut out = String::new();
    let mut in_tag = false;
    for c in text[..end].chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out.trim().to_owned()
}

/// Decodes the five XML entities, numeric character references and `&nbsp;`.
fn decode_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        rest = &rest[amp..];
        let decoded = rest.find(';').filter(|&semi| semi <= 10).and_then(|semi| {
            let name = &rest[1..semi];
            let ch = match name {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                "nbsp" => Some(' '),
                _ => name.strip_prefix('#').and_then(|n| {
                    match n.strip_prefix(['x', 'X']) {
                        Some(hex) => u32::from_str_radix(hex, 16).ok(),
                        None => n.parse().ok(),
                    }
                    .and_then(char::from_u32)
                }),
            };
            ch.map(|c| (c, semi))
        });
        match decoded {
            Some((c, semi)) => {
                out.push(c);
                rest = &rest[semi + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

async fn get_feed(url: &str) -> Result<String, Box<dyn std::error::Error>> {
    let bytes = reqwest::get(url).await?.bytes().await?;
    let content = std::str::from_utf8(&bytes)?;
    Ok(replace_html_entities(content))
}

/// XML only supports 5 named entities. WordPress sometimes outputs HTML named
/// entities (e.g. &Icirc;) which are not valid XML. This converts known HTML
/// named entities to their Unicode equivalents so the XML parser can handle them.
pub(crate) fn replace_html_entities(xml: &str) -> String {
    const XML_ENTITIES: &[&str] = &["amp", "lt", "gt", "apos", "quot"];

    let mut result = String::with_capacity(xml.len());
    let mut rest = xml;

    while let Some(amp_pos) = rest.find('&') {
        result.push_str(&rest[..amp_pos]);
        rest = &rest[amp_pos + 1..];

        if let Some(semi_pos) = rest.find(';') {
            let name = &rest[..semi_pos];
            if XML_ENTITIES.contains(&name) || name.starts_with('#') {
                // Valid XML entity or numeric entity — leave alone
                result.push('&');
                result.push_str(name);
                result.push(';');
            } else if let Some(ch) = html_named_entity(name) {
                result.push(ch);
            } else {
                // Unknown entity — leave alone
                result.push('&');
                result.push_str(name);
                result.push(';');
            }
            rest = &rest[semi_pos + 1..];
        } else {
            // No closing semicolon — not an entity
            result.push('&');
        }
    }
    result.push_str(rest);
    result
}

pub(crate) fn html_named_entity(name: &str) -> Option<char> {
    match name {
        "Agrave" => Some('À'), "Aacute" => Some('Á'), "Acirc"  => Some('Â'),
        "Atilde" => Some('Ã'), "Auml"   => Some('Ä'), "Aring"  => Some('Å'),
        "AElig"  => Some('Æ'), "Ccedil" => Some('Ç'), "Egrave" => Some('È'),
        "Eacute" => Some('É'), "Ecirc"  => Some('Ê'), "Euml"   => Some('Ë'),
        "Igrave" => Some('Ì'), "Iacute" => Some('Í'), "Icirc"  => Some('Î'),
        "Iuml"   => Some('Ï'), "ETH"    => Some('Ð'), "Ntilde" => Some('Ñ'),
        "Ograve" => Some('Ò'), "Oacute" => Some('Ó'), "Ocirc"  => Some('Ô'),
        "Otilde" => Some('Õ'), "Ouml"   => Some('Ö'), "Oslash" => Some('Ø'),
        "Ugrave" => Some('Ù'), "Uacute" => Some('Ú'), "Ucirc"  => Some('Û'),
        "Uuml"   => Some('Ü'), "Yacute" => Some('Ý'), "THORN"  => Some('Þ'),
        "szlig"  => Some('ß'), "agrave" => Some('à'), "aacute" => Some('á'),
        "acirc"  => Some('â'), "atilde" => Some('ã'), "auml"   => Some('ä'),
        "aring"  => Some('å'), "aelig"  => Some('æ'), "ccedil" => Some('ç'),
        "egrave" => Some('è'), "eacute" => Some('é'), "ecirc"  => Some('ê'),
        "euml"   => Some('ë'), "igrave" => Some('ì'), "iacute" => Some('í'),
        "icirc"  => Some('î'), "iuml"   => Some('ï'), "eth"    => Some('ð'),
        "ntilde" => Some('ñ'), "ograve" => Some('ò'), "oacute" => Some('ó'),
        "ocirc"  => Some('ô'), "otilde" => Some('õ'), "ouml"   => Some('ö'),
        "oslash" => Some('ø'), "ugrave" => Some('ù'), "uacute" => Some('ú'),
        "ucirc"  => Some('û'), "uuml"   => Some('ü'), "yacute" => Some('ý'),
        "thorn"  => Some('þ'), "yuml"   => Some('ÿ'), "nbsp"   => Some('\u{00A0}'),
        "iexcl"  => Some('¡'), "cent"   => Some('¢'), "pound"  => Some('£'),
        "curren" => Some('¤'), "yen"    => Some('¥'), "brvbar" => Some('¦'),
        "sect"   => Some('§'), "uml"    => Some('¨'), "copy"   => Some('©'),
        "ordf"   => Some('ª'), "laquo"  => Some('«'), "not"    => Some('¬'),
        "reg"    => Some('®'), "macr"   => Some('¯'), "deg"    => Some('°'),
        "plusmn" => Some('±'), "sup2"   => Some('²'), "sup3"   => Some('³'),
        "acute"  => Some('´'), "micro"  => Some('µ'), "para"   => Some('¶'),
        "middot" => Some('·'), "cedil"  => Some('¸'), "sup1"   => Some('¹'),
        "ordm"   => Some('º'), "raquo"  => Some('»'), "frac14" => Some('¼'),
        "frac12" => Some('½'), "frac34" => Some('¾'), "iquest" => Some('¿'),
        "times"  => Some('×'), "divide" => Some('÷'),
        "ndash"  => Some('–'), "mdash"  => Some('—'), "lsquo"  => Some('\u{2018}'),
        "rsquo"  => Some('\u{2019}'), "ldquo" => Some('\u{201C}'),
        "rdquo"  => Some('\u{201D}'), "hellip" => Some('…'),
        "euro"   => Some('€'),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rss::Channel;
    use std::str::FromStr;

    // Regression test: WordPress encoded "Îbrâhîm" using HTML named entities
    // (e.g. &Icirc;) which are not valid XML, causing the RSS parser to 500.
    #[test]
    fn test_replace_html_entities_decodes_icirc() {
        let input = "Jeremy &Icirc;br&acirc;h&icirc;m Fowler";
        assert_eq!(replace_html_entities(input), "Jeremy Îbrâhîm Fowler");
    }

    #[test]
    fn test_replace_html_entities_preserves_xml_entities() {
        let input = "&amp; &lt; &gt; &apos; &quot;";
        assert_eq!(replace_html_entities(input), "&amp; &lt; &gt; &apos; &quot;");
    }

    #[test]
    fn test_replace_html_entities_preserves_numeric_entities() {
        let input = "&#206; &#xCE;";
        assert_eq!(replace_html_entities(input), "&#206; &#xCE;");
    }

    #[test]
    fn test_feed_with_html_entity_parses_successfully() {
        // Minimal RSS feed replicating the WordPress bug: &Icirc; in itunes:author
        let feed = r#"<?xml version="1.0" encoding="utf-8"?>
<rss version="2.0" xmlns:itunes="http://www.itunes.com/dtds/podcast-1.0.dtd">
  <channel>
    <title>Test Podcast</title>
    <link>https://example.com</link>
    <description>Test</description>
    <item>
      <title>Test Sermon</title>
      <description>Acts 2:1-11</description>
      <itunes:author>Jeremy &Icirc;br&acirc;h&icirc;m Fowler</itunes:author>
    </item>
  </channel>
</rss>"#;

        // Without preprocessing this would fail with an XML escape error
        let preprocessed = replace_html_entities(feed);
        let channel = Channel::from_str(&preprocessed).expect("should parse after entity replacement");
        let author = channel.items()[0]
            .itunes_ext()
            .and_then(|e| e.author())
            .unwrap();
        assert_eq!(author, "Jeremy Îbrâhîm Fowler");
    }

    fn feed(items: &str) -> String {
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<rss xmlns:itunes="http://www.itunes.com/dtds/podcast-1.0.dtd" version="2.0">
<channel><title>T</title><link>https://example.com</link><description>D</description>
{items}
</channel></rss>"#
        )
    }

    fn transformed(item: &str) -> rss::Channel {
        transform_feed(&replace_html_entities(&feed(item))).unwrap()
    }

    fn one(item: &str) -> rss::Item {
        transformed(item).items()[0].clone()
    }

    fn assert_speaker(item: &rss::Item, speaker: &str) {
        let ext = item.itunes_ext().unwrap();
        assert_eq!(item.description(), Some(speaker));
        assert_eq!(ext.summary(), Some(speaker));
        assert_eq!(ext.subtitle(), Some(speaker));
        assert_eq!(ext.author(), Some(speaker));
    }

    // Shape of post 2528 (Candlelit Carols) in the upstream feed.
    #[test]
    fn test_2528_shape() {
        let channel = transformed(
            r#"<item><title>Candlelit Carols</title>
<description><![CDATA[<p>Matthew 2:1-12<br />
Watch online: https://www.youtube.com/watch?v=v0ei-XtGpzg</p>
]]></description>
<itunes:author>Pete Snow</itunes:author>
<itunes:summary><![CDATA[<p>Matthew 2:1-12<br />
Watch online: https://www.youtube.com/watch?v=v0ei-XtGpzg</p>
]]></itunes:summary></item>"#,
        );
        let item = &channel.items()[0];
        assert_eq!(item.title(), Some("Candlelit Carols (Matthew 2:1-12)"));
        assert_speaker(item, "Pete Snow");

        let xml = channel.to_string();
        assert!(xml.contains("<title>Candlelit Carols (Matthew 2:1-12)</title>"));
        // The rss crate writes <description> as CDATA and the iTunes fields as text.
        assert!(xml.contains("<description><![CDATA[Pete Snow]]></description>"));
        assert!(xml.contains("<itunes:summary>Pete Snow</itunes:summary>"));
        assert!(xml.contains("<itunes:subtitle>Pete Snow</itunes:subtitle>"));
        assert!(xml.contains("<itunes:author>Pete Snow</itunes:author>"));
    }

    // Shape of post 2522, whose author has no surrounding whitespace.
    #[test]
    fn test_2522_shape() {
        let item = one(
            r#"<item><title>A People Prepared for the Lord</title>
<description><![CDATA[<p>Luke 1:15-25<br />
Watch online: https://www.youtube.com/watch?v=OwECzqGbOYg</p>
]]></description>
<itunes:author>Pastor Michael Walker</itunes:author></item>"#,
        );
        assert_eq!(
            item.title(),
            Some("A People Prepared for the Lord (Luke 1:15-25)")
        );
        assert_speaker(&item, "Pastor Michael Walker");
    }

    // Older episodes had the markup escaped inside the CDATA, and a trailing
    // space on the author.
    #[test]
    fn test_legacy_escaped_shape() {
        let item = one(
            r#"<item><title>God Cares For Us</title>
<description><![CDATA[&lt;p&gt;Matthew 2:13-23&lt;br /&gt; Watch online: https://www.youtube.com/live/nLqkooZWE0U&lt;/p&gt;
]]></description>
<itunes:author>Pastor Tino Kapofu </itunes:author></item>"#,
        );
        assert_eq!(item.title(), Some("God Cares For Us (Matthew 2:13-23)"));
        // The source author has a trailing space. The RSS parser trims extension
        // text, and we trim again, so every speaker field is the trimmed name.
        assert_speaker(&item, "Pastor Tino Kapofu");
    }

    // Escaped twice, e.g. "&amp;lt;p&amp;gt;" in the XML source.
    #[test]
    fn test_double_escaped_shape() {
        let item = one(
            r#"<item><title>Psalm</title>
<description>&amp;lt;p&amp;gt;Psalm 80&amp;lt;br /&amp;gt; Watch online: https://x.test&amp;lt;/p&amp;gt;</description>
<itunes:author>Jordan Thomas</itunes:author></item>"#,
        );
        assert_eq!(item.title(), Some("Psalm (Psalm 80)"));
        assert_speaker(&item, "Jordan Thomas");
    }

    #[test]
    fn test_empty_description_leaves_title_alone() {
        let item = one(
            r#"<item><title>Tea &amp; Toys</title>
<description><![CDATA[]]></description>
<itunes:author>Courtney Robinson and Sara Snow</itunes:author></item>"#,
        );
        assert_eq!(item.title(), Some("Tea & Toys"));
        assert_speaker(&item, "Courtney Robinson and Sara Snow");
    }

    #[test]
    fn test_missing_description_leaves_title_alone() {
        let item = one(r#"<item><title>Plain</title><itunes:author>A B</itunes:author></item>"#);
        assert_eq!(item.title(), Some("Plain"));
        assert_speaker(&item, "A B");
    }

    // No <br> or line break: the whole text is the passage.
    #[test]
    fn test_description_without_br() {
        let item = one(
            r#"<item><title>One Mind</title>
<description>Romans 15:1-7</description>
<itunes:author>Pete Snow</itunes:author></item>"#,
        );
        assert_eq!(item.title(), Some("One Mind (Romans 15:1-7)"));
        assert_speaker(&item, "Pete Snow");
    }

    // The real no-<br> sermon: a single paragraph, markup escaped in CDATA.
    #[test]
    fn test_description_without_br_escaped_paragraph() {
        let item = one(
            r#"<item><title>Maundy Thursday: The Passover-Covenant Meal</title>
<description><![CDATA[&lt;p&gt;Luke 22:1-38&lt;/p&gt;
]]></description>
<itunes:author>Pete Snow</itunes:author></item>"#,
        );
        assert_eq!(
            item.title(),
            Some("Maundy Thursday: The Passover-Covenant Meal (Luke 22:1-38)")
        );
        assert_speaker(&item, "Pete Snow");
    }

    // Nothing before the <br>: no passage, so the title is unchanged.
    #[test]
    fn test_description_is_only_a_link_line_after_br() {
        let item = one(
            r#"<item><title>Odd</title>
<description><![CDATA[<br />Watch online: https://x.test]]></description>
<itunes:author>Pete Snow</itunes:author></item>"#,
        );
        assert_eq!(item.title(), Some("Odd"));
        assert_speaker(&item, "Pete Snow");
    }

    // About 15 episodes have no passage: the description is only "Watch online…".
    #[test]
    fn test_watch_online_only_description() {
        let plain = one(
            r#"<item><title>Bible Reading Last Year and This Year</title>
<description><![CDATA[<p>Watch online: https://www.youtube.com/live/W3crSWpEBwA</p>
]]></description>
<itunes:author>Sara, Yvette and Alastair</itunes:author></item>"#,
        );
        assert_eq!(
            plain.title(),
            Some("Bible Reading Last Year and This Year")
        );
        assert_speaker(&plain, "Sara, Yvette and Alastair");

        let escaped = one(
            r#"<item><title>Door Knocking Podcast</title>
<description><![CDATA[&lt;p&gt;Watch online: https://www.youtube.com/watch?v=kC3vF-bwmS0&lt;/p&gt;
]]></description>
<itunes:author>Pete Snow</itunes:author></item>"#,
        );
        assert_eq!(escaped.title(), Some("Door Knocking Podcast"));
        assert_speaker(&escaped, "Pete Snow");
    }

    // No author: title still gains a passage, but description and itunes fields
    // stay as they were upstream.
    #[test]
    fn test_missing_author_leaves_itunes_fields() {
        let item = one(
            r#"<item><title>Finance update (January 2024)</title>
<description><![CDATA[&lt;p&gt;Luke 19 : 1-10&lt;br /&gt; Watch online: https://x.test&lt;/p&gt;]]></description>
<itunes:summary>keep me</itunes:summary></item>"#,
        );
        assert_eq!(
            item.title(),
            Some("Finance update (January 2024) (Luke 19 : 1-10)")
        );
        assert!(item.description().unwrap().contains("Luke 19 : 1-10"));
        let ext = item.itunes_ext().unwrap();
        assert_eq!(ext.summary(), Some("keep me"));
        assert_eq!(ext.subtitle(), None);
        assert_eq!(ext.author(), None);
    }

    #[test]
    fn test_first_line_text_decodes_entities() {
        assert_eq!(
            first_line_text("<p>Psalm&nbsp;23 &amp; 24<br>x"),
            "Psalm 23 & 24"
        );
        assert_eq!(
            first_line_text("Daniel 9 : 1-9\nWatch online"),
            "Daniel 9 : 1-9"
        );
        assert_eq!(
            passage_from_description("<p>Watch online: https://x.test</p>"),
            ""
        );
    }
}
